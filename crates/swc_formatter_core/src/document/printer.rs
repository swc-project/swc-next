//! Interpretation of flat formatting instructions and bounded fit probes.

use std::{fmt, range::Range};

use super::{
    AlignText, Condition, ConditionTarget, Doc, FlatSummary, Fragment, Group, GroupId,
    GroupRequest, Instruction, indent, instruction::IndentPart, layout::Mode, text::Text,
};
use crate::{IndentStyle, LineEnding, PrintOptions};
use swc_next_allocator::{Allocator, vec::ArenaVec};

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

/// Keep bounded Fill checkpoints separate from scans through a continuation.
trait ProbeKind {
    const BOUNDED: bool;

    fn continuation(&self) -> Option<ContinuationProbe> {
        None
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
    /// The frame starts after this flat prefix, in the enclosing mode.
    Prepared(FlatSummary),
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

/// The active frame and continuation seen by group and Fill probes.
#[derive(Clone, Copy)]
struct PrintPosition<'a, 'pending> {
    current: Frame<'a>,
    pending: &'pending [Frame<'a>],
    mode: Mode,
    has_line_suffix: bool,
}

struct Trial<'a, 'p> {
    position: PrintPosition<'a, 'p>,
    modes: &'p [GroupState],
    stop: Option<GroupId>,
    fills: &'p FillStack,
    entries: &'p [Mode],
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

    fn current(&mut self) -> (&mut FillState, &mut usize) {
        let fill = self
            .contexts
            .last_mut()
            .expect("entries belong to an active fill");
        let batch = self
            .batches
            .last_mut()
            .expect("fill entries retain their scope's batch");
        (fill, batch)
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

/// Owns live group and Fill scopes and the scratch space for probing their continuations.
struct Layout<'a, 'groups, const EXTENDED: bool> {
    probe: Probe<'a, EXTENDED>,
    line_width: usize,
    modes: ArenaVec<'a, GroupState>,
    group_modes: &'groups mut [Option<Mode>],
    fills: FillStack,
    entries: Vec<Mode>,
}

impl<'a, const EXTENDED: bool> Layout<'a, '_, EXTENDED> {
    fn fits(
        &mut self,
        position: PrintPosition<'a, '_>,
        kind: ContinuationProbe,
        resume: Option<Frame<'a>>,
        output: &OutputView,
    ) -> bool {
        self.probe.fits(
            ProbeRequest {
                current: position.current,
                pending: position.pending,
                continuation: resume,
                kind,
                has_line_suffix: position.has_line_suffix,
                fills: self.fills.contexts(),
                entries: &self.entries,
            },
            &self.modes,
            output,
            self.line_width,
            position.mode,
            self.group_modes,
        )
    }

    // Share candidate selection across indentation models.
    #[inline(never)]
    fn select_group(
        &mut self,
        group: impl Group<'a>,
        position: PrintPosition<'a, '_>,
        output: &mut OutputView,
    ) -> (Fragment<'a>, Mode) {
        let inherit_flat = output.start_group(position.mode);
        let (selected, mode) = group.select(inherit_flat, |fragment| {
            let current = Frame {
                restore_mode: Some(position.mode),
                ..Frame::new(fragment.elements())
            };
            self.fits(
                PrintPosition {
                    current,
                    ..position
                },
                ContinuationProbe::Candidate,
                Some(position.current),
                output,
            )
        });
        if let Some(id) = group.id() {
            self.group_modes[id.index()] = Some(mode);
        }
        (selected, mode)
    }

    // Fill's checkpoints and batch initialization must not increase register
    // pressure in the main interpreter, where ordinary text dominates.
    #[inline(never)]
    fn fill_entry(&mut self, position: PrintPosition<'a, '_>, output: &OutputView) -> Mode {
        let PrintPosition {
            current,
            pending,
            mode: incoming_mode,
            has_line_suffix,
        } = position;
        let (fill, batch) = self.fills.current();
        if fill.separator {
            fill.separator = false;
            return fill.separator_mode;
        }
        fill.separator = true;
        if *batch != 0 {
            *batch -= 1;
            fill.separator_mode = Mode::Flat;
            return Mode::Flat;
        }
        let mut measurement = FillMeasurement::default();
        // A bounded Fill decision does not consume a pending remeasurement
        // request from a group in the print continuation.
        let pair_fits = self.probe.fits(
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
                    line_width: self.line_width,
                },
                has_line_suffix,
                fills: &[],
                entries: &[],
            },
            &self.modes,
            output,
            self.line_width,
            incoming_mode,
            self.group_modes,
        );
        if pair_fits || measurement.flat_pairs != 0 {
            *batch = measurement.flat_pairs.saturating_sub(1);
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

struct Cursor<'a, S> {
    flat: bool,
    restore_mode: Option<Mode>,
    suspended: Vec<Frame<'a>>,
    suffix_scopes: Vec<SuffixScope<S>>,
}

impl<'a, S: Copy> Cursor<'a, S> {
    fn frame(&self, remaining: &'a [Instruction<'a>]) -> Frame<'a> {
        Frame {
            remaining,
            flat: self.flat,
            restore_mode: self.restore_mode,
        }
    }

    fn enter(
        &mut self,
        remaining: &mut &'a [Instruction<'a>],
        elements: &'a [Instruction<'a>],
        flat: bool,
        restore_mode: Option<Mode>,
    ) {
        self.suspended.push(self.frame(remaining));
        *remaining = elements;
        self.flat = flat;
        self.restore_mode = restore_mode;
    }

    fn next(
        &mut self,
        remaining: &mut &'a [Instruction<'a>],
        mode: &mut Mode,
        indent: &mut S,
        floor: usize,
    ) -> Option<&'a Instruction<'a>> {
        loop {
            if let Some(element) = remaining.split_off_first() {
                return Some(element);
            }
            if let Some(restore) = self.restore_mode {
                *mode = restore;
            }
            if let Some(scope) = self.suffix_scopes.last()
                && scope.frame_depth == self.suspended.len()
            {
                *indent = scope.restore_indent;
                self.suffix_scopes.pop();
            }
            if self.suspended.len() <= floor {
                return None;
            }
            let parent = self.suspended.pop()?;
            *remaining = parent.remaining;
            self.flat = parent.flat;
            self.restore_mode = parent.restore_mode;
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

impl GroupId {
    pub(super) fn measured_break(self, measured: &[Option<Mode>]) -> bool {
        measured.get(self.index()) == Some(&Some(Mode::Break))
    }
}

impl Condition<'_> {
    fn matches(
        self,
        current: Mode,
        groups: &[Option<Mode>],
        measured: &[Option<Mode>],
        options: PrintOptions,
    ) -> Option<bool> {
        match self {
            Self::Break(target) => target.mode(current, groups).map(|mode| mode == Mode::Break),
            Self::IndentWidth(range) => Some(range.contains(options.indent_width)),
            Self::MeasuredBreak(ids) => {
                Some(ids.get().iter().any(|id| id.measured_break(measured)))
            }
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
struct Indentation<'a> {
    levels: usize,
    alignment: usize,
    alignments: usize,
    // A queued line suffix can outlive the scope that declared its root.
    root: Option<&'a Self>,
}

impl Indentation<'_> {
    fn absolute(mut self, width: usize, options: PrintOptions) -> Self {
        let unit = usize::from(options.indent_width.value());
        let (levels, alignment) = match width.checked_div(unit) {
            Some(levels) => (levels, width % unit),
            None => (0, width),
        };
        if alignment != 0 {
            self = self.aligned(alignment);
        }
        if levels != 0 {
            // Align before indent so tabs retain the existing alignment flush.
            self = self.indented(options);
            self.levels += levels - 1;
        }
        self
    }

    fn width(self, options: PrintOptions) -> usize {
        self.levels * usize::from(options.indent_width.value()) + self.alignment
    }

    fn aligned(mut self, width: usize) -> Self {
        self.alignment += width;
        self.alignments += 1;
        self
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
    fn mark_root(&mut self, state: Self::State, allocator: &'a Allocator) -> Self::State;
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
    type State = Indentation<'a>;
    const RICH: bool = false;
    fn indent(&mut self, s: Self::State, o: PrintOptions) -> Self::State {
        s.indented(o)
    }
    fn align(&mut self, s: Self::State, width: usize) -> Self::State {
        s.aligned(width)
    }
    fn unalign(&mut self, mut s: Self::State, width: usize) -> Self::State {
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
    fn absolute(&mut self, s: Self::State, width: usize, o: PrintOptions) -> Self::State {
        self.root(s).absolute(width, o)
    }
    fn spaces(&mut self, mut s: Self::State, width: usize, o: PrintOptions) -> Self::State {
        debug_assert_eq!(o.indent_style, IndentStyle::Space);
        s.alignment += width;
        s
    }
    fn align_text(&mut self, _: Self::State, _: &'a AlignText<'a>, _: PrintOptions) -> Self::State {
        unreachable!("rich indent flag is required")
    }
    fn dedent(&mut self, _: Self::State, _: PrintOptions) -> Self::State {
        unreachable!("rich indent flag is required")
    }
    fn mark_root(&mut self, mut s: Self::State, allocator: &'a Allocator) -> Self::State {
        if s.root.is_some() || !self.is_empty(s) {
            s.root = Some(allocator.alloc(s));
        }
        s
    }
    fn root(&self, s: Self::State) -> Self::State {
        s.root.copied().unwrap_or_default()
    }
    fn width(&self, s: Self::State, o: PrintOptions) -> usize {
        s.width(o)
    }
    fn is_empty(&self, s: Self::State) -> bool {
        s.levels == 0 && s.alignment == 0
    }
    fn non_whitespace(&self, _: Self::State) -> bool {
        false
    }
    fn emit(&mut self, s: Self::State, text: &mut String, o: PrintOptions) {
        match o.indent_style {
            IndentStyle::Space => indent::append_whitespace(text, IndentStyle::Space, s.width(o)),
            IndentStyle::Tab => {
                indent::append_whitespace(text, IndentStyle::Tab, s.levels);
                indent::append_whitespace(text, IndentStyle::Space, s.alignment);
            }
        }
    }
    fn generated_tabs_in_suffix(&self, s: Self::State, bytes: usize) -> usize {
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
    fn mark_root(&mut self, s: Self::State, _: &'a Allocator) -> Self::State {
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
    let groups = group_slots(doc.allocator, doc.group_count as usize);
    if doc.root.rich_indent(options.indent_style) {
        print_impl::<EXTENDED, INDENT_SLOTS, indent::Rich<'a>>(
            doc, options, line_width, target, text, groups, None,
        )
    } else {
        print_impl::<EXTENDED, INDENT_SLOTS, SimpleIndent>(
            doc, options, line_width, target, text, groups, None,
        )
    }
}

fn group_slots(allocator: &Allocator, count: usize) -> &mut [Option<Mode>] {
    let mut slots = ArenaVec::with_capacity_in(count, allocator);
    slots.resize(count, None);
    slots.into_bump_slice_mut()
}

// Keep the interpreter's register allocation independent of syntax construction.
#[inline(never)]
fn print_impl<'a, const EXTENDED: bool, const INDENT_SLOTS: usize, M: IndentModel<'a>>(
    doc: Doc<'a>,
    options: PrintOptions,
    line_width: usize,
    target: Target,
    text: String,
    group_modes: &mut [Option<Mode>],
    trial: Option<Trial<'a, '_>>,
) -> Result<PrintResult, CursorError> {
    let Doc {
        root, allocator, ..
    } = doc;
    // Trials always print the initial alternatives. A single traversal also
    // supplies any nested choices, without recursively starting more trials.
    let measured =
        if trial.is_none() && root.summary.0 & super::FragmentSummary::MEASURED_BREAKS != 0 {
            let count = group_modes.len();
            let (retained, trial) = group_slots(allocator, count * 2).split_at_mut(count);
            Measurements { retained, trial }
        } else {
            Measurements::default()
        };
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
    let modes = ArenaVec::with_capacity_in(8, allocator);
    let mut mode = Mode::Break;
    let probe = Probe::<EXTENDED> {
        options,
        measured,
        modes: Vec::new(),
        frames: Vec::new(),
        fills: Vec::new(),
        entries: Vec::new(),
        group_effects: root.requires_group_analysis().then(|| GroupEffects {
            values: super::breaks::analyze(elements, options, &[]),
            complete: true,
        }),
    };
    let mut remaining = elements;
    let mut cursor = Cursor {
        flat: false,
        restore_mode: None,
        suspended: Vec::new(),
        suffix_scopes: Vec::new(),
    };
    let mut layout = Layout {
        probe,
        line_width,
        modes,
        group_modes,
        fills: FillStack::default(),
        entries: Vec::new(),
    };
    // Fit probes may look through the end of the trial into the host's
    // continuation. Printing must stop at the end of the candidate itself.
    let mut floor = 0;
    if let Some(trial) = &trial {
        cursor.suspended.extend_from_slice(trial.position.pending);
        cursor.suspended.push(trial.position.current);
        floor = cursor.suspended.len();
        layout.modes.extend_from_slice_copy(trial.modes);
        layout
            .fills
            .contexts
            .extend_from_slice(&trial.fills.contexts);
        layout.fills.batches.extend_from_slice(&trial.fills.batches);
        layout.entries.extend_from_slice(trial.entries);
    }
    loop {
        let Some(source_element) = cursor.next(&mut remaining, &mut mode, &mut indent, floor)
        else {
            if !suffixes.is_empty() {
                remaining = flush_suffixes(
                    &mut suffixes,
                    &mut cursor,
                    remaining,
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
        let element = if cursor.flat {
            let Some(element) = source_element.flattened() else {
                continue;
            };
            flattened = element;
            &flattened
        } else {
            source_element
        };
        let position = || PrintPosition {
            current: cursor.frame(remaining),
            pending: &cursor.suspended,
            mode,
            has_line_suffix: !suffixes.is_empty(),
        };
        match *element {
            Instruction::Fragment { elements, .. } => {
                cursor.enter(&mut remaining, elements.get(), false, None)
            }
            Instruction::FlatFragment { elements, .. } => {
                cursor.enter(&mut remaining, elements.get(), true, None)
            }
            Instruction::CompactGroup(group) => {
                let (selected, selected_mode) =
                    layout.select_group(group, position(), &mut output.view);
                cursor.enter(&mut remaining, selected.elements(), false, Some(mode));
                mode = selected_mode;
            }
            Instruction::SourceGroup(group) => {
                let (selected, selected_mode) =
                    layout.select_group(group, position(), &mut output.view);
                cursor.enter(&mut remaining, selected.elements(), false, Some(mode));
                mode = selected_mode;
            }
            Instruction::SoftLineIfGroupBreaks(id) => {
                if layout.group_modes[id.index()] == Some(Mode::Break) && mode == Mode::Break {
                    if !suffixes.is_empty() {
                        remaining = flush_suffixes(
                            &mut suffixes,
                            &mut cursor,
                            remaining,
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
                    remaining = flush_suffixes(
                        &mut suffixes,
                        &mut cursor,
                        remaining,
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
                    remaining = flush_suffixes(
                        &mut suffixes,
                        &mut cursor,
                        remaining,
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
                if mode == Mode::Break
                    && let Condition::MeasuredBreak(ids) = conditional.test
                    && ids
                        .get()
                        .iter()
                        .any(|id| layout.probe.measured.retained.get(id.index()) == Some(&None))
                {
                    let margin = output.model.width(indent, options);
                    layout.probe.measure_layout::<INDENT_SLOTS, M>(
                        &doc,
                        conditional,
                        ids.get(),
                        line_width.saturating_sub(margin),
                        output.view.column.saturating_sub(margin),
                        Trial {
                            stop: match ids.get() {
                                [only] => Some(*only),
                                _ => None,
                            },
                            position: position(),
                            modes: &layout.modes,
                            fills: &layout.fills,
                            entries: &layout.entries,
                        },
                    )?;
                }
                let Some(selected) = conditional.test.matches(
                    mode,
                    layout.group_modes,
                    layout.probe.measured.retained,
                    options,
                ) else {
                    continue;
                };
                let fragment = conditional.branch(selected);
                cursor.enter(
                    &mut remaining,
                    fragment.elements(),
                    matches!(element, Instruction::FlatConditional(_)),
                    None,
                );
            }
            Instruction::StartLineSuffix { end_offset } => {
                let (contents, rest) = remaining.split_at(end_offset as usize);
                suffixes.push(LineSuffix {
                    elements: &contents[..contents.len() - 1],
                    mode,
                    indent,
                });
                remaining = rest;
            }
            Instruction::EndLineSuffix => {
                unreachable!("line suffix scopes are queued as complete content")
            }
            Instruction::LineSuffixBoundary => {
                if !suffixes.is_empty() {
                    // Layout is already selected; flushing only needs a newline.
                    const LINE_BREAK: &[Instruction<'_>] = &[Instruction::HardLineOnly];
                    cursor.enter(&mut remaining, LINE_BREAK, false, None);
                }
            }
            Instruction::IndentedLineGroup(id) => {
                // The group contributes just a pending space. Measure the continuation
                // in the enclosing mode, before committing the group's own mode.
                let fits = output.view.start_group(mode)
                    || layout.fits(
                        position(),
                        ContinuationProbe::Prepared(FlatSummary {
                            ends_with_line: true,
                            ..Default::default()
                        }),
                        None,
                        &output.view,
                    );
                if fits {
                    layout.group_modes[id.index()] = Some(Mode::Flat);
                    output.write(Text::new(" "), options);
                } else {
                    layout.group_modes[id.index()] = Some(Mode::Break);
                    cursor.enter(
                        &mut remaining,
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
                    group_expands(&layout.probe.group_effects, request, effect, source_element);
                let inherit_flat = output.view.start_group(mode);
                let flat = !expand
                    && (inherit_flat
                        || layout.fits(position(), ContinuationProbe::Group, None, &output.view));
                let group_mode = if flat { Mode::Flat } else { Mode::Break };
                if let Some(id) = id {
                    layout.group_modes[id.index()] = Some(group_mode);
                    // Once the sole observed body has a mode, its contents
                    // and the rest of the candidate cannot affect the choice.
                    if trial.as_ref().is_some_and(|t| t.stop == Some(id)) {
                        return Ok(PrintResult {
                            text: output.text,
                            cursor_range: None,
                        });
                    }
                }
                layout.modes.push(GroupState { restore_mode: mode });
                mode = group_mode;
            }
            Instruction::StartGroupWithFlatWidth {
                summary,
                end_offset,
            } => {
                let (group, rest) = remaining.split_at(end_offset as usize);
                let mut at = position();
                let kind = if EXTENDED {
                    ContinuationProbe::Group
                } else {
                    at.current.remaining = rest;
                    ContinuationProbe::Prepared(summary)
                };
                let flat =
                    output.view.start_group(mode) || layout.fits(at, kind, None, &output.view);
                if flat {
                    remaining = rest;
                    output.write_flat_group(group, summary, options);
                    continue;
                }
                layout.modes.push(GroupState { restore_mode: mode });
                mode = Mode::Break;
            }
            Instruction::EndGroup(_) => {
                mode = layout
                    .modes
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
                let binding = target.mode(mode, layout.group_modes);
                if cursor.flat || binding.is_none() {
                    let (contents, rest) = remaining.split_at(end_offset as usize);
                    remaining = rest;
                    if binding.is_some() {
                        let (body, end) = contents.split_at(contents.len() - 1);
                        if binding == Some(if negate { Mode::Flat } else { Mode::Break }) {
                            indents.push(indent);
                            indent = output.model.indent(indent, options);
                            // Restore indentation after the projected body completes.
                            cursor.enter(&mut remaining, end, false, None);
                        }
                        cursor.enter(&mut remaining, body, true, None);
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
                indent = output.model.mark_root(indent, allocator);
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
                if suffixes.is_empty() && !output.view.remeasure_group {
                    let (rest, complete) =
                        output.write_fill_prefix(remaining, indent, options, line_width);
                    remaining = rest;
                    if complete {
                        continue;
                    }
                }
                layout.fills.start(mode);
            }
            Instruction::EndFill => layout.fills.end(),
            Instruction::StartFillPart { .. } => {
                let entry_mode = layout.fill_entry(position(), &output.view);
                layout.entries.push(mode);
                mode = entry_mode;
            }
            Instruction::EndFillPart => {
                mode = layout
                    .entries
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
    debug_assert_eq!(
        layout.modes.len(),
        trial.as_ref().map_or(0, |t| t.modes.len())
    );
    debug_assert!(match trial.as_ref() {
        Some(t) =>
            layout.fills.contexts.len() == t.fills.contexts.len()
                && layout.fills.batches.len() == t.fills.batches.len(),
        None => layout.fills.is_empty(),
    });
    debug_assert_eq!(
        layout.entries.len(),
        trial.as_ref().map_or(0, |t| t.entries.len())
    );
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

// A measured group emits only single-column ASCII and line spaces.
// Fitting merges adjacent line spaces, so count the bytes actually written.
#[inline(never)]
fn append_flat_group(text: &mut String, contents: &[Instruction<'_>]) -> usize {
    let start = text.len();
    for element in contents {
        match *element {
            Instruction::Text { source, .. } | Instruction::TextIfFlat { source, .. } => {
                let source = source.as_str();
                // Most punctuation and separators contain just one byte.
                if let [byte] = source.as_bytes() {
                    text.push(char::from(*byte));
                } else {
                    text.push_str(source);
                }
            }
            Instruction::NormalLine => text.push(' '),
            _ => {}
        }
    }
    text.len() - start
}

fn append_text_lines(text: &mut String, source: &str, ending: LineEnding) {
    let mut lines = source.split('\n');
    text.push_str(lines.next().unwrap_or_default());
    for line in lines {
        ending.write_to(text);
        text.push_str(line);
    }
}

#[cold]
fn trim_text(text: &mut String, cursors: &mut [Option<usize>; 2]) -> usize {
    let len = text.trim_end_matches([' ', '\t']).len();
    let trimmed = text.len() - len;
    text.truncate(len);
    for position in cursors.iter_mut().flatten() {
        *position = (*position).min(len);
    }
    trimmed
}

impl<'a, M: IndentModel<'a>, const INDENT_SLOTS: usize> Output<'a, M, INDENT_SLOTS> {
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
        self.view.column += append_flat_group(&mut self.text, contents);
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
        mut remaining: &'a [Instruction<'a>],
        indent: M::State,
        options: PrintOptions,
        line_width: usize,
    ) -> (&'a [Instruction<'a>], bool) {
        let Some(([prefix @ .., Instruction::Text { source, width }], mut rest)) =
            fill_part(remaining)
        else {
            return (remaining, false);
        };
        if !prefix
            .iter()
            .all(|piece| matches!(piece, Instruction::Text { .. }))
        {
            return (remaining, false);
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
            remaining = tail;
            word = next;
            rest = after;
        }
        if let [Instruction::EndFill, after @ ..] = rest {
            self.write_fill_word(prefix, word, options);
            return (after, true);
        }
        (remaining, false)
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
            append_text_lines(&mut self.text, source, options.line_ending);
        } else {
            self.text.push_str(source);
        }
        self.view.column = text.advance_column(self.view.column);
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
    fn trim_for_layout(&mut self, options: PrintOptions) {
        self.write_indent(options);
        let bytes = trim_text(&mut self.text, &mut self.cursors);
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
            trim_text(&mut self.text, &mut self.cursors);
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

#[derive(Default)]
struct GroupEffects {
    values: rustc_hash::FxHashMap<usize, bool>,
    // In a complete analysis, an unvisited group belongs to an independent
    // state and does not inherit breaks. A local trial only overrides its branch.
    complete: bool,
}

// Use cached effects unless source group states or indentation choices
// require a graph traversal for this print configuration.
#[inline(always)]
fn group_expands(
    effects: &Option<GroupEffects>,
    request: GroupRequest,
    cached: super::BreakEffect,
    source: &Instruction<'_>,
) -> bool {
    if let Some(effects) = effects {
        matches!(request, GroupRequest::Expanded)
            || effects
                .values
                .get(&(source as *const _ as usize))
                .copied()
                .unwrap_or_else(|| !effects.complete && cached.preferred_breaks())
    } else {
        cached.preferred_breaks()
    }
}

#[inline(never)]
fn flush_suffixes<'a, S: Copy>(
    suffixes: &mut Vec<LineSuffix<'a, S>>,
    cursor: &mut Cursor<'a, S>,
    mut remaining: &'a [Instruction<'a>],
    line: Option<&'a Instruction<'a>>,
    mode: &mut Mode,
    indent: &mut S,
    output: &mut OutputView,
) -> &'a [Instruction<'a>] {
    debug_assert!(!suffixes.is_empty(), "flush requires pending suffixes");
    if let Some(line) = line {
        // The line invalidates the fit before the suffixes it flushes run.
        output.invalidate_line(*mode);
        cursor.enter(&mut remaining, std::slice::from_ref(line), false, None);
    }
    for suffix in suffixes.drain(..).rev() {
        cursor.enter(&mut remaining, suffix.elements, false, Some(*mode));
        cursor.suffix_scopes.push(SuffixScope {
            frame_depth: cursor.suspended.len(),
            restore_indent: *indent,
        });
        *mode = suffix.mode;
        *indent = suffix.indent;
    }
    remaining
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

/// Each trial also binds ordinary named groups. Only copy the modes that
/// the enclosing choice watches, so other groups can refit in the new layout.
#[derive(Default)]
struct Measurements<'a> {
    retained: &'a mut [Option<Mode>],
    trial: &'a mut [Option<Mode>],
}

#[derive(Default)]
struct Probe<'a, const EXTENDED: bool> {
    options: PrintOptions,
    measured: Measurements<'a>,
    modes: Vec<GroupState>,
    frames: Vec<Frame<'a>>,
    fills: Vec<FillContext>,
    entries: Vec<Mode>,
    group_effects: Option<GroupEffects>,
}

impl<'a, const EXTENDED: bool> Probe<'a, EXTENDED> {
    // Measure only this choice. Group IDs are unique within the document,
    // so an outer trial can supply the results for nested choices as well.
    #[inline(never)]
    fn measure_layout<const INDENT_SLOTS: usize, M: IndentModel<'a>>(
        &mut self,
        doc: &Doc<'a>,
        choice: &super::Conditional<'a>,
        ids: &[GroupId],
        width: usize,
        column: usize,
        trial: Trial<'a, '_>,
    ) -> Result<(), CursorError> {
        let scope = Doc {
            root: choice.no,
            ..*doc
        };
        let target = Target {
            column,
            cursors: CursorMode::Ignore,
        };
        print_impl::<EXTENDED, INDENT_SLOTS, M>(
            scope,
            self.options,
            width,
            target,
            String::new(),
            self.measured.trial,
            Some(trial),
        )?;
        // Sibling bodies may have different modes. Retain each break before
        // propagating it through the selected layout.
        let mut broken = false;
        for &id in ids {
            let mode = self.measured.trial[id.index()];
            self.measured.retained[id.index()] = mode;
            broken |= mode == Some(Mode::Break);
        }
        if broken {
            let effects =
                super::breaks::analyze(choice.yes.elements(), self.options, self.measured.retained);
            if let Some(previous) = &mut self.group_effects {
                previous.values.extend(effects);
            } else {
                self.group_effects = Some(GroupEffects {
                    values: effects,
                    complete: false,
                });
            }
        }
        Ok(())
    }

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
            current,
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
        let mut mode = Mode::Flat;
        let start = kind.continuation();
        if let Some(ContinuationProbe::Prepared(summary)) = start {
            measure.advance(summary);
            mode = incoming_mode;
        }
        if measure.column > line_width {
            return false;
        }
        let Self {
            options,
            measured,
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
        if let Some(ContinuationProbe::Group) = start {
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
                    let expand = group_expands(group_effects, request, effect, source_element);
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
                        .matches(mode, committed_groups, measured.retained, *options)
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
