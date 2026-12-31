//! How Prettier Docs map to native instructions.
//!
//! A Prettier Doc is a string, an array of Docs or a command object.
//! JavaScript's `encodeDoc` writes these to an SWCD buffer.
//! [`Doc::decode`](super::Doc::decode) reads the buffer into the same instruction
//! format that [`Writer`](super::Writer) builds directly. The writer can fuse
//! a composition into one instruction.
//!
//! | Prettier expression | Imported from JavaScript | Built directly by `Writer` |
//! | --- | --- | --- |
//! | `hardline` | Fragments for `HardLineOnly` and `BreakParent` | [`hard_line`](super::Writer::hard_line) emits `HardLine` |
//! | `group("a")` | `StartGroup` around a fragment | [`group`](super::Writer::group) can cache the width in `StartGroupWithFlatWidth` |
//! | `group(indent(line), { id })` | Nested group and indent scopes | [`named_group`](super::Writer::named_group) can emit `IndentedLineGroup` |
//! | `conditionalGroup(["a", "b"])` | [`SourceGroup`] retains `contents` and `expandedStates` | [`write_alternatives`](super::Writer::write_alternatives) emits [`CompactGroup`] |
//! | `ifBreak("x", "")` | `TextIfBreak` | [`if_break`](super::Writer::if_break) emits `TextIfBreak` |
//! | `ifBreak("x", "", { groupId })` | `Conditional` | [`if_break_for`](super::Writer::if_break_for) with a named group emits `Conditional` |
//! | `ifBreak(softline, "", { groupId })` | `Conditional` | [`soft_line_if_break`](super::Writer::soft_line_if_break) emits `SoftLineIfGroupBreaks` |
//!
//! On export, [`Doc::encode`](super::Doc::encode) writes SWCD and the plugin's
//! `decodeDoc` rebuilds Prettier Docs. The examples above describe equivalent
//! layouts. An empty branch, for instance, can return as `""` or `[]`.

use std::num::NonZeroU32;

use super::{
    BreakEffect, ConditionTarget, FlatFragment, FlatSummary, Fragment, FragmentSummary, GroupId,
    GroupRequest, LabelId, LineMode, LineOptions,
    group::{CompactGroup, Group, SourceGroup},
    text::{Text, Width},
    thin::{ThinSlice, ThinStr},
};
use crate::IndentWidth;

#[derive(Debug, Clone, Copy)]
pub(super) enum RichIndentKind {
    SpaceIndent(Option<NonZeroU32>),
    AlignText,
    Dedent,
    MarkRoot,
    DedentToRoot,
}

/// Split a printed indentation level at the columns occupied by a prefix.
/// In tab mode the prefix gets the entire level.
#[derive(Debug, Clone, Copy)]
pub(super) enum IndentPart {
    Prefix(u32),
    Remainder(u32),
}

/// A Doc command, a composition of commands or one boundary of a scope.
///
/// Paired instructions enclose a wrapper's `contents` or a fill's `parts`.
/// Each `end_offset` counts instructions from the opener to its matching
/// end. Skip offsets, cached text widths and construction summaries are
/// native metadata. The encoder omits them from SWCD.
///
/// `HardLine` and `LiteralLine` also request expansion of their parents.
/// The `Only` variants leave that decision to the surrounding layout.
/// Literal lines preserve trailing whitespace and return to the marked root.
#[derive(Debug, Clone, Copy)]
pub(super) enum Instruction<'a> {
    /// A string Doc. An empty string can also be an empty fragment.
    Text {
        /// The complete borrowed string, including any literal newlines.
        source: ThinStr<'a>,
        /// Cached classification and column count. Single-width ASCII
        /// takes its width directly from the string length.
        width: Width,
    },
    /// `softline` (`{ type: "line", soft: true }`) disappears in flat mode.
    SoftLine,
    /// Fused `ifBreak(softline, "", { groupId })`. Once the named group breaks,
    /// the current layout still determines whether the soft line breaks.
    SoftLineIfGroupBreaks(GroupId),
    /// Fused `group(indent(line), { id })`. The group still records its decision.
    IndentedLineGroup(GroupId),
    /// `line` (`{ type: "line" }`) contributes a space in flat mode.
    NormalLine,
    /// Fused `hardline` (`[hardlineWithoutBreakParent, breakParent]`).
    HardLine,
    /// `hardlineWithoutBreakParent` (`{ type: "line", hard: true }`).
    HardLineOnly,
    /// `breakParent` (`type: "break-parent"`) requests expansion without a newline.
    BreakParent,
    /// Fused `literalline` (`[literallineWithoutBreakParent, breakParent]`).
    LiteralLine,
    /// `literallineWithoutBreakParent` (`{ type: "line", hard: true, literal: true }`).
    LiteralLineOnly,
    /// Fused `markAsRoot(literalline)`. Use the current indentation for this line only.
    LiteralLineAtCurrentIndent,
    /// `ifBreak(text, "")` with no `groupId`.
    TextIfBreak {
        /// The string in Prettier's `breakContents`.
        source: ThinStr<'a>,
        /// Cached text width, used only in broken mode.
        width: Width,
    },
    /// `ifBreak("", text)` with no `groupId`.
    TextIfFlat {
        /// The string in Prettier's `flatContents`.
        source: ThinStr<'a>,
        /// Cached text width that can contribute to a group's flat measurement.
        width: Width,
    },
    /// `ifBreak` (`type: "if-break"`) or a choice resolved by the plugin
    /// from `tabWidth`. [`Condition`] determines which branches propagate breaks.
    Conditional(&'a Conditional<'a>),
    /// A flat view of a named `ifBreak` or an indentation width choice.
    /// Export projects both branches while retaining the condition.
    FlatConditional(&'a Conditional<'a>),
    /// `lineSuffix(contents)` (`type: "line-suffix"`). Even an empty suffix
    /// establishes a pending line boundary.
    StartLineSuffix {
        /// Skip to `EndLineSuffix` now and print the body at the next line boundary.
        end_offset: u32,
    },
    EndLineSuffix,
    /// `lineSuffixBoundary` (`type: "line-suffix-boundary"`) inserts a newline
    /// only when a suffix is pending.
    LineSuffixBoundary,
    /// `group(contents, { shouldBreak, id })` without `expandedStates`.
    StartGroup {
        /// Prettier's `group.break`. Export passes this request as `shouldBreak`.
        request: GroupRequest,
        /// Cached request combined with break effects from `contents`.
        effect: BreakEffect,
        /// Local identity for `group.id`, or `None` for an anonymous group.
        id: Option<GroupId>,
        /// Zero while the group is open. Closing it records the distance to `EndGroup`.
        end_offset: u32,
    },
    /// `group(contents)` with an implicit automatic request and no `id`.
    StartGroupWithFlatWidth {
        /// Context-independent measurement of the flat contents.
        summary: FlatSummary,
        /// A fit probe can skip to `EndGroup` after applying `summary`.
        end_offset: u32,
    },
    /// Facts for this scope before merging them into its parent.
    EndGroup(super::facts::ScopeFacts),
    /// `indent(contents)` adds one configured indentation level.
    StartIndent,
    /// Export as `addAlignmentToDoc(contents, width, tabWidth)` when both
    /// widths are positive, otherwise `dedentToRoot(align(width, contents))`.
    StartAbsoluteIndent {
        /// Columns from the marked root. Zero restores that root.
        width: u32,
    },
    /// The plugin measures the prefix at the host's tab stops, then uses
    /// the same Prettier builders as [`Self::StartAbsoluteIndent`].
    StartAbsoluteIndentPrefix(ThinStr<'a>),
    /// Export the prefix or remainder of one level. In space mode use
    /// `align` for partial levels and `indent` for a full prefix. In tab
    /// mode only the prefix contributes an `indent`.
    StartIndentPart(IndentPart),
    /// Export a string Doc containing one tab or `max(1, tabWidth - used)` spaces.
    IndentPadding(u32),
    /// `indentIfBreak(contents, { groupId, negate })` (`type: "indent-if-break"`).
    StartIndentIfBreak {
        /// Prettier's `groupId`. An omitted ID selects the current mode.
        target: ConditionTarget,
        /// Prettier's `negate` selects indentation in flat mode when true.
        negate: bool,
        /// Delimits the body exported as an independent fragment.
        end_offset: u32,
    },
    /// Close `indent`, `indentIfBreak`, absolute indentation or part of a level.
    EndIndent,
    /// Numeric `align(n, contents)`. Zero adds no scope.
    StartAlign {
        /// Positive `align.n` in columns relative to the current indentation.
        /// A later indent can turn this alignment into a tab.
        width: u32,
    },
    /// Export as `align(" ".repeat(n), contents)`, even in tab mode. A fixed
    /// count ignores `tabWidth`. `None` uses `max(1, tabWidth)` spaces.
    StartSpaceIndent(Option<NonZeroU32>),
    /// String `align(prefix, contents)`. Imported space-only strings also
    /// keep their exact prefix here.
    StartAlignText(&'a AlignText<'a>),
    /// `dedent(contents)` uses `align(-1, contents)`. Any finite negative
    /// `align.n` imports as one dedent.
    StartDedent,
    /// `markAsRoot(contents)` uses `align({ type: "root" }, contents)`.
    StartMarkRoot,
    /// `dedentToRoot(contents)` uses `align(-Infinity, contents)`.
    StartDedentToRoot,
    /// Close a string `align`, `dedent`, `markAsRoot` or `dedentToRoot` scope.
    EndRichIndent(RichIndentKind),
    EndAlign {
        /// The opening `align.n` to undo when leaving the scope.
        width: u32,
    },
    /// `fill(parts)` encloses the alternating content and separator Docs.
    StartFill,
    EndFill,
    /// One entry in `fill.parts`. Even an empty Doc occupies a position.
    StartFillPart {
        /// Jump to `EndFillPart` without inspecting nested fills.
        end_offset: u32,
    },
    EndFillPart,
    /// A shared Doc or Doc array. The plugin inserts the referenced
    /// contents directly into the enclosing Doc.
    Fragment {
        /// A complete scope shared by references to the same Doc.
        elements: ThinSlice<'a, Instruction<'a>>,
        /// Construction facts used when composing this scope with its parent.
        summary: FragmentSummary,
    },
    /// Export a flat view as ordinary Docs. Resolve lines and current-mode
    /// `ifBreak` branches as flat and use each group's primary `contents`.
    FlatFragment {
        /// Original instructions shared with the unprojected view.
        elements: ThinSlice<'a, Instruction<'a>>,
        /// Describes the original scope, even if projection removes a break.
        summary: FragmentSummary,
    },
    /// `conditionalGroup([...preferred, fallback])` with `contents = preferred[0]`.
    CompactGroup(&'a CompactGroup<'a>),
    /// `group(contents, { expandedStates, shouldBreak, id })`. SWCD retains
    /// `contents` independently of `expandedStates[0]`.
    SourceGroup(&'a SourceGroup<'a>),
    /// `{ type: "line", literal: true, soft: true }` disappears when flat.
    SoftLiteralLine,
    /// `{ type: "line", literal: true }` contributes a space when flat.
    NormalLiteralLine,
    /// `trim` removes trailing spaces and tabs already written on the current line.
    Trim,
    /// `cursor` records an output position without emitting text.
    Cursor,
    /// `label(value, contents)`. The ID identifies the opaque `label.label` value.
    StartLabel(LabelId),
    EndLabel,
}

const _: () = assert!(std::mem::size_of::<Instruction<'_>>() <= 16);

#[derive(Debug)]
pub(super) struct AlignText<'a> {
    /// The string in `align.n`, including any literal tabs.
    pub(super) source: &'a str,
    /// Display columns measured once under [`crate::measure_text_width`].
    pub(super) width: usize,
}

/// Inclusive bounds in columns per indentation level.
#[derive(Debug, Clone, Copy)]
pub(super) struct IndentRange {
    pub(super) min: u8,
    pub(super) max: u8,
}

impl IndentRange {
    pub(super) fn contains(self, width: IndentWidth) -> bool {
        (self.min..=self.max).contains(&width.value())
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Condition<'a> {
    /// Both branches of `ifBreak` participate in `breakParent` propagation.
    Break(ConditionTarget),
    /// The plugin selects one branch using `tabWidth` before Prettier
    /// propagates `breakParent`.
    IndentWidth(IndentRange),
    /// Consult the named groups' modes in the original layout, before any
    /// measured choices are applied. Only the selected branch propagates.
    MeasuredBreak(ThinSlice<'a, GroupId>),
}

impl Condition<'_> {
    pub(super) fn is_named(self) -> bool {
        matches!(
            self,
            Self::Break(ConditionTarget::Group(_)) | Self::MeasuredBreak(_)
        )
    }
}

#[derive(Debug)]
pub(super) struct Conditional<'a> {
    /// Prettier's optional `groupId` for `ifBreak`, or a native width range.
    pub(super) test: Condition<'a>,
    /// Prettier's `breakContents` or the layout inside the indent width range.
    pub(super) yes: Fragment<'a>,
    /// Prettier's `flatContents` or the layout outside the indent width range.
    pub(super) no: Fragment<'a>,
}

impl<'a> Conditional<'a> {
    pub(super) fn branch(&self, matches: bool) -> Fragment<'a> {
        if matches { self.yes } else { self.no }
    }
}

impl<'a> Instruction<'a> {
    /// Raw lines leave parent expansion to a separate instruction.
    #[inline]
    pub(super) fn raw_line(options: LineOptions) -> Self {
        match (options.mode, options.literal) {
            (LineMode::Hard, true) => Self::LiteralLineOnly,
            (LineMode::Hard, false) => Self::HardLineOnly,
            (LineMode::Soft, true) => Self::SoftLiteralLine,
            (LineMode::Normal, true) => Self::NormalLiteralLine,
            (LineMode::Soft, false) => Self::SoftLine,
            (LineMode::Normal, false) => Self::NormalLine,
        }
    }

    #[inline]
    pub(super) fn inline_group_end(self) -> Option<u32> {
        match self {
            Self::StartGroup { end_offset, .. }
            | Self::StartGroupWithFlatWidth { end_offset, .. } => Some(end_offset),
            Self::IndentedLineGroup(_) => Some(0),
            _ => None,
        }
    }

    #[inline]
    pub(super) fn group_key(&self) -> Option<usize> {
        match self {
            Self::CompactGroup(group) => Some(group.key()),
            Self::SourceGroup(group) => Some(group.key()),
            _ => None,
        }
    }

    #[inline]
    pub(super) fn text(text: Text<'a>) -> Self {
        let (source, width) = text.into_parts();
        Self::Text { source, width }
    }

    pub(super) fn text_if_break(text: Text<'a>) -> Self {
        let (source, width) = text.into_parts();
        Self::TextIfBreak { source, width }
    }

    pub(super) fn text_if_flat(text: Text<'a>) -> Self {
        let (source, width) = text.into_parts();
        Self::TextIfFlat { source, width }
    }

    pub(super) fn fragment(fragment: Fragment<'a>) -> Self {
        Self::Fragment {
            elements: fragment.elements,
            summary: fragment.summary,
        }
    }

    pub(super) fn flat_fragment(FlatFragment(fragment): FlatFragment<'a>) -> Self {
        Self::FlatFragment {
            elements: fragment.elements,
            summary: fragment.summary,
        }
    }

    pub(super) fn permits_flat(self) -> bool {
        match self {
            Self::HardLine
            | Self::HardLineOnly
            | Self::LiteralLine
            | Self::LiteralLineOnly
            | Self::LiteralLineAtCurrentIndent
            | Self::StartLineSuffix { .. }
            | Self::EndLineSuffix
            | Self::BreakParent
            // Named groups commit an observable layout decision. Removing that
            // decision cannot be expressed by a flat view of standard Doc.
            | Self::StartGroup { id: Some(_), .. }
            | Self::IndentedLineGroup(_) => false,
            Self::Conditional(conditional) | Self::FlatConditional(conditional) => {
                conditional.yes.capabilities().permits_flat()
                    && conditional.no.capabilities().permits_flat()
            }
            Self::Text { source, width } | Self::TextIfFlat { source, width } => Text::from_parts(source, width).is_single_line(),
            Self::Fragment { summary, .. } => summary.capabilities().permits_flat(),
            Self::CompactGroup(group) => group.primary().capabilities().permits_flat(),
            Self::SourceGroup(group) => {
                group.id().is_none() && group.primary().capabilities().permits_flat()
            }
            _ => true,
        }
    }

    /// Applies a flat view without changing any retained instructions.
    // Keep projection state out of the ordinary printer and fit dispatch loops.
    #[inline(never)]
    pub(super) fn flattened(self) -> Option<Self> {
        match self {
            Self::NormalLine | Self::NormalLiteralLine | Self::IndentedLineGroup(_) => {
                Some(Self::text(Text::new(" ")))
            }
            Self::TextIfFlat { source, width } => Some(Self::Text { source, width }),
            Self::Conditional(conditional) | Self::FlatConditional(conditional) => {
                Some(match conditional.test {
                    Condition::Break(ConditionTarget::Current) => {
                        Self::flat_fragment(FlatFragment(conditional.no))
                    }
                    _ => Self::FlatConditional(conditional),
                })
            }
            Self::Fragment { elements, summary } => Some(Self::FlatFragment { elements, summary }),
            Self::CompactGroup(group) => Some(Self::flat_fragment(FlatFragment(group.primary()))),
            Self::SourceGroup(group) => Some(Self::flat_fragment(FlatFragment(group.primary()))),
            Self::StartIndentIfBreak {
                target: ConditionTarget::Current,
                ..
            } => None,
            element @ (Self::Text { .. }
            | Self::IndentPadding(_)
            | Self::Trim
            | Self::Cursor
            | Self::StartLabel(_)
            | Self::EndLabel
            | Self::LineSuffixBoundary
            | Self::StartIndentIfBreak { .. }
            | Self::FlatFragment { .. }) => Some(element),
            _ => None,
        }
    }
}
