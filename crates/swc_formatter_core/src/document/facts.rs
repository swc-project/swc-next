//! Construction facts shared by writers, decoding, and rewritten fragments.
//!
//! Inline groups retain the same flags that sealed fragments publish. Layout
//! capabilities are classified only when a scope becomes a fragment.

use super::{
    BreakEffect, Condition, ConditionTarget, Conditional, Fragment, FragmentCapabilities,
    FragmentSummary, Group, GroupId, GroupRequest, Instruction, Text,
};

pub(super) enum GroupBoundary {
    None,
    Start,
    End,
}

/// Layout facts of a complete scope, independent of where it was observed.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ScopeFacts(u16);

#[derive(Clone, Copy, Default)]
pub(super) struct Facts {
    pub(super) scope: ScopeFacts,
    // An observation can start or end inside an already open group.
    pub(super) observed_line: bool,
}

impl Facts {
    const LAYOUT: u16 = FragmentSummary::SOURCE_GROUPS
        | FragmentSummary::NEEDS_GROUP_ANALYSIS
        | FragmentSummary::RICH_INDENT
        | FragmentSummary::SPACE_INDENT
        | FragmentSummary::EXTENDED_PRINT
        | FragmentSummary::HAS_SUFFIX_BOUNDARY
        | FragmentSummary::MEASURED_BREAKS
        | FragmentSummary::STRUCTURAL;
    const STATE: u16 = Self::LAYOUT | FragmentSummary::CONDITIONAL_LINES;
    const FRAGMENT: u16 =
        Self::STATE | FragmentSummary::REQUIRED | FragmentSummary::INTRINSIC_LINES;

    /// Native text constructors omit empty strings before recording them.
    #[inline]
    pub(super) fn nonempty_text(&mut self, text: Text<'_>) {
        debug_assert!(!text.source().is_empty());
        if !text.is_single_line() {
            self.scope.0 |= FragmentSummary::MULTILINE_TEXT;
            self.include_intrinsic_lines(true);
        }
    }

    #[inline]
    fn text(&mut self, text: Text<'_>) {
        if text.source().is_empty() {
            // Retained empty instructions must not commit deferred line spaces.
            self.require_extended_print();
        } else {
            self.nonempty_text(text);
        }
    }

    #[inline]
    pub(super) fn require_break(&mut self) {
        self.scope.0 |= FragmentSummary::REQUIRED;
    }

    #[inline]
    pub(super) fn hard_line(&mut self, expand: bool) {
        self.include_intrinsic_lines(true);
        if expand {
            self.require_break();
        }
    }

    #[inline]
    pub(super) fn conditional_line(&mut self) {
        self.scope.0 |= FragmentSummary::CONDITIONAL_LINES | FragmentSummary::HAS_GROUP_IDS;
    }

    #[inline]
    pub(super) fn line_suffix(&mut self) {
        self.include_intrinsic_lines(true);
    }

    #[inline]
    pub(super) fn line_suffix_boundary(&mut self) {
        self.scope.0 |= FragmentSummary::HAS_SUFFIX_BOUNDARY;
    }

    #[inline]
    pub(super) fn space_indent(&mut self) {
        self.scope.0 |= FragmentSummary::SPACE_INDENT;
    }

    #[inline]
    pub(super) fn require_rich_indent(&mut self) {
        self.scope.0 |= FragmentSummary::RICH_INDENT;
    }

    #[inline]
    pub(super) fn require_extended_print(&mut self) {
        self.scope.0 |= FragmentSummary::EXTENDED_PRINT;
    }

    #[inline]
    pub(super) fn label(&mut self) {
        self.scope.0 |= FragmentSummary::HAS_LABELS;
    }

    /// Requirements retained even in a flat view or a non-primary state.
    #[inline(always)]
    pub(super) fn flat_fragment(&mut self, fragment: Fragment<'_>) {
        self.scope.0 |= fragment.summary.0 & Self::LAYOUT;
    }

    #[inline(always)]
    pub(super) fn fragment(&mut self, fragment: Fragment<'_>) {
        self.include_fragment(fragment.summary.0);
    }

    #[inline(always)]
    fn include_fragment(&mut self, flags: u16) {
        self.scope.0 |= flags & Self::FRAGMENT;
        self.observed_line |= flags & FragmentSummary::INTRINSIC_LINES != 0;
    }

    #[inline(always)]
    pub(super) fn conditional(&mut self, conditional: &Conditional<'_>, flat: bool) {
        self.group_id(conditional.test.is_named());
        let mut flags = conditional.yes.summary.0 | conditional.no.summary.0;
        if matches!(conditional.test, Condition::MeasuredBreak(_)) {
            // Syntax decisions see the original layout. The other branch can
            // request parent expansion only after measurement.
            flags = (flags & !FragmentSummary::REQUIRED)
                | (conditional.no.summary.0 & FragmentSummary::REQUIRED)
                | FragmentSummary::MEASURED_BREAKS;
        }
        if flat {
            self.scope.0 |= flags & Self::LAYOUT;
        } else {
            self.include_fragment(flags);
            // A print-time choice propagates breaks from the selected branch only.
            // If the effects agree, the cached group decisions remain exact.
            if matches!(conditional.test, Condition::IndentWidth(_))
                && conditional.yes.preferred_breaks() != conditional.no.preferred_breaks()
            {
                self.scope.0 |= FragmentSummary::NEEDS_GROUP_ANALYSIS;
            }
        }
    }

    /// Candidate layouts share facts but stop outward break propagation.
    #[inline(always)]
    pub(super) fn group<'a>(&mut self, group: impl Group<'a>) {
        // Capabilities are classified separately when sealing the scope.
        // A candidate can hide required breaks behind a propagation barrier.
        self.scope.0 |= (group.layout_flags() & Self::STATE) | FragmentSummary::HAS_ALTERNATIVES;
        if group.has_source_fields() {
            self.scope.0 |= FragmentSummary::SOURCE_GROUPS;
            if group.has_independent_contents() {
                self.scope.0 |= FragmentSummary::NEEDS_GROUP_ANALYSIS;
            }
            self.include_group(group.request(), group.id());
        }
        self.include_intrinsic_lines(group.primary_ref().summary.intrinsic_lines());
    }

    /// Dynamic instructions use the same semantic operations as typed writers.
    /// Return inline group boundaries so a rewriting caller can update cached
    /// group measurements without classifying each instruction a second time.
    #[inline(always)]
    pub(super) fn observe(&mut self, element: Instruction<'_>) -> GroupBoundary {
        use Instruction as I;
        match element {
            I::StartGroup { .. } | I::StartGroupWithFlatWidth { .. } => {
                return GroupBoundary::Start;
            }
            I::EndGroup(_) => return GroupBoundary::End,
            I::StartLabel(_) => self.label(),
            I::BreakParent => self.require_break(),
            I::HardLine | I::LiteralLine | I::LiteralLineAtCurrentIndent => self.hard_line(true),
            I::HardLineOnly | I::LiteralLineOnly => self.hard_line(false),
            I::StartLineSuffix { .. } => self.line_suffix(),
            I::LineSuffixBoundary => self.line_suffix_boundary(),
            I::Text { source, width }
            | I::TextIfBreak { source, width }
            | I::TextIfFlat { source, width } => {
                self.text(Text::from_parts(source, width));
            }
            I::Trim => self.require_extended_print(),
            I::SoftLineIfGroupBreaks(_) => self.conditional_line(),
            I::IndentedLineGroup(_) => self.group_id(true),
            I::StartIndentIfBreak { target, .. } => self.indent_if_break(target),
            I::StartSpaceIndent(_) => self.space_indent(),
            I::StartAlignText(_) | I::StartDedent => {
                self.require_rich_indent();
            }
            I::Fragment { elements, summary } => self.fragment(Fragment { elements, summary }),
            I::FlatFragment { elements, summary } => {
                self.flat_fragment(Fragment { elements, summary })
            }
            I::Conditional(c) => self.conditional(c, false),
            I::FlatConditional(c) => self.conditional(c, true),
            I::CompactGroup(group) => self.group(group),
            I::SourceGroup(group) => self.group(group),
            _ => {}
        }
        GroupBoundary::None
    }

    #[inline]
    fn group_id(&mut self, named: bool) {
        if named {
            self.scope.0 |= FragmentSummary::HAS_GROUP_IDS;
        }
    }

    #[inline]
    pub(super) fn indent_if_break(&mut self, target: ConditionTarget) {
        self.group_id(matches!(target, ConditionTarget::Group(_)));
    }

    #[inline]
    pub(super) fn include_group(&mut self, request: GroupRequest, id: Option<GroupId>) {
        self.group_id(id.is_some());
        self.scope.0 |= u16::from(BreakEffect::from_request(request).0);
    }

    #[inline]
    fn include_intrinsic_lines(&mut self, intrinsic: bool) {
        if intrinsic {
            self.scope.0 |= FragmentSummary::INTRINSIC_LINES;
            self.observed_line = true;
        }
    }

    #[inline]
    pub(super) fn begin_group(&mut self) -> ScopeFacts {
        std::mem::take(&mut self.scope)
    }

    #[inline]
    pub(super) fn end_group(
        &mut self,
        request: GroupRequest,
        id: Option<GroupId>,
        outer: ScopeFacts,
    ) -> ScopeFacts {
        self.include_group(request, id);
        let inner = self.scope;
        self.scope.0 |= outer.0;
        inner
    }
}

impl ScopeFacts {
    pub(super) fn flags(self) -> u16 {
        self.0
    }

    #[inline]
    pub(super) fn effect(self) -> BreakEffect {
        FragmentSummary(self.0).effect()
    }

    #[inline(always)]
    pub(super) fn finish(self, elements: &[Instruction<'_>]) -> FragmentSummary {
        let capabilities = if self.0
            & (FragmentSummary::REQUIRED | FragmentSummary::CONDITIONAL_LINES)
            != 0
        {
            FragmentCapabilities::from_flat(elements.iter().all(|element| element.permits_flat()))
        } else {
            FragmentCapabilities::classify(elements)
        };
        self.finish_with_capabilities(capabilities)
    }

    #[inline(always)]
    pub(super) fn finish_with_capabilities(
        self,
        capabilities: FragmentCapabilities,
    ) -> FragmentSummary {
        FragmentSummary(self.0 | ((capabilities as u16) << 1))
    }
}
