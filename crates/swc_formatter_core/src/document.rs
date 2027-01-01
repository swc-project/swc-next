//! Documents and their balanced instruction scopes.
//!
//! See [`instruction`] for how [`Writer`] and [`Doc::decode`] represent
//! Prettier Docs as native instructions.
//!
//! Fit checks and printing read the same instructions. Queries can visit
//! different branches depending on whether they inspect possible output,
//! the primary layout or a request to expand an enclosing group.

mod breaks;
mod decode;
mod encode;
mod facts;
mod group;
mod indent;
mod instruction;
mod labels;
mod layout;
mod line;
mod normalize;
mod printer;
mod query;
#[cfg(test)]
mod tests;
mod text;
mod thin;
mod transform;
mod wire;
mod writer;

pub use decode::DocumentBufferError;
pub use line::{LineMode, LineOptions};
pub use printer::{CursorError, PrintResult};
pub use writer::{FillEntry, FillSeparatorPolicy, GroupScope, IndentScope, Writer};

use std::num::NonZeroU32;
use swc_next_allocator::{Allocator, vec::ArenaVec};

use crate::PrintOptions;
use group::Group;
use instruction::{AlignText, Condition, Conditional, IndentRange, Instruction, RichIndentKind};
use text::Text;
use thin::ThinSlice;

/// A Prettier group `id` and its matching `groupId` references share this
/// document-local identity. Importing a document remaps them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupId(NonZeroU32);

impl GroupId {
    fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }
}

/// Identifies the caller's metadata for Prettier's `label.label` field.
/// [`Writer::import_doc`] preserves these IDs so the caller can resolve them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelId(pub u32);

/// Prettier's optional `groupId` for `ifBreak` and `indentIfBreak`.
#[derive(Debug, Clone, Copy)]
pub enum ConditionTarget {
    /// An omitted `groupId` reads the layout mode at the point of evaluation.
    Current,
    /// A supplied `groupId` reads the layout decision for the matching `group.id`.
    Group(GroupId),
}

/// Options for Prettier's `indentIfBreak(contents, { groupId, negate })`.
#[derive(Debug, Clone, Copy)]
pub struct IndentIfBreakOptions {
    /// The `groupId` to consult. Defaults to [`ConditionTarget::Current`].
    pub target: ConditionTarget,
    /// Set `negate` to indent in flat mode. The default indents in broken mode.
    pub negate: bool,
}

impl Default for IndentIfBreakOptions {
    fn default() -> Self {
        Self {
            target: ConditionTarget::Current,
            negate: false,
        }
    }
}

/// The `shouldBreak` option of Prettier's `group` builder, stored as `group.break`.
/// The native printer tracks break requests from children separately.
#[derive(Debug, Clone, Copy)]
pub enum GroupRequest {
    /// `break: false` lets available space and child breaks determine the layout.
    Auto,
    /// `break: true` requests the broken layout even if the group fits.
    /// JavaScript's `encodeDoc` also maps `break: "propagated"` to this request.
    Expanded,
}

impl From<bool> for GroupRequest {
    fn from(expand: bool) -> Self {
        if expand { Self::Expanded } else { Self::Auto }
    }
}

/// Required expansion joins within a group and stops at conditional groups.
#[derive(Debug, Clone, Copy, Default)]
struct BreakEffect(u8);

impl BreakEffect {
    const REQUIRED: Self = Self(1);

    fn from_request(request: GroupRequest) -> Self {
        match request {
            GroupRequest::Auto => Self::default(),
            GroupRequest::Expanded => Self::REQUIRED,
        }
    }

    fn join(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn preferred_breaks(self) -> bool {
        self.0 != 0
    }
}

/// A complete, balanced piece of a document. Its group IDs belong to the
/// writer that recorded it.
#[derive(Debug, Clone, Copy)]
pub struct Fragment<'a> {
    /// A balanced instruction sequence. Nested fragments can share this storage.
    elements: ThinSlice<'a, Instruction<'a>>,
    /// Break effects and printing requirements of the entire sequence.
    summary: FragmentSummary,
}

const _: () = assert!(std::mem::size_of::<Fragment<'_>>() <= 16);

/// Construction facts travel with every borrowed scope, including flat views.
/// They describe independent properties; projecting a scope does not erase them.
#[derive(Debug, Clone, Copy)]
struct FragmentSummary(u16);

impl FragmentSummary {
    const EMPTY: Self = Self((FragmentCapabilities::Neutral as u16) << 1);

    const REQUIRED: u16 = 1;
    const CAPABILITIES: u16 = 0b110;
    const CONDITIONAL_LINES: u16 = 1 << 3;
    const INTRINSIC_LINES: u16 = 1 << 4;
    const SOURCE_GROUPS: u16 = 1 << 5;
    const RICH_INDENT: u16 = 1 << 6;
    const EXTENDED_PRINT: u16 = 1 << 7;
    const HAS_LABELS: u16 = 1 << 8;
    const NEEDS_GROUP_ANALYSIS: u16 = 1 << 9;
    const MULTILINE_TEXT: u16 = 1 << 10;
    const SPACE_INDENT: u16 = 1 << 11;
    const HAS_ALTERNATIVES: u16 = 1 << 12;
    // Both bindings and references require renaming on document import.
    const HAS_GROUP_IDS: u16 = 1 << 13;
    const HAS_SUFFIX_BOUNDARY: u16 = 1 << 14;
    const MEASURED_BREAKS: u16 = 1 << 15;

    // Structural transforms visit even the inactive states of a source group.
    const STRUCTURAL: u16 =
        Self::HAS_LABELS | Self::MULTILINE_TEXT | Self::HAS_ALTERNATIVES | Self::HAS_GROUP_IDS;

    fn effect(self) -> BreakEffect {
        BreakEffect((self.0 & Self::REQUIRED) as u8)
    }

    fn capabilities(self) -> FragmentCapabilities {
        match (self.0 & Self::CAPABILITIES) >> 1 {
            0 => FragmentCapabilities::General,
            1 => FragmentCapabilities::FlatEligible,
            2 => FragmentCapabilities::Neutral,
            3 => FragmentCapabilities::NeutralWithGroups,
            _ => unreachable!("fragment capabilities are set during construction"),
        }
    }

    fn conditional_lines(self) -> bool {
        self.0 & Self::CONDITIONAL_LINES != 0
    }

    fn has_source_groups(self) -> bool {
        self.0 & Self::SOURCE_GROUPS != 0
    }

    fn intrinsic_lines(self) -> bool {
        self.0 & Self::INTRINSIC_LINES != 0
    }

    fn has_labels(self) -> bool {
        self.0 & Self::HAS_LABELS != 0
    }

    fn has_multiline_text(self) -> bool {
        self.0 & Self::MULTILINE_TEXT != 0
    }
}

/// Both views retain the same complete scope; only the anonymous outer group differs.
#[derive(Debug, Clone, Copy)]
pub struct RecordedGroup<'a> {
    /// One complete Prettier `group(contents)` scope, retained for both views.
    grouped: Fragment<'a>,
}

impl<'a> RecordedGroup<'a> {
    pub fn grouped(self) -> Fragment<'a> {
        self.grouped
    }

    pub fn contents(self) -> Fragment<'a> {
        // Construction retains one complete anonymous Auto group. Its wrapper
        // inherits the contents' effects and capabilities without adding any.
        let elements = self.grouped.elements();
        let elements = &elements[1..elements.len() - 1];
        Fragment {
            elements: ThinSlice::new(elements),
            ..self.grouped
        }
    }
}

/// Width of an ASCII group in flat mode, independent of its starting column.
/// Adjacent `line` instructions contribute one space even across group boundaries.
#[derive(Debug, Clone, Copy, Default)]
struct FlatSummary {
    /// Columns of text, literal spaces and internal separators. Boundary
    /// separators stay pending until the neighboring text is known.
    width: u16,
    /// Without text the whole group can only extend a pending separator.
    has_text: bool,
    /// A `line` precedes the first text and can merge with a preceding separator.
    starts_with_line: bool,
    /// A `line` follows the last text or occurs in a group with no text.
    ends_with_line: bool,
}

impl FlatSummary {
    /// Advances a flat fit probe without consuming pending line spaces twice.
    fn advance(self, column: usize, pending_line: &mut bool) -> usize {
        if self.has_text {
            let column = column
                .saturating_add(usize::from(self.width))
                .saturating_add(usize::from(*pending_line || self.starts_with_line));
            *pending_line = self.ends_with_line;
            column
        } else {
            *pending_line |= self.ends_with_line;
            column
        }
    }
}

/// Combines a completed group's top-level instructions. Cached inner groups are
/// skipped, so closing a chain of nested groups does not visit the same text again.
#[inline(always)]
fn flat_summary(mut elements: &[Instruction<'_>]) -> Option<FlatSummary> {
    let mut summary = FlatSummary::default();
    let mut total_width = 0u64;
    while let Some((element, rest)) = elements.split_first() {
        elements = rest;
        let (width, starts_with_line, ends_with_line) = match element {
            Instruction::Text { source, width } | Instruction::TextIfFlat { source, width } => {
                let width = Text::from_parts(*source, *width).clean_ascii_width()?;
                (width as u64, false, false)
            }
            Instruction::NormalLine => {
                summary.ends_with_line = true;
                continue;
            }
            Instruction::StartGroupWithFlatWidth {
                summary: child,
                end_offset,
            } => {
                elements = &elements[*end_offset as usize..];
                if !child.has_text {
                    summary.ends_with_line |= child.ends_with_line;
                    continue;
                }
                (
                    u64::from(child.width),
                    child.starts_with_line,
                    child.ends_with_line,
                )
            }
            Instruction::SoftLine
            | Instruction::TextIfBreak { .. }
            | Instruction::StartIndent
            | Instruction::StartAbsoluteIndent { .. }
            | Instruction::StartAbsoluteIndentPrefix(_)
            | Instruction::StartIndentPart(_)
            | Instruction::EndIndent
            | Instruction::StartSpaceIndent(_)
            | Instruction::EndRichIndent(RichIndentKind::SpaceIndent(_))
            | Instruction::StartAlign { .. }
            | Instruction::EndAlign { .. } => continue,
            _ => return None,
        };
        let separator = summary.ends_with_line || starts_with_line;
        total_width += width;
        if separator {
            total_width += u64::from(summary.has_text);
            summary.starts_with_line |= !summary.has_text;
        }
        summary.has_text = true;
        summary.ends_with_line = ends_with_line;
    }
    // The group length and every text length are bounded by u32. Narrow
    // the total only at the end, including at most one separator per item.
    summary.width = u16::try_from(total_width).ok()?;
    Some(summary)
}

impl<'a> Fragment<'a> {
    fn empty() -> Self {
        Self::new(&[], FragmentSummary::EMPTY)
    }

    fn new(elements: &'a [Instruction<'a>], summary: FragmentSummary) -> Self {
        Self {
            elements: ThinSlice::new(elements),
            summary,
        }
    }

    fn seal(
        allocator: &'a Allocator,
        instructions: &[Instruction<'a>],
        summary: FragmentSummary,
    ) -> Self {
        // Only the sealed instructions need to live in the formatting arena.
        let mut elements = ArenaVec::with_capacity_in(instructions.len(), allocator);
        elements.extend_from_slice_copy(instructions);
        Self::new(elements.into_bump_slice(), summary)
    }

    fn elements(self) -> &'a [Instruction<'a>] {
        self.elements.get()
    }

    fn rich_indent(self, style: crate::IndentStyle) -> bool {
        // Only mixed indentation needs to remember the order of spaces and tabs.
        self.summary.0 & FragmentSummary::RICH_INDENT != 0
            || (style == crate::IndentStyle::Tab
                && self.summary.0 & FragmentSummary::SPACE_INDENT != 0)
    }

    fn has_source_groups(self) -> bool {
        self.summary.has_source_groups()
    }

    fn requires_group_analysis(self) -> bool {
        self.summary.0 & FragmentSummary::NEEDS_GROUP_ANALYSIS != 0
    }

    fn extended_print(self) -> bool {
        self.summary.0 & FragmentSummary::EXTENDED_PRINT != 0
    }

    fn effect(self) -> BreakEffect {
        self.summary.effect()
    }

    fn capabilities(self) -> FragmentCapabilities {
        self.summary.capabilities()
    }

    fn conditional_lines(self) -> bool {
        self.summary.conditional_lines()
    }

    /// Whether the primary contents contain an explicit line instruction.
    /// Visits both conditional branches and line suffixes, respects flat views,
    /// and ignores newlines in Text and requests to expand a group.
    pub fn can_break(self) -> bool {
        query::can_break(self)
    }

    /// Whether the primary contents contain a line instruction or multiline Text.
    /// Uses the same traversal and flat-view rules as [`Self::can_break`].
    pub fn has_line_breaks(self) -> bool {
        query::has_line_breaks(self)
    }

    /// Whether primary group contents request a break or contain a hard line.
    /// This query is independent of print width and distinct from propagation
    /// through a conditional group's candidate layouts.
    pub fn will_break(self) -> bool {
        query::will_break(self)
    }

    /// Whether construction requests expansion of enclosing groups. Candidate
    /// layouts form propagation barriers; explicit hard lines without a parent
    /// break request do not contribute. This is not [`Self::will_break`].
    pub fn preferred_breaks(self) -> bool {
        self.effect().preferred_breaks()
    }

    /// Construction summary for language layout policy, independent of flat
    /// projection eligibility. Group decisions and breakParent have no intrinsic
    /// newline; literal lines, multiline text, and suffix scopes do.
    pub fn has_intrinsic_lines(self) -> bool {
        self.summary.intrinsic_lines()
    }

    /// Whether this scope contains replaceable labels, including in alternative layouts.
    pub fn has_labels(self) -> bool {
        self.summary.has_labels()
    }

    /// Return a flat view when the fragment's instructions allow forced flat layout.
    /// This check does not measure the space left on the line.
    pub fn try_flat(self) -> Option<FlatFragment<'a>> {
        self.capabilities()
            .permits_flat()
            .then_some(FlatFragment(self))
    }

    /// Check whether the text stays the same in both print modes. Named groups
    /// can still affect later decisions.
    pub fn try_neutral(self) -> Option<NeutralFragment<'a>> {
        self.capabilities()
            .is_neutral()
            .then_some(NeutralFragment(self))
    }
}

/// A fragment whose text is mode-independent and whose group effects are retained.
#[derive(Debug, Clone, Copy)]
pub struct NeutralFragment<'a>(Fragment<'a>);

#[derive(Debug, Clone, Copy)]
#[repr(u8)]
enum FragmentCapabilities {
    General,
    FlatEligible,
    Neutral,
    NeutralWithGroups,
}

impl FragmentCapabilities {
    fn from_flat(flat: bool) -> Self {
        if flat {
            Self::FlatEligible
        } else {
            Self::General
        }
    }

    fn permits_flat(self) -> bool {
        !matches!(self, Self::General)
    }

    fn is_neutral(self) -> bool {
        matches!(self, Self::Neutral | Self::NeutralWithGroups)
    }

    /// Fresh Writer records contain complete, balanced scopes. Once neutrality
    /// is ruled out, the same iterator resumes the existing flat-only scan.
    fn classify(elements: &[Instruction<'_>]) -> Self {
        let mut elements = elements.iter().copied();
        let mut groups = false;
        while let Some(element) = elements.next() {
            let flat = match element {
                Instruction::Text { source, width } => {
                    if !Text::from_parts(source, width).is_single_line() {
                        return Self::General;
                    }
                    continue;
                }
                Instruction::StartGroup {
                    effect: BreakEffect(0),
                    id: None,
                    ..
                }
                | Instruction::StartGroupWithFlatWidth { .. } => {
                    groups = true;
                    continue;
                }
                Instruction::EndGroup(_) => continue,
                Instruction::Fragment { summary, .. } => match summary.capabilities() {
                    Self::Neutral => continue,
                    Self::NeutralWithGroups => {
                        groups = true;
                        continue;
                    }
                    Self::General => return Self::General,
                    Self::FlatEligible => true,
                },
                Instruction::FlatFragment { summary, .. }
                    if summary.capabilities().is_neutral() =>
                {
                    continue;
                }
                Instruction::FlatFragment { .. } => true,
                element => element.permits_flat(),
            };
            return Self::from_flat(flat && elements.all(Instruction::permits_flat));
        }
        if groups {
            Self::NeutralWithGroups
        } else {
            Self::Neutral
        }
    }
}

/// A fragment viewed in flat mode. It retains the original instructions
/// and resolves line breaks and current-mode `ifBreak` conditions as flat.
/// Named conditions still consult their `groupId`.
#[derive(Debug, Clone, Copy)]
pub struct FlatFragment<'a>(Fragment<'a>);

/// A layout ready for [`printing`](Self::print) or [`encoding`](Self::encode).
/// It can borrow the original source or the buffer passed to [`Self::decode`].
pub struct Doc<'a> {
    /// Storage for retained fragments and any new scopes created by transformations.
    allocator: &'a Allocator,
    /// The complete layout. [`Writer::with_doc`] can borrow its instruction slice
    /// directly from the writer for the duration of the callback.
    root: Fragment<'a>,
    /// Slots reserved for named group decisions, including IDs in alternatives.
    group_count: u32,
    /// An intact, validated transport trailer borrowed from a decoded buffer.
    label_data: &'a [u8],
}

impl<'a> Doc<'a> {
    /// Whether the root has no layout instructions.
    pub fn is_empty(&self) -> bool {
        self.root.elements().is_empty()
    }

    /// Whether the primary layout contains an explicit line instruction.
    /// See [`Fragment::can_break`] for which branches contribute.
    pub fn can_break(&self) -> bool {
        self.root.can_break()
    }

    /// Whether primary contents contain a line instruction or multiline Text.
    /// See [`Fragment::has_line_breaks`] for traversal and projection rules.
    pub fn has_line_breaks(&self) -> bool {
        self.root.has_line_breaks()
    }

    /// Whether the Doc requests a break or contains a hard line in its primary
    /// group contents. This query is independent of the print width.
    pub fn will_break(&self) -> bool {
        self.root.will_break()
    }

    /// Whether any stored text or alignment prefix matches the predicate.
    /// Visits all layout alternatives, including inactive ones. Each string
    /// is checked separately, before layout, trimming or concatenation.
    pub fn any_text(&self, predicate: impl Fn(&str) -> bool) -> bool {
        query::any_text(self.root, predicate)
    }

    /// An upper bound on consecutive occurrences of a non-whitespace ASCII
    /// delimiter across text boundaries and all possible group layouts.
    pub fn max_text_run(&self, marker: u8) -> usize {
        assert!(marker.is_ascii_graphic());
        query::runs::maximum(self.root, marker)
    }

    /// Whether separate text fragments may form an ASCII pair in any
    /// layout. Use [`Self::any_text`] for pairs inside a single fragment.
    pub fn may_join_text(&self, left: u8, right: u8) -> bool {
        assert!(left.is_ascii_graphic() && right.is_ascii_graphic());
        query::runs::may_join(self.root, left, right)
    }

    /// Keeps the current indentation on hard lines, including blank ones.
    pub fn preserve_blank_indent(mut self) -> Self {
        self.root = transform::rewrite(
            self.allocator,
            self.root,
            transform::Operation::PreserveBlankIndent,
        );
        self
    }

    /// Whether required lines have the supplied blank/nonblank pattern.
    /// Returns false for alternatives or optional breaks that could create
    /// another blank line. Normalize physical line endings before calling.
    pub fn matches_blank_lines(&self, blanks: impl Iterator<Item = bool>) -> bool {
        query::matches_blank_lines(self.root, blanks)
    }

    /// Drop generated indentation between consecutive literal lines.
    /// Explicit whitespace in the guest text remains significant.
    pub fn trim_blank_indent(mut self) -> Self {
        self.root = transform::rewrite(
            self.allocator,
            self.root,
            transform::Operation::TrimBlankIndent,
        );
        self
    }

    /// Whether every layout contains exactly these interpolation slots in source order.
    pub fn has_interpolation_slots(&self, count: usize) -> bool {
        labels::in_order(self.root, count)
    }

    /// Keep explicit group breaks and suppress optional wrapping in their children.
    pub fn unwrapped(mut self) -> Self {
        let operation = transform::Operation::Unwrap {
            anonymous: self.group_count == 0,
        };
        self.root = transform::rewrite(self.allocator, self.root, operation);
        self
    }

    /// Replaces ordinary lines with spaces and removes soft lines.
    /// Selects the flat branch of `ifBreak` and retains hard lines and groups.
    /// Indentation conditions keep both branches until printing.
    pub fn remove_lines(mut self) -> Self {
        self.root = transform::remove_lines(self.allocator, self.root);
        self
    }

    /// Replaces LF within Text with a literal line and a parent break request.
    pub fn replace_end_of_line(self) -> Self {
        transform::replace_end_of_line(self, None)
    }

    /// Replaces LF within Text with a separate Doc. The replacement's named
    /// groups are scoped independently and its label IDs are preserved.
    /// A single labeled input or a shared transport table carries its records
    /// into the result. For conflicting label namespaces, supply a combined
    /// table when encoding the result.
    pub fn replace_end_of_line_with(self, replacement: Self) -> Self {
        transform::replace_end_of_line(self, Some(replacement))
    }

    /// Interpret CR, LF and CRLF in each text fragment as physical lines,
    /// as in [`Writer::literal_text`]. In particular a rendered guest's last
    /// CR must stay separate from a line break supplied by its parent.
    pub fn normalize_literal_lines(mut self) -> Self {
        if !self.root.summary.has_multiline_text() {
            return self;
        }
        let allocator = self.allocator;
        let replace = |source: &'a str| {
            memchr::memchr2(b'\r', b'\n', source.as_bytes())?;
            let mut writer = Writer::new(allocator);
            writer.literal_text(source);
            Some(writer.finish().root)
        };
        self.root = transform::rewrite(allocator, self.root, transform::Operation::Text(&replace));
        self
    }

    /// Maps string Docs in every layout, retaining group scopes and recomputing widths.
    pub fn map_text(mut self, map: impl Fn(&'a str) -> std::borrow::Cow<'a, str>) -> Self {
        let allocator = self.allocator;
        let replace = |source: &'a str| {
            let mapped = map(source);
            if mapped == source {
                return None;
            }
            let text = match mapped {
                std::borrow::Cow::Borrowed(text) => text,
                std::borrow::Cow::Owned(text) => allocator.alloc_str(&text),
            };
            Some(transform::summarize_array(
                allocator,
                [Instruction::text(Text::new(text))],
            ))
        };
        self.root = transform::rewrite(allocator, self.root, transform::Operation::Text(&replace));
        self
    }

    /// Replace markers inside text with interpolation slots before measuring
    /// the guest in its parent. The callback returns the first nonempty UTF-8
    /// byte range and its slot index in each remaining text slice.
    pub fn mark_interpolations(
        mut self,
        find: impl Fn(&str) -> Option<(std::range::Range<usize>, u32)>,
    ) -> Self {
        let allocator = self.allocator;
        let replace = |mut text: &'a str| {
            let mut marker = find(text)?;
            let mut writer = Writer::new(allocator);
            if !text.is_empty() && marker.0.start == 0 && marker.0.end == text.len() {
                return Some(writer.interpolation_slot(marker.1));
            }
            loop {
                let (range, index) = marker;
                assert!(range.start < range.end, "empty interpolation marker");
                writer.text(&text[..range.start]);
                writer.label(LabelId(index), |_| {});
                text = &text[range.end..];
                let Some(next) = find(text) else { break };
                marker = next;
            }
            writer.text(text);
            Some(writer.finish().root)
        };
        self.root = transform::rewrite(allocator, self.root, transform::Operation::Text(&replace));
        self
    }

    /// Coalesces adjacent Text and removes inert empty wrappers in logical sequences.
    /// Empty scopes with layout or metadata effects are retained.
    pub fn clean(self) -> Self {
        normalize::clean(self)
    }

    /// Cleans the Doc, then removes trailing hardline pairs and terminal
    /// newlines from the final logical part of each eligible branch.
    pub fn strip_trailing_hardline(self) -> Self {
        normalize::strip_trailing_hardline(self)
    }

    /// Decode an SWCD buffer from [`Self::encode`] or the JavaScript
    /// `encodeDoc` adapter for Prettier Docs. Text and any opaque label
    /// records in the buffer remain borrowed.
    ///
    /// Each fragment must have balanced scopes. A line suffix cannot depend
    /// on a fill outside the suffix. If present, the label table must cover
    /// every encoded label ID.
    ///
    /// # Errors
    ///
    /// Rejects malformed or incompatible buffers. To bound decoding work,
    /// the decoder also limits the total length of distinct text ranges
    /// relative to the size of the input through the string pool.
    pub fn decode(allocator: &'a Allocator, buffer: &'a [u8]) -> Result<Self, DocumentBufferError> {
        decode::decode(allocator, buffer)
    }

    /// Encode an owned SWCD buffer using [`crate::DOCUMENT_FORMAT_VERSION`].
    ///
    /// Text keeps its original newlines. A Prettier group's `contents` and
    /// `expandedStates` remain distinct. Label records from a decoded
    /// document survive re-encoding. The native printer supports some
    /// layouts that the transport cannot represent.
    pub fn encode(self) -> Vec<u8> {
        encode::encode(self)
    }

    /// Encodes the same layout as [`Self::encode`] with replacement label records.
    ///
    /// A nonempty table must cover every retained [`LabelId`], including those in
    /// inactive group states. Several scopes can use the same ID, and records may
    /// be empty or unused. An empty slice omits the table.
    ///
    /// Returns an error for out-of-range IDs and tables beyond the transport limits.
    pub fn encode_with_label_data(
        self,
        records: &[impl AsRef<[u8]>],
    ) -> Result<Vec<u8>, DocumentBufferError> {
        encode::encode_with_label_data(self, records, &[])
    }

    /// Encodes the ordinary document and its opaque labels, exporting additional
    /// fragments from the same writer at wire indices `1..=exports.len()`.
    /// They share the document's string pool, child fragments and group IDs.
    pub fn encode_with_label_fragments(
        self,
        records: &[impl AsRef<[u8]>],
        exports: &[Fragment<'a>],
    ) -> Result<Vec<u8>, DocumentBufferError> {
        encode::encode_with_label_data(self, records, exports)
    }

    /// Render text only. Use [`Self::print_with_cursor`] to collect cursor positions.
    pub fn print(self, options: PrintOptions) -> String {
        self.print_with_capacity(options, 0)
    }

    /// Prints with a best-effort initial capacity for the output string.
    pub fn print_with_capacity(self, options: PrintOptions, capacity: usize) -> String {
        self.print_text(options, 0, capacity)
    }

    fn print_text(self, options: PrintOptions, column: usize, capacity: usize) -> String {
        printer::print(
            self,
            options,
            usize::from(options.line_width),
            printer::Target {
                column,
                ..printer::Target::TEXT
            },
            capacity,
        )
        .expect("cursor collection is disabled")
        .text
    }

    /// Print a replacement at its original column, aligning continuation lines to
    /// `indent`. Returns only the replacement, including deferred line comments.
    /// Only tabs in the leading `indent` advance to tab stops. Subsequent tabs
    /// count as one column. Cursor markers are ignored.
    pub fn print_with_line_prefix(
        self,
        line_prefix: &'a str,
        indent: &'a str,
        options: PrintOptions,
    ) -> String {
        let print = |doc: Doc<'_>, column| doc.print_text(options, column, 0);
        if indent.is_empty() {
            return print(self, crate::measure_text_width(line_prefix));
        }

        let mut writer = Writer::new(self.allocator);
        let write = |writer: &mut Writer<'a>| writer.write_doc(&self);
        let width = if indent.bytes().all(|byte| byte == b' ') {
            writer.align_spaces(indent.len(), write);
            indent.len()
        } else if let Some(width) = indent::tabbed_width(indent, options) {
            writer.absolute_indent(width, write);
            width
        } else {
            // Preserve language-specific whitespace such as JS nonbreaking spaces.
            writer.align_text(indent, write);
            return writer.with_doc(|doc| print(doc, crate::measure_text_width(line_prefix)));
        };
        // Producers exclude a leading BOM from the source indentation.
        let line = line_prefix.trim_start_matches('\u{feff}');
        let column = match line.strip_prefix(indent) {
            Some(text) => width + crate::measure_text_width(text),
            None => crate::measure_text_width(line_prefix),
        };
        writer.with_doc(|doc| print(doc, column))
    }

    /// Prints the Doc and returns the UTF-8 byte range between two emitted cursors.
    /// Zero or one cursor produces no range. More than two produces an error.
    pub fn print_with_cursor(self, options: PrintOptions) -> Result<PrintResult, CursorError> {
        printer::print(
            self,
            options,
            usize::from(options.line_width),
            printer::Target {
                column: 0,
                cursors: printer::CursorMode::Collect,
            },
            0,
        )
    }
}
