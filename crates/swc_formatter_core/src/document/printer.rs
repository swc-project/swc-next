//! Interpretation of flat formatting instructions and bounded fit probes.

use std::{fmt, range::Range};

use super::{
    AlignText, Condition, ConditionTarget, Doc, FlatSummary, Group, GroupRequest, Instruction,
    indent, instruction::IndentPart, layout::Mode, text::Text,
};
use crate::{IndentStyle, LineEnding, PrintOptions};
use swc_next_allocator::vec::ArenaVec;

#[derive(Debug, PartialEq, Eq)]
/// Printed text and the range delimited by its emitted cursor markers.
pub struct PrintResult {
    /// Text with the requested output line endings.
    pub text: String,
    /// UTF-8 byte offsets into the final text.
    pub cursor_range: Option<Range<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// The document emitted more cursor markers than the output allows.
pub struct CursorError;

impl fmt::Display for CursorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("document printed too many cursor markers")
    }
}

impl std::error::Error for CursorError {}

/// Selects the probe boundary and initial scope together, with static dispatch.
trait ProbeKind {
    const BOUNDED: bool;

    fn continuation(&self) -> Option<ContinuationProbe>;

    /// Returns whether an exact prefix was consumed before the continuation.
    fn prepare(&self, _current: &mut Frame<'_>, _width: &mut ProbeWidth) -> bool {
        false
    }

    fn start_entry(
        &mut self,
        _column: usize,
        _pending_line: bool,
        _ends_fill: impl FnOnce() -> bool,
    ) -> bool {
        false
    }

    fn end_entry(&mut self) -> bool {
        false
    }

    fn end_fill(&mut self) -> bool {
        false
    }

    fn line(&mut self, _pending_line: bool) -> bool {
        false
    }

    fn layout_dependency(&mut self) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
enum ContinuationProbe {
    Group,
    Candidate,
}

impl ProbeKind for ContinuationProbe {
    const BOUNDED: bool = false;

    fn continuation(&self) -> Option<ContinuationProbe> {
        Some(*self)
    }
}

#[derive(Default)]
struct FillMeasurement {
    current_fits: bool,
    flat_pairs: usize,
}

struct FillProbe<'result> {
    result: &'result mut FillMeasurement,
    entry_depth: usize,
    completed_entries: usize,
    can_batch: bool,
    next_item_in_bounds: bool,
    line_width: usize,
}

impl FillProbe<'_> {
    fn checkpoint_only(&mut self) -> bool {
        self.can_batch = false;
        self.result.flat_pairs != 0
    }
}

impl ProbeKind for FillProbe<'_> {
    const BOUNDED: bool = true;

    fn continuation(&self) -> Option<ContinuationProbe> {
        None
    }

    fn start_entry(
        &mut self,
        column: usize,
        pending_line: bool,
        ends_fill: impl FnOnce() -> bool,
    ) -> bool {
        if self.entry_depth == 0 {
            if self.completed_entries.is_multiple_of(2) {
                self.next_item_in_bounds =
                    column.saturating_add(usize::from(pending_line)) <= self.line_width;
            } else if ends_fill() {
                // The trailing separator shares the preceding content's mode.
                return self.end_fill();
            }
        }
        self.entry_depth += 1;
        false
    }

    fn end_entry(&mut self) -> bool {
        self.entry_depth -= 1;
        if self.entry_depth == 0 {
            self.completed_entries += 1;
            if self.completed_entries == 1 {
                self.result.current_fits = true;
            } else if self.completed_entries % 2 == 1 {
                self.result.flat_pairs += 1;
                return !self.can_batch || !self.next_item_in_bounds;
            }
        }
        false
    }

    fn end_fill(&mut self) -> bool {
        if self.entry_depth == 0 {
            if self.can_batch {
                self.result.flat_pairs += 1;
            }
            return true;
        }
        false
    }

    fn line(&mut self, pending_line: bool) -> bool {
        pending_line && self.checkpoint_only()
    }

    fn layout_dependency(&mut self) -> bool {
        self.checkpoint_only()
    }
}

#[derive(Clone, Copy)]
struct FillState {
    mode: Mode,
    separator: bool,
    separator_mode: Mode,
}

struct FillEntry<'a, 'pending> {
    current: Frame<'a>,
    pending: &'pending [Frame<'a>],
    mode: Mode,
    has_line_suffix: bool,
}

/// Live Fill layout decisions and their batch counts share one scope owner.
/// Continuation probes only borrow `contexts`, whose representation stays small.
#[derive(Default)]
struct FillStack {
    contexts: Vec<FillState>,
    batches: Vec<usize>,
}

impl FillStack {
    fn contexts(&self) -> &[FillState] {
        &self.contexts
    }

    fn is_empty(&self) -> bool {
        self.contexts.is_empty() && self.batches.is_empty()
    }

    #[inline(never)]
    fn start(&mut self, mode: Mode) {
        self.contexts.push(FillState {
            mode,
            separator: false,
            separator_mode: Mode::Flat,
        });
        self.batches.push(0);
    }

    #[inline(never)]
    fn end(&mut self) {
        self.contexts
            .pop()
            .expect("fill scopes must close after opening");
        self.batches
            .pop()
            .expect("fill batches close with their print scopes");
    }

    // Fill's checkpoints and batch initialization must not increase register
    // pressure in the main interpreter, where ordinary text dominates.
    #[inline(never)]
    fn entry<'a, const SOURCE: bool, const EXTENDED: bool>(
        &mut self,
        probe: &mut Probe<'a, SOURCE, EXTENDED>,
        entry: FillEntry<'a, '_>,
        parents: &[GroupState],
        output: &OutputView,
        line_width: usize,
        committed_groups: &[Option<Mode>],
    ) -> Mode {
        let FillEntry {
            current,
            pending,
            mode: incoming_mode,
            has_line_suffix,
        } = entry;
        let fill = self
            .contexts
            .last_mut()
            .expect("entries belong to an active fill");
        if fill.separator {
            fill.separator = false;
            return fill.separator_mode;
        }
        fill.separator = true;
        let batch = self
            .batches
            .len()
            .checked_sub(1)
            .expect("fill entries retain their scope's batch");
        if self.batches[batch] != 0 {
            self.batches[batch] -= 1;
            fill.separator_mode = Mode::Flat;
            return Mode::Flat;
        }
        let mut measurement = FillMeasurement::default();
        // A bounded Fill decision does not consume a pending remeasurement
        // request from a group in the print continuation.
        let pair_fits = probe.fits(
            ProbeRequest {
                current,
                pending,
                continuation: None,
                kind: FillProbe {
                    result: &mut measurement,
                    entry_depth: 1,
                    completed_entries: 0,
                    can_batch: !output.remeasure_group && !has_line_suffix,
                    next_item_in_bounds: true,
                    line_width,
                },
                has_line_suffix,
                fills: &[],
                entries: &[],
            },
            parents,
            output,
            line_width,
            incoming_mode,
            committed_groups,
        );
        if pair_fits || measurement.flat_pairs != 0 {
            self.batches[batch] = measurement.flat_pairs.saturating_sub(1);
            fill.separator_mode = Mode::Flat;
            Mode::Flat
        } else {
            fill.separator_mode = Mode::Break;
            if measurement.current_fits {
                Mode::Flat
            } else {
                Mode::Break
            }
        }
    }
}

#[derive(Clone, Copy)]
struct FillContext {
    mode: Mode,
    separator: bool,
    separator_mode: Mode,
}

impl From<FillState> for FillContext {
    fn from(fill: FillState) -> Self {
        Self {
            mode: fill.mode,
            separator: fill.separator,
            separator_mode: fill.separator_mode,
        }
    }
}

#[derive(Clone, Copy)]
struct GroupState {
    restore_mode: Mode,
}

/// Fill entry distances remain valid when a retained scope starts within its backing slice.
#[derive(Clone, Copy)]
struct Frame<'a> {
    remaining: &'a [Instruction<'a>],
    flat: bool,
    restore_mode: Option<Mode>,
}

impl<'a> Frame<'a> {
    fn new(elements: &'a [Instruction<'a>]) -> Self {
        Self {
            remaining: elements,
            flat: false,
            restore_mode: None,
        }
    }
}

struct Cursor<'a, S> {
    current: Frame<'a>,
    suspended: Vec<Frame<'a>>,
    suffix_scopes: Vec<SuffixScope<S>>,
}

impl<'a, S: Copy> Cursor<'a, S> {
    fn enter(&mut self, elements: &'a [Instruction<'a>], flat: bool, restore_mode: Option<Mode>) {
        self.suspended.push(self.current);
        self.current = Frame {
            flat,
            restore_mode,
            ..Frame::new(elements)
        };
    }

    fn next(&mut self, mode: &mut Mode, indent: &mut S) -> Option<(&'a Instruction<'a>, bool)> {
        loop {
            if let Some((element, remaining)) = self.current.remaining.split_first() {
                self.current.remaining = remaining;
                return Some((element, self.current.flat));
            }
            if let Some(restore) = self.current.restore_mode {
                *mode = restore;
            }
            if let Some(scope) = self.suffix_scopes.last()
                && scope.frame_depth == self.suspended.len()
            {
                *indent = scope.restore_indent;
                self.suffix_scopes.pop();
            }
            self.current = self.suspended.pop()?;
        }
    }
}

/// A probe borrows the untouched print continuation. Only new frames go in the
/// scratch stack; crossing a retained scope never clones the pending queue.
struct ProbeCursor<'a, 'scratch> {
    current: Frame<'a>,
    frames: &'scratch mut Vec<Frame<'a>>,
    parents: &'scratch [Frame<'a>],
    parent_len: usize,
}

impl<'a> ProbeCursor<'a, '_> {
    fn enter(&mut self, elements: &'a [Instruction<'a>], flat: bool, restore_mode: Option<Mode>) {
        self.frames.push(self.current);
        self.current = Frame {
            flat,
            restore_mode,
            ..Frame::new(elements)
        };
    }

    fn next(&mut self, mode: &mut Mode) -> Option<(&'a Instruction<'a>, bool)> {
        loop {
            if let Some((element, remaining)) = self.current.remaining.split_first() {
                self.current.remaining = remaining;
                return Some((element, self.current.flat));
            }
            if let Some(restore) = self.current.restore_mode {
                *mode = restore;
            }
            if let Some(frame) = self.frames.pop() {
                self.current = frame;
            } else {
                let index = self.parent_len.checked_sub(1)?;
                self.parent_len = index;
                self.current = self.parents[index];
            }
        }
    }

    fn ends_fill_after_part(&self, end_offset: u32) -> bool {
        let next = self.current.remaining.get(end_offset as usize).or_else(|| {
            // A shared entry can end its frame before the Fill closes.
            self.frames
                .iter()
                .rev()
                .chain(self.parents[..self.parent_len].iter().rev())
                .find_map(|frame| frame.remaining.first())
        });
        matches!(next, Some(Instruction::EndFill))
    }
}

/// Suffix-only state follows its execution boundary, not every traversed frame.
struct SuffixScope<S> {
    frame_depth: usize,
    restore_indent: S,
}

struct LineSuffix<'a, S> {
    elements: &'a [Instruction<'a>],
    mode: Mode,
    indent: S,
}

impl ConditionTarget {
    fn mode(self, current: Mode, groups: &[Option<Mode>]) -> Option<Mode> {
        match self {
            Self::Current => Some(current),
            Self::Group(id) => groups[id.index()],
        }
    }
}

impl Condition {
    fn matches(
        self,
        current: Mode,
        groups: &[Option<Mode>],
        options: PrintOptions,
    ) -> Option<bool> {
        match self {
            Self::Break(target) => target.mode(current, groups).map(|mode| mode == Mode::Break),
            Self::IndentWidth(range) => Some(range.contains(options.indent_width)),
        }
    }
}

/// Reuses print scopes without copying unrelated ancestors into each fit probe.
struct BorrowedStack<'parents, 'scratch, P, T> {
    parents: &'parents [P],
    parent_len: usize,
    scratch: &'scratch mut Vec<T>,
}

impl<'parents, 'scratch, P: Copy + Into<T>, T: Copy> BorrowedStack<'parents, 'scratch, P, T> {
    fn new(parents: &'parents [P], scratch: &'scratch mut Vec<T>) -> Self {
        scratch.clear();
        Self {
            parents,
            parent_len: parents.len(),
            scratch,
        }
    }

    fn push(&mut self, value: T) {
        self.scratch.push(value);
    }

    fn pop(&mut self) -> Option<T> {
        self.scratch.pop().or_else(|| {
            self.parent_len = self.parent_len.checked_sub(1)?;
            Some(self.parents[self.parent_len].into())
        })
    }

    fn last_mut(&mut self) -> Option<&mut T> {
        if self.scratch.is_empty() {
            self.parent_len = self.parent_len.checked_sub(1)?;
            self.scratch.push(self.parents[self.parent_len].into());
        }
        self.scratch.last_mut()
    }
}

struct OutputView {
    column: usize,
    remeasure_group: bool,
}

impl OutputView {
    // Every group consumes the request, including groups that force a break.
    fn start_group(&mut self, mode: Mode) -> bool {
        let remeasure = std::mem::take(&mut self.remeasure_group);
        mode == Mode::Flat && !remeasure
    }

    fn invalidate_line(&mut self, mode: Mode) {
        // A separator can break before the next group consumes this request.
        if mode == Mode::Flat {
            self.remeasure_group = true;
        }
    }
}

struct EmittedIndent<S> {
    end: usize,
    state: S,
}

struct Output<'a, M: IndentModel<'a>, const INDENT_SLOTS: usize> {
    text: String,
    cursors: [Option<usize>; 2],
    view: OutputView,
    pending_indent: M::State,
    model: M,
    marker: std::marker::PhantomData<&'a ()>,
    emitted_indent: [Option<EmittedIndent<M::State>>; INDENT_SLOTS],
}

#[derive(Clone, Copy, Default)]
struct Indentation {
    levels: usize,
    alignment: usize,
    alignments: usize,
}

impl Indentation {
    fn absolute(width: usize, options: PrintOptions) -> Self {
        let unit = usize::from(options.indent_width.value());
        let (levels, alignment) = match width.checked_div(unit) {
            Some(levels) => (levels, width % unit),
            None => (0, width),
        };
        let mut indent = Self {
            alignment,
            alignments: usize::from(alignment != 0),
            ..Self::default()
        };
        if levels != 0 {
            // Align before indent so tabs retain the existing alignment flush.
            indent = indent.indented(options);
            indent.levels += levels - 1;
        }
        indent
    }

    fn width(self, options: PrintOptions) -> usize {
        self.levels * usize::from(options.indent_width.value()) + self.alignment
    }

    fn indented(mut self, options: PrintOptions) -> Self {
        if options.indent_style == IndentStyle::Tab {
            self.levels += self.alignments;
            self.alignment = 0;
            self.alignments = 0;
        }
        self.levels += 1;
        self
    }
}

trait IndentModel<'a>: Default {
    type State: Copy + Default;
    const RICH: bool;
    fn indent(&mut self, state: Self::State, options: PrintOptions) -> Self::State;
    fn align(&mut self, state: Self::State, width: usize) -> Self::State;
    fn unalign(&mut self, state: Self::State, width: usize) -> Self::State;
    fn absolute(&mut self, state: Self::State, width: usize, options: PrintOptions) -> Self::State;
    fn spaces(&mut self, state: Self::State, width: usize, options: PrintOptions) -> Self::State;
    fn align_text(
        &mut self,
        state: Self::State,
        text: &'a AlignText<'a>,
        options: PrintOptions,
    ) -> Self::State;
    fn dedent(&mut self, state: Self::State, options: PrintOptions) -> Self::State;
    fn mark_root(&mut self, state: Self::State) -> Self::State;
    fn root(&self, state: Self::State) -> Self::State;
    fn width(&self, state: Self::State, options: PrintOptions) -> usize;
    fn is_empty(&self, state: Self::State) -> bool;
    fn non_whitespace(&self, state: Self::State) -> bool;
    fn emit(&mut self, state: Self::State, output: &mut String, options: PrintOptions);
    fn generated_tabs_in_suffix(&self, state: Self::State, bytes: usize) -> usize;
}

#[derive(Default)]
struct SimpleIndent;
impl<'a> IndentModel<'a> for SimpleIndent {
    type State = Indentation;
    const RICH: bool = false;
    fn indent(&mut self, s: Indentation, o: PrintOptions) -> Indentation {
        s.indented(o)
    }
    fn align(&mut self, mut s: Indentation, width: usize) -> Indentation {
        s.alignment += width;
        s.alignments += 1;
        s
    }
    fn unalign(&mut self, mut s: Indentation, width: usize) -> Indentation {
        s.alignment = s
            .alignment
            .checked_sub(width)
            .expect("alignment scopes must close after opening");
        s.alignments = s
            .alignments
            .checked_sub(1)
            .expect("alignment scopes must close after opening");
        s
    }
    fn absolute(&mut self, _: Indentation, width: usize, o: PrintOptions) -> Indentation {
        Indentation::absolute(width, o)
    }
    fn spaces(&mut self, mut s: Indentation, width: usize, o: PrintOptions) -> Indentation {
        debug_assert_eq!(o.indent_style, IndentStyle::Space);
        s.alignment += width;
        s
    }
    fn align_text(&mut self, _: Indentation, _: &'a AlignText<'a>, _: PrintOptions) -> Indentation {
        unreachable!("rich indent flag is required")
    }
    fn dedent(&mut self, _: Indentation, _: PrintOptions) -> Indentation {
        unreachable!("rich indent flag is required")
    }
    fn mark_root(&mut self, _: Indentation) -> Indentation {
        unreachable!("rich indent flag is required")
    }
    fn root(&self, _: Indentation) -> Indentation {
        Indentation::default()
    }
    fn width(&self, s: Indentation, o: PrintOptions) -> usize {
        s.width(o)
    }
    fn is_empty(&self, s: Indentation) -> bool {
        s.levels == 0 && s.alignment == 0
    }
    fn non_whitespace(&self, _: Indentation) -> bool {
        false
    }
    fn emit(&mut self, s: Indentation, text: &mut String, o: PrintOptions) {
        match o.indent_style {
            IndentStyle::Space => indent::append_whitespace(text, IndentStyle::Space, s.width(o)),
            IndentStyle::Tab => {
                indent::append_whitespace(text, IndentStyle::Tab, s.levels);
                indent::append_whitespace(text, IndentStyle::Space, s.alignment);
            }
        }
    }
    fn generated_tabs_in_suffix(&self, s: Indentation, bytes: usize) -> usize {
        s.levels.min(bytes.saturating_sub(s.alignment))
    }
}

impl<'a> IndentModel<'a> for indent::Rich<'a> {
    type State = indent::State;
    const RICH: bool = true;
    fn indent(&mut self, s: Self::State, o: PrintOptions) -> Self::State {
        self.indent(s, o)
    }
    fn align(&mut self, s: Self::State, width: usize) -> Self::State {
        self.align(s, width)
    }
    fn unalign(&mut self, _: Self::State, _: usize) -> Self::State {
        unreachable!("rich align scopes restore state")
    }
    fn absolute(&mut self, s: Self::State, width: usize, o: PrintOptions) -> Self::State {
        self.absolute(s, width, o)
    }
    fn spaces(&mut self, s: Self::State, width: usize, o: PrintOptions) -> Self::State {
        self.spaces(s, width, o)
    }
    fn align_text(&mut self, s: Self::State, t: &'a AlignText<'a>, o: PrintOptions) -> Self::State {
        self.text(s, t, o)
    }
    fn dedent(&mut self, s: Self::State, o: PrintOptions) -> Self::State {
        indent::Rich::dedent(self, s, o)
    }
    fn mark_root(&mut self, s: Self::State) -> Self::State {
        self.mark_root(s)
    }
    fn root(&self, s: Self::State) -> Self::State {
        self.root(s)
    }
    fn width(&self, s: Self::State, _: PrintOptions) -> usize {
        self.width(s)
    }
    fn is_empty(&self, s: Self::State) -> bool {
        indent::Rich::is_empty(self, s)
    }
    fn non_whitespace(&self, s: Self::State) -> bool {
        self.non_whitespace(s)
    }
    fn emit(&mut self, s: Self::State, text: &mut String, _: PrintOptions) {
        self.emit(s, text)
    }
    fn generated_tabs_in_suffix(&self, s: Self::State, bytes: usize) -> usize {
        self.generated_tabs_in_suffix(s, bytes)
    }
}

#[derive(Clone, Copy)]
pub(super) enum CursorMode {
    Ignore,
    Collect,
}

#[derive(Clone, Copy)]
pub(super) struct Target {
    // The host retains everything before the replacement. Seed the first
    // column without emitting, trimming or buffering any of that prefix.
    pub(super) column: usize,
    pub(super) cursors: CursorMode,
}

impl Target {
    pub(super) const TEXT: Self = Self {
        column: 0,
        cursors: CursorMode::Ignore,
    };
}

pub(super) fn print<'a>(
    doc: Doc<'a>,
    options: PrintOptions,
    line_width: usize,
    target: Target,
    capacity: usize,
) -> Result<PrintResult, CursorError> {
    // Cursor markers affect emitted byte offsets only. Fit probes can still
    // use cached group widths unless the Doc needs extra whitespace tracking.
    if doc.root.extended_print() {
        print_for::<true, 1>(doc, options, line_width, target, capacity)
    } else {
        print_for::<false, 0>(doc, options, line_width, target, capacity)
    }
}

fn print_for<'a, const EXTENDED: bool, const INDENT_SLOTS: usize>(
    doc: Doc<'a>,
    options: PrintOptions,
    line_width: usize,
    target: Target,
    capacity: usize,
) -> Result<PrintResult, CursorError> {
    let mut text = String::new();
    let _ = text.try_reserve_exact(capacity);
    match (
        doc.root.has_source_groups() || doc.root.requires_group_analysis(),
        doc.root.rich_indent(options.indent_style),
    ) {
        (false, false) => print_impl::<false, EXTENDED, INDENT_SLOTS, SimpleIndent>(
            doc, options, line_width, target, text,
        ),
        (true, false) => print_impl::<true, EXTENDED, INDENT_SLOTS, SimpleIndent>(
            doc, options, line_width, target, text,
        ),
        (false, true) => print_impl::<false, EXTENDED, INDENT_SLOTS, indent::Rich<'a>>(
            doc, options, line_width, target, text,
        ),
        (true, true) => print_impl::<true, EXTENDED, INDENT_SLOTS, indent::Rich<'a>>(
            doc, options, line_width, target, text,
        ),
    }
}

// Keep the interpreter's register allocation independent of syntax construction.
#[inline(never)]
fn print_impl<
    'a,
    const SOURCE: bool,
    const EXTENDED: bool,
    const INDENT_SLOTS: usize,
    M: IndentModel<'a>,
>(
    doc: Doc<'a>,
    options: PrintOptions,
    line_width: usize,
    target: Target,
    text: String,
) -> Result<PrintResult, CursorError> {
    let Doc {
        root,
        allocator,
        group_count,
        ..
    } = doc;
    let elements = root.elements();
    const { assert!(INDENT_SLOTS == EXTENDED as usize) };
    let mut output = Output::<M, INDENT_SLOTS> {
        text,
        cursors: [None; 2],
        view: OutputView {
            column: target.column,
            remeasure_group: false,
        },
        pending_indent: M::State::default(),
        model: M::default(),
        marker: std::marker::PhantomData,
        emitted_indent: [const { None }; INDENT_SLOTS],
    };
    let mut suffixes = Vec::new();
    let mut indent = M::State::default();
    let mut indents = ArenaVec::with_capacity_in(8, allocator);
    let mut modes = ArenaVec::with_capacity_in(8, allocator);
    let group_count = group_count as usize;
    let mut group_modes = ArenaVec::with_capacity_in(group_count, allocator);
    group_modes.resize(group_count, None);
    let group_modes = group_modes.into_bump_slice_mut();
    let mut mode = Mode::Break;
    let mut probe = Probe::<SOURCE, EXTENDED> {
        options,
        modes: Vec::new(),
        frames: Vec::new(),
        fills: Vec::new(),
        entries: Vec::new(),
        group_effects: (SOURCE && root.requires_group_analysis())
            .then(|| super::breaks::analyze(elements, options)),
    };
    let mut cursor = Cursor {
        current: Frame::new(elements),
        suspended: Vec::new(),
        suffix_scopes: Vec::new(),
    };
    let mut fills = FillStack::default();
    let mut entries = Vec::new();
    loop {
        let Some((source_element, flat)) = cursor.next(&mut mode, &mut indent) else {
            if !suffixes.is_empty() {
                flush_suffixes(
                    &mut suffixes,
                    &mut cursor,
                    None,
                    &mut mode,
                    &mut indent,
                    &mut output.view,
                );
                continue;
            }
            break;
        };
        // Plain text survives flattening unchanged. Dispatch it directly before
        // projecting other instructions, which can themselves produce text.
        if let Instruction::Text { source, width } = *source_element {
            output.write(Text::from_parts(source, width), options);
            continue;
        }
        let flattened;
        let element = if flat {
            let Some(element) = source_element.flattened() else {
                continue;
            };
            flattened = element;
            &flattened
        } else {
            source_element
        };
        match *element {
            Instruction::Fragment { elements, .. } => cursor.enter(elements.get(), false, None),
            Instruction::FlatFragment { elements, .. } => cursor.enter(elements.get(), true, None),
            Instruction::CompactGroup(group) => {
                let inherit_flat = output.view.start_group(mode);
                let (selected, selected_mode) = group.select(inherit_flat, |fragment| {
                    probe.fits(
                        ProbeRequest {
                            current: Frame {
                                restore_mode: Some(mode),
                                ..Frame::new(fragment.elements())
                            },
                            pending: &cursor.suspended,
                            continuation: Some(cursor.current),
                            kind: ContinuationProbe::Candidate,
                            has_line_suffix: !suffixes.is_empty(),
                            fills: fills.contexts(),
                            entries: &entries,
                        },
                        &modes,
                        &output.view,
                        line_width,
                        mode,
                        group_modes,
                    )
                });
                cursor.enter(selected.elements(), false, Some(mode));
                mode = selected_mode;
            }
            Instruction::SourceGroup(group) => {
                if !SOURCE {
                    unreachable!("source groups require their printer specialization");
                }
                let inherit_flat = output.view.start_group(mode);
                let (selected, selected_mode) = group.select(inherit_flat, |fragment| {
                    probe.fits(
                        ProbeRequest {
                            current: Frame {
                                restore_mode: Some(mode),
                                ..Frame::new(fragment.elements())
                            },
                            pending: &cursor.suspended,
                            continuation: Some(cursor.current),
                            kind: ContinuationProbe::Candidate,
                            has_line_suffix: !suffixes.is_empty(),
                            fills: fills.contexts(),
                            entries: &entries,
                        },
                        &modes,
                        &output.view,
                        line_width,
                        mode,
                        group_modes,
                    )
                });
                if let Some(id) = group.id() {
                    group_modes[id.index()] = Some(selected_mode);
                }
                cursor.enter(selected.elements(), false, Some(mode));
                mode = selected_mode;
            }
            Instruction::SoftLineIfGroupBreaks(id) => {
                if group_modes[id.index()] == Some(Mode::Break) && mode == Mode::Break {
                    if !suffixes.is_empty() {
                        flush_suffixes(
                            &mut suffixes,
                            &mut cursor,
                            Some(source_element),
                            &mut mode,
                            &mut indent,
                            &mut output.view,
                        );
                        continue;
                    }
                    output.line(indent, options, mode);
                }
            }
            Instruction::BreakParent | Instruction::StartLabel(_) | Instruction::EndLabel => {}
            Instruction::Cursor => output.cursor(target.cursors, options)?,
            Instruction::Trim => {
                if EXTENDED {
                    output.trim_for_layout(options);
                }
            }
            Instruction::Text { source, width } => {
                output.write(Text::from_parts(source, width), options)
            }
            Instruction::IndentPadding(used) => {
                output.write(indent::padding(used, options), options)
            }
            Instruction::SoftLine
            | Instruction::NormalLine
            | Instruction::SoftLiteralLine
            | Instruction::NormalLiteralLine
                if mode == Mode::Flat =>
            {
                if let Some(space) = flat_line_space(element) {
                    output.write(space, options);
                }
            }
            Instruction::SoftLine
            | Instruction::NormalLine
            | Instruction::HardLine
            | Instruction::HardLineOnly => {
                if !suffixes.is_empty() {
                    flush_suffixes(
                        &mut suffixes,
                        &mut cursor,
                        Some(source_element),
                        &mut mode,
                        &mut indent,
                        &mut output.view,
                    );
                    continue;
                }
                output.line(indent, options, mode);
            }
            Instruction::LiteralLine
            | Instruction::SoftLiteralLine
            | Instruction::NormalLiteralLine
            | Instruction::LiteralLineOnly
            | Instruction::LiteralLineAtCurrentIndent => {
                if !suffixes.is_empty() {
                    flush_suffixes(
                        &mut suffixes,
                        &mut cursor,
                        Some(source_element),
                        &mut mode,
                        &mut indent,
                        &mut output.view,
                    );
                    continue;
                }
                let next_indent = if matches!(element, Instruction::LiteralLineAtCurrentIndent) {
                    indent
                } else {
                    output.model.root(indent)
                };
                output.literal_line(next_indent, options, mode);
            }
            Instruction::TextIfBreak { source, width }
            | Instruction::TextIfFlat { source, width } => {
                let broken = mode == Mode::Break;
                if broken == matches!(element, Instruction::TextIfBreak { .. }) {
                    output.write(Text::from_parts(source, width), options);
                }
            }
            Instruction::Conditional(conditional) | Instruction::FlatConditional(conditional) => {
                let Some(selected) = conditional.test.matches(mode, group_modes, options) else {
                    continue;
                };
                let fragment = conditional.branch(selected);
                cursor.enter(
                    fragment.elements(),
                    matches!(element, Instruction::FlatConditional(_)),
                    None,
                );
            }
            Instruction::StartLineSuffix { end_offset } => {
                let (contents, remaining) = cursor.current.remaining.split_at(end_offset as usize);
                suffixes.push(LineSuffix {
                    elements: &contents[..contents.len() - 1],
                    mode,
                    indent,
                });
                cursor.current.remaining = remaining;
            }
            Instruction::EndLineSuffix => {
                unreachable!("line suffix scopes are queued as complete content")
            }
            Instruction::LineSuffixBoundary => {
                if !suffixes.is_empty() {
                    // Layout is already selected; flushing only needs a newline.
                    const LINE_BREAK: &[Instruction<'_>] = &[Instruction::HardLineOnly];
                    cursor.enter(LINE_BREAK, false, None);
                }
            }
            Instruction::IndentedLineGroup(id) => {
                // The group contributes just a pending space. Measure the continuation
                // in the enclosing mode, before committing the group's own mode.
                let fits = output.view.start_group(mode)
                    || probe.fits(
                        ProbeRequest {
                            current: cursor.current,
                            pending: &cursor.suspended,
                            continuation: None,
                            kind: PreparedGroup {
                                summary: FlatSummary {
                                    ends_with_line: true,
                                    ..Default::default()
                                },
                                end_offset: 0,
                            },
                            has_line_suffix: !suffixes.is_empty(),
                            fills: fills.contexts(),
                            entries: &entries,
                        },
                        &modes,
                        &output.view,
                        line_width,
                        mode,
                        group_modes,
                    );
                if fits {
                    group_modes[id.index()] = Some(Mode::Flat);
                    output.write(Text::new(" "), options);
                } else {
                    group_modes[id.index()] = Some(Mode::Break);
                    cursor.enter(
                        &[
                            Instruction::StartIndent,
                            Instruction::NormalLine,
                            Instruction::EndIndent,
                        ],
                        false,
                        Some(mode),
                    );
                    mode = Mode::Break;
                }
            }
            Instruction::StartGroup {
                request,
                effect,
                id,
                ..
            } => {
                let expand =
                    group_expands::<SOURCE>(&probe.group_effects, request, effect, source_element);
                let inherit_flat = output.view.start_group(mode);
                let flat = !expand
                    && (inherit_flat
                        || probe.fits(
                            ProbeRequest {
                                current: cursor.current,
                                pending: &cursor.suspended,
                                continuation: None,
                                kind: ContinuationProbe::Group,
                                has_line_suffix: !suffixes.is_empty(),
                                fills: fills.contexts(),
                                entries: &entries,
                            },
                            &modes,
                            &output.view,
                            line_width,
                            mode,
                            group_modes,
                        ));
                let group_mode = if flat { Mode::Flat } else { Mode::Break };
                if let Some(id) = id {
                    group_modes[id.index()] = Some(group_mode);
                }
                modes.push(GroupState { restore_mode: mode });
                mode = group_mode;
            }
            Instruction::StartGroupWithFlatWidth {
                summary,
                end_offset,
            } => {
                let inherit_flat = output.view.start_group(mode);
                let request = ProbeRequest {
                    current: cursor.current,
                    pending: &cursor.suspended,
                    continuation: None,
                    kind: ContinuationProbe::Group,
                    has_line_suffix: !suffixes.is_empty(),
                    fills: fills.contexts(),
                    entries: &entries,
                };
                let flat = inherit_flat
                    || if EXTENDED {
                        probe.fits(request, &modes, &output.view, line_width, mode, group_modes)
                    } else {
                        probe.fits(
                            ProbeRequest {
                                current: request.current,
                                pending: request.pending,
                                continuation: request.continuation,
                                kind: PreparedGroup {
                                    summary,
                                    end_offset: end_offset as usize,
                                },
                                has_line_suffix: request.has_line_suffix,
                                fills: request.fills,
                                entries: request.entries,
                            },
                            &modes,
                            &output.view,
                            line_width,
                            mode,
                            group_modes,
                        )
                    };
                if flat {
                    let (group, rest) = cursor.current.remaining.split_at(end_offset as usize);
                    cursor.current.remaining = rest;
                    output.write_flat_group(group, summary, options);
                    continue;
                }
                modes.push(GroupState { restore_mode: mode });
                mode = Mode::Break;
            }
            Instruction::EndGroup(_) => {
                mode = modes
                    .pop()
                    .expect("group scopes must close after opening")
                    .restore_mode;
            }
            Instruction::StartIndent => {
                indents.push(indent);
                indent = output.model.indent(indent, options);
            }
            Instruction::StartAbsoluteIndent { width } => {
                indents.push(indent);
                indent = output.model.absolute(indent, width as usize, options);
            }
            Instruction::StartAbsoluteIndentPrefix(prefix) => {
                indents.push(indent);
                let width = indent::prefix_width(prefix.as_str(), options);
                indent = output.model.absolute(indent, width, options);
            }
            Instruction::StartIndentPart(part) => {
                indents.push(indent);
                let width = match part {
                    IndentPart::Prefix(_) if options.indent_style == IndentStyle::Tab => {
                        indent = output.model.indent(indent, options);
                        continue;
                    }
                    IndentPart::Prefix(columns) => columns as usize,
                    IndentPart::Remainder(used) => indent::remainder(used, options),
                };
                if width != 0 {
                    indent = output.model.align(indent, width);
                }
            }
            Instruction::StartIndentIfBreak {
                target,
                negate,
                end_offset,
            } => {
                let binding = target.mode(mode, group_modes);
                if flat || binding.is_none() {
                    let (contents, remaining) =
                        cursor.current.remaining.split_at(end_offset as usize);
                    cursor.current.remaining = remaining;
                    if binding.is_some() {
                        let (body, end) = contents.split_at(contents.len() - 1);
                        if binding == Some(if negate { Mode::Flat } else { Mode::Break }) {
                            indents.push(indent);
                            indent = output.model.indent(indent, options);
                            // Restore indentation after the projected body completes.
                            cursor.enter(end, false, None);
                        }
                        cursor.enter(body, true, None);
                    }
                } else {
                    indents.push(indent);
                    if binding == Some(if negate { Mode::Flat } else { Mode::Break }) {
                        indent = output.model.indent(indent, options);
                    }
                }
            }
            Instruction::EndIndent => {
                indent = indents
                    .pop()
                    .expect("indent scopes must close after opening");
            }
            Instruction::StartAlign { width } => {
                if M::RICH {
                    indents.push(indent);
                }
                indent = output.model.align(indent, width as usize);
            }
            Instruction::EndAlign { width } => {
                if M::RICH {
                    indent = indents
                        .pop()
                        .expect("alignment scopes must close after opening");
                } else {
                    indent = output.model.unalign(indent, width as usize);
                }
            }
            Instruction::StartSpaceIndent(width) => {
                indents.push(indent);
                let width = width.map_or(usize::from(options.indent_width.value().max(1)), |n| {
                    n.get() as usize
                });
                indent = output.model.spaces(indent, width, options);
            }
            Instruction::StartAlignText(text) => {
                indents.push(indent);
                indent = output.model.align_text(indent, text, options);
            }
            Instruction::StartDedent => {
                indents.push(indent);
                indent = output.model.dedent(indent, options);
            }
            Instruction::StartMarkRoot => {
                indents.push(indent);
                indent = output.model.mark_root(indent);
            }
            Instruction::StartDedentToRoot => {
                indents.push(indent);
                indent = output.model.root(indent);
            }
            Instruction::EndRichIndent(_) => {
                indent = indents
                    .pop()
                    .expect("indent scopes must close after opening");
            }
            Instruction::StartFill => {
                if suffixes.is_empty()
                    && !output.view.remeasure_group
                    && output.write_fill_prefix(&mut cursor.current, indent, options, line_width)
                {
                    continue;
                }
                fills.start(mode);
            }
            Instruction::EndFill => fills.end(),
            Instruction::StartFillPart { .. } => {
                let entry_mode = fills.entry(
                    &mut probe,
                    FillEntry {
                        current: cursor.current,
                        pending: &cursor.suspended,
                        mode,
                        has_line_suffix: !suffixes.is_empty(),
                    },
                    &modes,
                    &output.view,
                    line_width,
                    group_modes,
                );
                entries.push(mode);
                mode = entry_mode;
            }
            Instruction::EndFillPart => {
                mode = entries
                    .pop()
                    .expect("fill entries must close after opening");
            }
        }
    }
    debug_assert!(
        output.model.is_empty(indent),
        "document must close every indent scope"
    );
    debug_assert!(indents.is_empty(), "document must close every indent scope");
    debug_assert!(modes.is_empty(), "document must close every group scope");
    debug_assert!(fills.is_empty(), "document must close every fill scope");
    debug_assert!(entries.is_empty(), "document must close every fill entry");
    debug_assert!(
        cursor.suffix_scopes.is_empty(),
        "document must close every suffix scope"
    );
    output.write_indent(options);
    let [start, end] = output.cursors;
    Ok(PrintResult {
        text: output.text,
        cursor_range: start.zip(end).map(|(start, end)| Range { start, end }),
    })
}

fn flat_line_space(line: &Instruction<'_>) -> Option<Text<'static>> {
    matches!(
        line,
        Instruction::NormalLine | Instruction::NormalLiteralLine
    )
    .then(|| Text::new(" "))
}

fn fill_leaf<'a>(
    elements: &'a [Instruction<'a>],
) -> Option<(Instruction<'a>, &'a [Instruction<'a>])> {
    let [
        Instruction::StartFillPart { end_offset: 2 },
        leaf,
        Instruction::EndFillPart,
        rest @ ..,
    ] = elements
    else {
        return None;
    };
    Some((*leaf, rest))
}

fn fill_part<'a>(
    elements: &'a [Instruction<'a>],
) -> Option<(&'a [Instruction<'a>], &'a [Instruction<'a>])> {
    let Instruction::StartFillPart { end_offset } = elements.first()? else {
        return None;
    };
    let (part, rest) = elements.split_at_checked(*end_offset as usize + 1)?;
    let [_, contents @ .., Instruction::EndFillPart] = part else {
        return None;
    };
    Some((contents, rest))
}

impl<'a, M: IndentModel<'a>, const INDENT_SLOTS: usize> Output<'a, M, INDENT_SLOTS> {
    // A measured group emits only single-column ASCII and line spaces.
    // Fitting merges adjacent line spaces, so count the bytes actually written.
    #[inline(never)]
    fn write_flat_group(
        &mut self,
        contents: &[Instruction<'_>],
        summary: FlatSummary,
        options: PrintOptions,
    ) {
        // A group with no visible text or line spaces leaves indentation pending.
        if summary.width == 0 && !summary.starts_with_line && !summary.ends_with_line {
            return;
        }
        self.write_indent(options);
        let start = self.text.len();
        for element in contents {
            match *element {
                Instruction::Text { source, .. } | Instruction::TextIfFlat { source, .. } => {
                    let source = source.as_str();
                    // Most punctuation and separators contain just one byte.
                    if let [byte] = source.as_bytes() {
                        self.text.push(char::from(*byte));
                    } else {
                        self.text.push_str(source);
                    }
                }
                Instruction::NormalLine => self.text.push(' '),
                _ => {}
            }
        }
        self.view.column += self.text.len() - start;
    }

    // A Fill prefix may contain Unicode or multiline text.
    #[inline(never)]
    fn write_text_run(&mut self, contents: &[Instruction<'_>], options: PrintOptions) {
        for part in contents {
            let Instruction::Text { source, width } = *part else {
                unreachable!("fill prefix requires a run of text")
            };
            self.write(Text::from_parts(source, width), options);
        }
    }

    #[inline(always)]
    fn write_fill_word(
        &mut self,
        prefix: &[Instruction<'_>],
        word: Text<'_>,
        options: PrintOptions,
    ) {
        if !prefix.is_empty() {
            self.write_text_run(prefix, options);
        }
        self.write(word, options);
    }

    // The first word may contain several text instructions. Subsequent
    // words need a single cached width to decide the preceding separator.
    // Leave the first incomplete pair to the regular fill probe.
    #[inline(never)]
    fn write_fill_prefix(
        &mut self,
        frame: &mut Frame<'a>,
        indent: M::State,
        options: PrintOptions,
        line_width: usize,
    ) -> bool {
        let Some(([prefix @ .., Instruction::Text { source, width }], mut rest)) =
            fill_part(frame.remaining)
        else {
            return false;
        };
        if !prefix
            .iter()
            .all(|piece| matches!(piece, Instruction::Text { .. }))
        {
            return false;
        }
        let mut word = Text::from_parts(*source, *width);
        // Only consume the prefix when its whole entry can be emitted.
        // Otherwise the probe must still see the original entry.
        let mut prefix = prefix;
        while let Some((line @ (Instruction::NormalLine | Instruction::SoftLine), tail)) =
            fill_leaf(rest)
            && let Some((Instruction::Text { source, width }, after)) = fill_leaf(tail)
        {
            let next = Text::from_parts(source, width);
            if next.source().is_empty() {
                break;
            }
            self.write_fill_word(std::mem::take(&mut prefix), word, options);
            let space = flat_line_space(&line);
            if next.advance_column(self.view.column + usize::from(space.is_some())) > line_width {
                self.line(indent, options, Mode::Break);
            } else if let Some(space) = space {
                self.write(space, options);
            }
            frame.remaining = tail;
            word = next;
            rest = after;
        }
        if let [Instruction::EndFill, after @ ..] = rest {
            self.write_fill_word(prefix, word, options);
            frame.remaining = after;
            return true;
        }
        false
    }

    #[inline]
    fn write_indent(&mut self, options: PrintOptions) {
        if !self.model.is_empty(self.pending_indent) {
            self.write_pending_indent(options);
        }
    }

    #[inline(never)]
    fn write_pending_indent(&mut self, options: PrintOptions) {
        let indent = std::mem::take(&mut self.pending_indent);
        self.model.emit(indent, &mut self.text, options);
        if INDENT_SLOTS != 0 && options.indent_style == IndentStyle::Tab {
            self.emitted_indent[0] = Some(EmittedIndent {
                end: self.text.len(),
                state: indent,
            });
        }
    }

    // Keep common text emission inline in both interpreter specializations.
    #[inline(always)]
    fn write(&mut self, text: Text<'_>, options: PrintOptions) {
        let source = text.source();
        if INDENT_SLOTS != 0 && source.is_empty() {
            return;
        }
        self.write_indent(options);
        if options.line_ending != LineEnding::Lf && !text.is_single_line() {
            self.write_text_lines(source, options.line_ending);
        } else {
            self.text.push_str(source);
        }
        self.view.column = text.advance_column(self.view.column);
    }

    fn write_text_lines(&mut self, source: &str, ending: LineEnding) {
        let mut lines = source.split('\n');
        self.text.push_str(lines.next().unwrap_or_default());
        for line in lines {
            ending.write_to(&mut self.text);
            self.text.push_str(line);
        }
    }

    #[cold]
    fn cursor(&mut self, mode: CursorMode, options: PrintOptions) -> Result<(), CursorError> {
        if matches!(mode, CursorMode::Ignore) {
            return Ok(());
        }
        self.write_indent(options);
        let marker = self
            .cursors
            .iter_mut()
            .find(|marker| marker.is_none())
            .ok_or(CursorError)?;
        *marker = Some(self.text.len());
        Ok(())
    }

    #[cold]
    fn trim_text(&mut self) -> usize {
        let len = self.text.trim_end_matches([' ', '\t']).len();
        let trimmed = self.text.len() - len;
        self.text.truncate(len);
        for position in self.cursors.iter_mut().flatten() {
            *position = (*position).min(len);
        }
        trimmed
    }

    #[cold]
    fn trim_for_layout(&mut self, options: PrintOptions) {
        self.write_indent(options);
        let bytes = self.trim_text();
        // Raw tabs use their text width. Only tabs emitted by the indentation
        // model occupy the configured indentation width.
        let tabs = self.emitted_indent[0].take().map_or(0, |indent| {
            let suffix = bytes.min(indent.end.saturating_sub(self.text.len()));
            self.model.generated_tabs_in_suffix(indent.state, suffix)
        });
        let columns = bytes - tabs + tabs * usize::from(options.indent_width.value());
        self.view.column = self.view.column.saturating_sub(columns);
    }

    // The specialized interpreters emit ordinary lines on their hot paths.
    #[inline(always)]
    fn line(&mut self, indent: M::State, options: PrintOptions, mode: Mode) {
        if self.model.non_whitespace(self.pending_indent) {
            self.write_indent(options);
        }
        self.pending_indent = M::State::default();
        // Most lines end in content. Keep trimming and cursor adjustment
        // off the ordinary line path.
        if matches!(self.text.as_bytes().last(), Some(b' ' | b'\t')) {
            self.trim_text();
        }
        if INDENT_SLOTS != 0 {
            self.emitted_indent[0] = None;
        }
        self.literal_line(indent, options, mode);
    }

    fn literal_line(&mut self, indent: M::State, options: PrintOptions, mode: Mode) {
        self.write_indent(options);
        self.view.invalidate_line(mode);
        options.line_ending.write_to(&mut self.text);
        self.view.column = self.model.width(indent, options);
        self.pending_indent = indent;
    }
}

// Use cached effects unless source group states or indentation choices
// require a graph traversal for this print configuration.
#[inline(always)]
fn group_expands<const SOURCE: bool>(
    effects: &Option<rustc_hash::FxHashMap<usize, bool>>,
    request: GroupRequest,
    cached: super::BreakEffect,
    source: &Instruction<'_>,
) -> bool {
    if SOURCE && let Some(effects) = effects {
        matches!(request, GroupRequest::Expanded)
            || effects
                .get(&(source as *const _ as usize))
                .copied()
                .unwrap_or(false)
    } else {
        cached.preferred_breaks()
    }
}

fn flush_suffixes<'a, S: Copy>(
    suffixes: &mut Vec<LineSuffix<'a, S>>,
    cursor: &mut Cursor<'a, S>,
    line: Option<&'a Instruction<'a>>,
    mode: &mut Mode,
    indent: &mut S,
    output: &mut OutputView,
) {
    debug_assert!(!suffixes.is_empty(), "flush requires pending suffixes");
    if let Some(line) = line {
        // The line invalidates the fit before the suffixes it flushes run.
        output.invalidate_line(*mode);
        cursor.enter(std::slice::from_ref(line), false, None);
    }
    for suffix in suffixes.drain(..).rev() {
        cursor.enter(suffix.elements, false, Some(*mode));
        cursor.suffix_scopes.push(SuffixScope {
            frame_depth: cursor.suspended.len(),
            restore_indent: *indent,
        });
        *mode = suffix.mode;
        *indent = suffix.indent;
    }
}

struct ProbeRequest<'a, 'pending, K> {
    current: Frame<'a>,
    pending: &'pending [Frame<'a>],
    continuation: Option<Frame<'a>>,
    kind: K,
    has_line_suffix: bool,
    fills: &'pending [FillState],
    entries: &'pending [Mode],
}

struct PreparedGroup {
    summary: FlatSummary,
    end_offset: usize,
}

impl ProbeKind for PreparedGroup {
    const BOUNDED: bool = false;

    fn continuation(&self) -> Option<ContinuationProbe> {
        Some(ContinuationProbe::Group)
    }

    fn prepare(&self, current: &mut Frame<'_>, width: &mut ProbeWidth) -> bool {
        current.remaining = &current.remaining[self.end_offset..];
        width.advance(self.summary);
        true
    }
}

/// Column state used by fit probes. A line space contributes to a fit
/// only when followed by nonempty text.
#[derive(Default)]
struct ProbeWidth {
    column: usize,
    pending_line_space: bool,
    trailing_space: usize,
}

impl ProbeWidth {
    fn advance(&mut self, summary: FlatSummary) {
        self.column = summary.advance(self.column, &mut self.pending_line_space);
    }

    #[inline(always)]
    fn fits_text<const EXTENDED: bool>(&mut self, text: Text<'_>, line_width: usize) -> bool {
        let source = text.source();
        if EXTENDED && source.is_empty() {
            return true;
        }
        if self.pending_line_space {
            self.column += 1;
            if EXTENDED {
                self.trailing_space += 1;
            }
        }
        self.pending_line_space = false;
        if EXTENDED {
            let trimmed = source.trim_end_matches([' ', '\t']).len();
            self.trailing_space = if trimmed == 0 {
                self.trailing_space + source.len()
            } else {
                source.len() - trimmed
            };
        }
        self.column = text.advance_column(self.column);
        self.column <= line_width
    }
}

#[derive(Default)]
struct Probe<'a, const SOURCE: bool, const EXTENDED: bool> {
    options: PrintOptions,
    modes: Vec<GroupState>,
    frames: Vec<Frame<'a>>,
    fills: Vec<FillContext>,
    entries: Vec<Mode>,
    group_effects: Option<rustc_hash::FxHashMap<usize, bool>>,
}

impl<'a, const SOURCE: bool, const EXTENDED: bool> Probe<'a, SOURCE, EXTENDED> {
    fn fits<K: ProbeKind>(
        &mut self,
        request: ProbeRequest<'a, '_, K>,
        parents: &[GroupState],
        output: &OutputView,
        line_width: usize,
        incoming_mode: Mode,
        committed_groups: &[Option<Mode>],
    ) -> bool {
        let ProbeRequest {
            mut current,
            pending: pending_frames,
            continuation,
            mut kind,
            mut has_line_suffix,
            fills: parent_fills,
            entries: parent_entries,
        } = request;
        let mut measure = ProbeWidth {
            column: output.column,
            ..ProbeWidth::default()
        };
        let prepared = kind.prepare(&mut current, &mut measure);
        if measure.column > line_width {
            return false;
        }
        let Self {
            options,
            modes,
            frames,
            fills,
            entries,
            group_effects,
        } = self;
        let mut fills = BorrowedStack::new(parent_fills, fills);
        let mut entries = BorrowedStack::new(parent_entries, entries);
        // Newly entered Fills have no committed separator modes. In a valid,
        // balanced Fill, each entry inherits the Fill mode; its groups restore
        // that mode before EndFillPart, so part push/pop pairs are identities.
        // Count these Fills instead of storing their scopes. Their entry tags
        // must not consume the borrowed contexts of Fills already being printed.
        let mut uncommitted_fills = 0usize;
        modes.clear();
        frames.clear();
        if let Some(continuation) = continuation {
            frames.push(continuation);
        }
        let mut mode = Mode::Flat;
        if prepared {
            mode = incoming_mode;
        } else if let Some(ContinuationProbe::Group) = kind.continuation() {
            modes.push(GroupState {
                restore_mode: incoming_mode,
            });
        }
        let mut cursor = ProbeCursor {
            current,
            frames,
            parents: pending_frames,
            parent_len: pending_frames.len(),
        };
        let mut parent_len = parents.len();
        while let Some((source_element, flat)) = cursor.next(&mut mode) {
            // As in the print loop, plain text needs no flat projection.
            if let Instruction::Text { source, width } = *source_element {
                if !measure.fits_text::<EXTENDED>(Text::from_parts(source, width), line_width) {
                    return false;
                }
                continue;
            }
            let flattened;
            let element = if flat {
                let Some(element) = source_element.flattened() else {
                    continue;
                };
                flattened = element;
                &flattened
            } else {
                source_element
            };
            match *element {
                Instruction::TextIfBreak { .. } if mode == Mode::Flat => continue,
                Instruction::TextIfFlat { .. } if mode == Mode::Break => continue,
                Instruction::Text { source, width }
                | Instruction::TextIfBreak { source, width }
                | Instruction::TextIfFlat { source, width } => {
                    if !measure.fits_text::<EXTENDED>(Text::from_parts(source, width), line_width) {
                        return false;
                    }
                }
                Instruction::IndentPadding(used) => {
                    if !measure.fits_text::<EXTENDED>(indent::padding(used, *options), line_width) {
                        return false;
                    }
                }
                Instruction::StartLineSuffix { end_offset } => {
                    if kind.layout_dependency() {
                        return true;
                    }
                    has_line_suffix = true;
                    cursor.current.remaining = &cursor.current.remaining[end_offset as usize..];
                }
                Instruction::EndLineSuffix => {
                    unreachable!("fit probes skip complete line suffix scopes")
                }
                Instruction::LineSuffixBoundary => {
                    if has_line_suffix {
                        return false;
                    }
                }
                Instruction::SoftLine
                | Instruction::NormalLine
                | Instruction::SoftLiteralLine
                | Instruction::NormalLiteralLine
                    if mode == Mode::Flat =>
                {
                    if flat_line_space(element).is_some() {
                        if kind.line(measure.pending_line_space) {
                            return true;
                        }
                        measure.pending_line_space = true;
                    }
                }
                Instruction::SoftLine
                | Instruction::NormalLine
                | Instruction::HardLine
                | Instruction::HardLineOnly
                | Instruction::SoftLiteralLine
                | Instruction::NormalLiteralLine
                | Instruction::LiteralLine
                | Instruction::LiteralLineOnly
                | Instruction::LiteralLineAtCurrentIndent => return true,
                Instruction::IndentedLineGroup(_) => {
                    if kind.layout_dependency()
                        || mode == Mode::Break
                        || kind.line(measure.pending_line_space)
                    {
                        return true;
                    }
                    measure.pending_line_space = true;
                }
                Instruction::StartGroup {
                    request,
                    effect,
                    id,
                    ..
                } => {
                    if id.is_some() && kind.layout_dependency() {
                        return true;
                    }
                    let expand =
                        group_expands::<SOURCE>(group_effects, request, effect, source_element);
                    if expand && K::BOUNDED {
                        return false;
                    }
                    let group_mode = if expand { Mode::Break } else { mode };
                    modes.push(GroupState { restore_mode: mode });
                    mode = group_mode;
                }
                Instruction::StartGroupWithFlatWidth {
                    summary,
                    end_offset,
                } => {
                    // A fit summary can coalesce line spaces that printing
                    // preserves. Do not extend a batch across this opaque scope.
                    if kind.layout_dependency() {
                        return true;
                    }
                    if !EXTENDED && mode == Mode::Flat {
                        measure.advance(summary);
                        if measure.column > line_width {
                            return false;
                        }
                        cursor.current.remaining = &cursor.current.remaining[end_offset as usize..];
                    } else {
                        modes.push(GroupState { restore_mode: mode });
                    }
                }
                Instruction::EndGroup(_) => {
                    if let Some(group) = modes.pop() {
                        mode = group.restore_mode;
                    } else {
                        parent_len = parent_len
                            .checked_sub(1)
                            .expect("fit probe closes an active group scope");
                        mode = parents[parent_len].restore_mode;
                    }
                    if K::BOUNDED && modes.is_empty() {
                        mode = Mode::Flat;
                    }
                }
                Instruction::Conditional(conditional)
                | Instruction::FlatConditional(conditional) => {
                    if conditional.test.is_named() && kind.layout_dependency() {
                        return true;
                    }
                    let selected = conditional
                        .test
                        .matches(mode, committed_groups, *options)
                        .unwrap_or(false);
                    let fragment = conditional.branch(selected);
                    cursor.enter(
                        fragment.elements(),
                        matches!(element, Instruction::FlatConditional(_)),
                        None,
                    );
                }
                Instruction::Fragment { elements, .. } => cursor.enter(elements.get(), false, None),
                Instruction::FlatFragment { elements, .. } => {
                    cursor.enter(elements.get(), true, None)
                }
                Instruction::SourceGroup(group) => {
                    if !SOURCE {
                        unreachable!("source groups require their probe specialization");
                    }
                    if kind.layout_dependency() {
                        return true;
                    }
                    let expanded = matches!(group.request(), GroupRequest::Expanded);
                    if expanded && K::BOUNDED {
                        return false;
                    }
                    let group_mode = if expanded { Mode::Break } else { mode };
                    let fragment = if group_mode == Mode::Break {
                        group.fallback_ref()
                    } else {
                        group.primary_ref()
                    };
                    cursor.enter(fragment.elements(), false, Some(mode));
                    mode = group_mode;
                }
                Instruction::CompactGroup(group) => {
                    if kind.layout_dependency() {
                        return true;
                    }
                    let fragment = if mode == Mode::Flat {
                        group.primary_ref()
                    } else {
                        group.fallback_ref()
                    };
                    cursor.enter(fragment.elements(), false, Some(mode));
                }
                Instruction::SoftLineIfGroupBreaks(id) => {
                    if kind.layout_dependency() {
                        return true;
                    }
                    if mode == Mode::Flat {
                        continue;
                    }
                    let named = committed_groups[id.index()];
                    if named == Some(Mode::Break) {
                        return true;
                    }
                }
                Instruction::BreakParent
                | Instruction::Cursor
                | Instruction::StartLabel(_)
                | Instruction::EndLabel => {}
                Instruction::Trim => {
                    if EXTENDED {
                        if kind.layout_dependency() {
                            return true;
                        }
                        measure.column = measure.column.saturating_sub(measure.trailing_space);
                        measure.trailing_space = 0;
                    }
                }
                Instruction::StartFill if !K::BOUNDED => {
                    uncommitted_fills += 1;
                }
                Instruction::EndFill if !K::BOUNDED => {
                    if uncommitted_fills != 0 {
                        uncommitted_fills -= 1;
                    } else {
                        fills.pop().expect("fit probe closes an active fill scope");
                    }
                }
                Instruction::StartFillPart { .. } if !K::BOUNDED && uncommitted_fills == 0 => {
                    entries.push(mode);
                    let fill = fills.last_mut().expect("fit entry belongs to a fill");
                    // Live scopes retain their committed next separator. The
                    // remaining entries then use the Fill's original mode.
                    mode = if fill.separator {
                        fill.separator = false;
                        fill.separator_mode
                    } else {
                        fill.separator = true;
                        fill.separator_mode = fill.mode;
                        fill.mode
                    };
                }
                Instruction::EndFillPart if !K::BOUNDED && uncommitted_fills == 0 => {
                    mode = entries
                        .pop()
                        .expect("fit probe closes an active entry scope");
                }
                Instruction::StartFill => {
                    if kind.layout_dependency() {
                        return true;
                    }
                }
                Instruction::EndFill => {
                    if kind.end_fill() {
                        return true;
                    }
                }
                Instruction::StartFillPart { end_offset } => {
                    if kind.start_entry(measure.column, measure.pending_line_space, || {
                        cursor.ends_fill_after_part(end_offset)
                    }) {
                        return true;
                    }
                }
                Instruction::EndFillPart => {
                    if kind.end_entry() {
                        return true;
                    }
                }
                Instruction::StartIndentIfBreak { .. } => {
                    if kind.layout_dependency() {
                        return true;
                    }
                }
                Instruction::StartIndent
                | Instruction::StartAbsoluteIndent { .. }
                | Instruction::StartAbsoluteIndentPrefix(_)
                | Instruction::StartIndentPart(_)
                | Instruction::EndIndent
                | Instruction::StartAlign { .. }
                | Instruction::EndAlign { .. }
                | Instruction::StartSpaceIndent(_)
                | Instruction::StartAlignText(_)
                | Instruction::StartDedent
                | Instruction::StartMarkRoot
                | Instruction::StartDedentToRoot
                | Instruction::EndRichIndent(_) => {}
            }
        }
        measure.column <= line_width
    }
}
