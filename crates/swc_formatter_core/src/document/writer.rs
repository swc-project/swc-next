//! Direct instruction construction with stable borrowed and generated text.

use std::{borrow::Cow, mem, num::NonZeroU32};

use swc_next_allocator::{Allocator, vec::ArenaVec};

use super::{
    AlignText, BreakEffect, Condition, ConditionTarget, Conditional, Doc, FlatFragment, Fragment,
    FragmentCapabilities, Group, GroupId, GroupRequest, IndentIfBreakOptions, IndentRange,
    Instruction, LabelId, LineOptions, NeutralFragment, RecordedGroup, RichIndentKind,
    facts::{Facts, ScopeFacts},
    instruction::IndentPart,
    query,
    text::Text,
    thin::{ThinSlice, ThinStr},
    transform,
};
use crate::{IndentWidth, LineEnding, PrintOptions};

/// Builds a document in source order. Use the scoped methods to keep
/// groups and indentation balanced. Iterative callers must close manual
/// scopes in reverse order, on the writer that opened them.
pub struct Writer<'a> {
    allocator: &'a Allocator,
    elements: Vec<Instruction<'a>>,
    recording: Option<Box<Self>>,
    facts: Facts,
    group_count: u32,
    tracked: Option<&'a TrackedGroup<'a>>,
    last_unmeasured_group_end: usize,
}

enum TrackedGroup<'a> {
    Empty,
    Group(GroupId, &'a Self),
}

/// An open group belonging to the writer that created it.
///
/// Close scopes in reverse opening order with [`Writer::end_group`].
#[must_use]
pub struct GroupScope {
    start: usize,
    outer: ScopeFacts,
}

/// An open indentation scope belonging to the writer that created it.
///
/// Close scopes in reverse opening order with [`Writer::end_indent`].
#[must_use]
pub struct IndentScope(());

/// A completed entry can retain a suffix while it is still the final scope.
pub struct FillEntry {
    start: usize,
    end: usize,
}

/// Treatment of empty separator lines after a complete Fill has been built.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FillSeparatorPolicy {
    Preserve,
    CollapseEmptyLines,
}

fn instruction_offset(value: usize) -> u32 {
    u32::try_from(value).expect("document instruction distance exceeds u32::MAX")
}

fn indentation_width(value: usize) -> u32 {
    u32::try_from(value).expect("document indentation exceeds u32::MAX")
}

impl<'a> Writer<'a> {
    pub fn new(allocator: &'a Allocator) -> Self {
        Self {
            allocator,
            elements: Vec::new(),
            recording: None,
            facts: Facts::default(),
            group_count: 0,
            tracked: None,
            last_unmeasured_group_end: 0,
        }
    }

    /// Makes a best-effort reservation for upcoming instructions.
    pub fn reserve_instructions(&mut self, additional: usize) {
        let _ = self.elements.try_reserve(additional);
    }

    /// Append a candidate directly to this writer. An error discards its
    /// instructions and restores the enclosing layout and group numbering.
    ///
    /// The callback may append new scopes, but must not change earlier ones.
    /// Close new scopes on success. Discard handles and group IDs created by
    /// a failed attempt. Capacity, arena allocations and external side effects
    /// are retained.
    #[inline]
    pub fn try_write<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let start = self.elements.len();
        let facts = self.facts;
        let group_count = self.group_count;
        let tracked = self.tracked;
        let last_unmeasured_group_end = self.last_unmeasured_group_end;
        let result = write(self);
        if result.is_err() {
            self.elements.truncate(start);
            self.facts = facts;
            self.group_count = group_count;
            self.tracked = tracked;
            self.last_unmeasured_group_end = last_unmeasured_group_end;
        }
        result
    }

    /// Call `start` once, then `write` for each item. Reject an empty sequence
    /// or any missing item. A clone must yield the same remaining items.
    ///
    /// If each callback appends at most `max_instructions` instructions, a
    /// rejected sequence never grows the instruction buffer. The same scope
    /// restrictions as [`Self::try_write`] apply.
    #[inline]
    pub fn try_write_sequence<T>(
        &mut self,
        mut items: impl Iterator<Item = Option<T>> + Clone,
        max_instructions: usize,
        start: impl FnOnce(&mut Self),
        mut write: impl FnMut(&mut Self, T),
    ) -> bool {
        let Some(Some(mut item)) = items.next() else {
            return false;
        };
        self.try_write(|writer| {
            // Check the unprocessed tail only when a speculative append
            // could grow the instruction buffer.
            let mut checked = writer.elements.capacity() - writer.elements.len() < max_instructions;
            if checked && items.clone().any(|item| item.is_none()) {
                return Err(());
            }
            let before = writer.elements.len();
            start(writer);
            debug_assert!(writer.elements.len() - before <= max_instructions);
            loop {
                let before = writer.elements.len();
                if !checked && writer.elements.capacity() - before < max_instructions {
                    if items.clone().any(|item| item.is_none()) {
                        return Err(());
                    }
                    checked = true;
                }
                write(writer, item);
                debug_assert!(writer.elements.len() - before <= max_instructions);
                match items.next() {
                    None => return Ok(()),
                    Some(Some(next)) => item = next,
                    Some(None) => return Err(()),
                }
            }
        })
        .is_ok()
    }

    /// Measure the whole string as one piece of text. Internal newlines do
    /// not reset the column or expand groups. LF follows the output line ending.
    /// Use [`Self::literal_text`] when physical lines should affect layout.
    #[inline]
    pub fn text<'text>(&mut self, text: impl Into<Cow<'text, str>>)
    where
        'text: 'a,
    {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        let text = match text {
            Cow::Borrowed(text) => text,
            Cow::Owned(text) => self.allocator.alloc_str(&text),
        };
        let text = Text::new(text);
        self.facts.nonempty_text(text);
        self.elements.push(Instruction::text(text));
    }

    /// Copies transient text into storage owned by this formatting call.
    pub fn text_copied(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let text = self.allocator.alloc_str(text);
        let text = Text::new(text);
        self.facts.nonempty_text(text);
        self.elements.push(Instruction::text(text));
    }

    /// Splits source lines with explicit literal lines, expanding enclosing groups.
    /// Source CR, LF, and CRLF become the selected output line ending, and each
    /// line resets the layout column without structural indentation.
    pub fn literal_text<'text>(&mut self, text: impl Into<Cow<'text, str>>)
    where
        'text: 'a,
    {
        let mut text = match text.into() {
            Cow::Borrowed(text) => text,
            Cow::Owned(text) => self.allocator.alloc_str(&text),
        };
        while !text.is_empty() {
            let line = Text::first_line(text);
            let end = line.source().len();
            if end != 0 {
                // Only explicit literal lines below can mark the enclosing group.
                self.elements.push(Instruction::text(line));
            }
            if end == text.len() {
                break;
            }
            self.literal_line();
            let crlf =
                text.as_bytes()[end] == b'\r' && text.as_bytes().get(end + 1) == Some(&b'\n');
            text = &text[end + 1 + usize::from(crlf)..];
        }
    }

    /// Writes a hard line and requests expansion of its enclosing groups.
    pub fn hard_line(&mut self) {
        self.facts.hard_line(true);
        self.elements.push(Instruction::HardLine);
    }

    /// Writes a hard line without requesting expansion of its enclosing groups.
    pub fn hard_line_without_break_parent(&mut self) {
        self.facts.hard_line(false);
        self.elements.push(Instruction::HardLineOnly);
    }

    /// Preserves trailing whitespace, resets indentation, and expands enclosing groups.
    pub fn literal_line(&mut self) {
        self.facts.hard_line(true);
        self.elements.push(Instruction::LiteralLine);
    }

    /// Preserves trailing whitespace and resets indentation without expanding parents.
    pub fn literal_line_without_break_parent(&mut self) {
        self.facts.hard_line(false);
        self.elements.push(Instruction::LiteralLineOnly);
    }

    /// Preserves source whitespace while returning to the current indentation.
    /// This is the standard Doc composition `markAsRoot(literalline)`.
    pub fn literal_line_with_indent(&mut self) {
        self.facts.hard_line(true);
        self.elements.push(Instruction::LiteralLineAtCurrentIndent);
    }

    /// Insert a literal space that stays a space in both layouts.
    pub fn space(&mut self) {
        self.elements.push(Instruction::text(Text::new(" ")));
    }

    /// Print nothing in flat mode and a line break in broken mode.
    pub fn soft_line(&mut self) {
        self.elements.push(Instruction::SoftLine);
    }

    /// Break only when both the current layout and the named group break.
    pub fn soft_line_if_break(&mut self, group: GroupId) {
        self.facts.conditional_line();
        self.elements
            .push(Instruction::SoftLineIfGroupBreaks(group));
    }

    /// Print one space in flat mode and a line break in broken mode.
    pub fn line(&mut self) {
        self.elements.push(Instruction::NormalLine);
    }

    /// Write one raw Prettier `line` command without adding `breakParent`.
    /// The raw hard line below leaves the first `line` flat. Replacing it
    /// with [`Self::hard_line`] expands the group and prints `"a\nb\nc"`.
    ///
    /// ```
    /// use swc_next_allocator::Allocator;
    /// use swc_next_formatter_core::{LineMode, LineOptions, PrintOptions, Writer};
    ///
    /// let arena = Allocator::new();
    /// let mut writer = Writer::new(&arena);
    /// writer.group(false, |w| {
    ///     w.text("a");
    ///     w.line();
    ///     w.text("b");
    ///     w.raw_line(LineOptions { mode: LineMode::Hard, literal: false });
    ///     w.text("c");
    /// });
    /// assert_eq!(writer.finish().print(PrintOptions::default()), "a b\nc");
    /// ```
    pub fn raw_line(&mut self, options: LineOptions) {
        let element = Instruction::raw_line(options);
        self.facts.observe(element);
        self.elements.push(element);
    }

    /// Removes the spaces and tabs trailing the output at this point.
    pub fn trim(&mut self) {
        self.facts.require_extended_print();
        self.elements.push(Instruction::Trim);
    }

    /// Marks a position for printing with cursor tracking.
    pub fn cursor(&mut self) {
        self.elements.push(Instruction::Cursor);
    }

    /// Associates caller-owned metadata with a scope without affecting layout.
    pub fn label<T>(&mut self, id: LabelId, write: impl FnOnce(&mut Self) -> T) -> T {
        self.facts.label();
        self.elements.push(Instruction::StartLabel(id));
        let result = write(self);
        self.elements.push(Instruction::EndLabel);
        result
    }

    /// Include the text only in the current broken layout.
    pub fn if_break(&mut self, text: &'a str) {
        self.if_break_for(ConditionTarget::Current, text);
    }

    /// Include the text only in the current flat layout.
    pub fn if_flat(&mut self, text: &'a str) {
        self.if_flat_for(ConditionTarget::Current, text);
    }

    /// `ifBreak(text, "", { groupId })`. [`ConditionTarget::Current`] omits `groupId`.
    pub fn if_break_for(&mut self, target: ConditionTarget, text: &'a str) {
        if !text.is_empty() {
            match target {
                ConditionTarget::Current => {
                    let text = Text::new(text);
                    self.facts.nonempty_text(text);
                    self.elements.push(Instruction::text_if_break(text));
                }
                ConditionTarget::Group(_) => {
                    let broken = self.text_fragment(text);
                    let flat = self.text_fragment("");
                    self.if_break_doc(target, broken, flat);
                }
            }
        }
    }

    /// `ifBreak("", text, { groupId })`. [`ConditionTarget::Current`] omits `groupId`.
    pub fn if_flat_for(&mut self, target: ConditionTarget, text: &'a str) {
        if !text.is_empty() {
            match target {
                ConditionTarget::Current => {
                    let text = Text::new(text);
                    self.facts.nonempty_text(text);
                    self.elements.push(Instruction::text_if_flat(text));
                }
                ConditionTarget::Group(_) => {
                    let broken = self.text_fragment("");
                    let flat = self.text_fragment(text);
                    self.if_break_doc(target, broken, flat);
                }
            }
        }
    }

    fn text_fragment(&self, text: &'a str) -> Fragment<'a> {
        let text = Text::new(text);
        let mut facts = Facts::default();
        let elements: &[Instruction<'a>] = if text.source().is_empty() {
            &[]
        } else {
            facts.nonempty_text(text);
            self.allocator.alloc([Instruction::text(text)])
        };
        Fragment::new(elements, facts.scope.finish(elements))
    }

    /// Prettier's `ifBreak(broken, flat, { groupId })`. Both branches
    /// contribute break effects, including the unselected branch.
    pub fn if_break_doc(
        &mut self,
        target: ConditionTarget,
        broken: Fragment<'a>,
        flat: Fragment<'a>,
    ) {
        self.conditional(Condition::Break(target), broken, flat);
    }

    /// Prints `yes` when the configured indentation width falls in `range`.
    /// Zero is a distinct width. Both endpoints are inclusive.
    pub fn if_indent_width(
        &mut self,
        range: std::ops::RangeInclusive<u8>,
        yes: Fragment<'a>,
        no: Fragment<'a>,
    ) {
        let min = *range.start();
        let max = (*range.end()).min(IndentWidth::MAX);
        if range.is_empty() || min > max {
            self.write_fragment(no);
        } else if min == 0 && max == IndentWidth::MAX {
            self.write_fragment(yes);
        } else {
            self.conditional(Condition::IndentWidth(IndentRange { min, max }), yes, no);
        }
    }

    fn conditional(&mut self, test: Condition<'a>, yes: Fragment<'a>, no: Fragment<'a>) {
        let conditional = self.allocator.alloc(Conditional { test, yes, no });
        self.facts.conditional(conditional, false);
        self.elements.push(Instruction::Conditional(conditional));
    }

    /// Defers content until the next line break, suffix boundary, or end of the Doc.
    /// Even empty content registers a pending suffix and affects boundaries.
    pub fn line_suffix<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.elements.len();
        self.facts.line_suffix();
        self.elements
            .push(Instruction::StartLineSuffix { end_offset: 0 });
        let result = write(self);
        let end_offset = instruction_offset(self.elements.len() - start);
        self.elements[start] = Instruction::StartLineSuffix { end_offset };
        self.elements.push(Instruction::EndLineSuffix);
        result
    }

    /// Force a line break here if any deferred suffixes are waiting.
    pub fn line_suffix_boundary(&mut self) {
        self.facts.line_suffix_boundary();
        self.elements.push(Instruction::LineSuffixBoundary);
    }

    /// Request expansion of enclosing groups without inserting a line break.
    pub fn break_parent(&mut self) {
        self.facts.require_break();
        self.elements.push(Instruction::BreakParent);
    }

    /// Choose a layout for the enclosed breaks as a unit. Set `expand` to
    /// request a broken layout even when the group fits on the current line.
    pub fn group<T>(&mut self, expand: bool, write: impl FnOnce(&mut Self) -> T) -> T {
        self.group_with_request(GroupRequest::from(expand), write)
    }

    pub fn group_with_request<T>(
        &mut self,
        request: GroupRequest,
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.group_with_id(request, None, write)
    }

    /// The returned handle refers to a group already written in this document.
    pub fn named_group(&mut self, expand: bool, write: impl FnOnce(&mut Self)) -> GroupId {
        self.named_group_with_request(GroupRequest::from(expand), write)
    }

    pub fn named_group_with_request(
        &mut self,
        request: GroupRequest,
        write: impl FnOnce(&mut Self),
    ) -> GroupId {
        let id = self.next_group_id();
        let scope = self.begin_group(request, Some(id));
        write(self);
        // This callback owns the whole named group. Compacting an iterative
        // group in end_group could invalidate an active observation's range.
        if matches!(request, GroupRequest::Auto)
            && matches!(
                self.elements[scope.start + 1..],
                [
                    Instruction::StartIndent,
                    Instruction::NormalLine,
                    Instruction::EndIndent
                ]
            )
        {
            self.facts.end_group(request, Some(id), scope.outer);
            self.elements[scope.start] = Instruction::IndentedLineGroup(id);
            self.elements.truncate(scope.start + 1);
            self.last_unmeasured_group_end = scope.start + 1;
        } else {
            self.end_group(scope);
        }
        id
    }

    /// Reserves an identity before recording contents shared by layout alternatives.
    pub fn next_group_id(&mut self) -> GroupId {
        Self::reserve_group_id(&mut self.group_count)
    }

    fn reserve_group_id(count: &mut u32) -> GroupId {
        *count = count
            .checked_add(1)
            .expect("document group count exceeds u32::MAX");
        GroupId(super::NonZeroU32::new(*count).expect("group identity is nonzero"))
    }

    pub fn group_with_id<T>(
        &mut self,
        request: GroupRequest,
        id: Option<GroupId>,
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let scope = self.begin_group(request, id);
        let result = write(self);
        self.end_group(scope);
        result
    }

    /// Opens a group for an iterative producer. Close all inner scopes before
    /// passing its handle back to this writer's [`Self::end_group`].
    #[inline]
    pub fn begin_group(&mut self, request: GroupRequest, id: Option<GroupId>) -> GroupScope {
        let start = self.elements.len();
        let outer = self.facts.begin_group();
        self.elements.push(Instruction::StartGroup {
            request,
            effect: BreakEffect::default(),
            id,
            end_offset: 0,
        });
        GroupScope { start, outer }
    }

    /// Assigns an identity when a child needs to reference a group still open in this writer.
    pub fn name_open_group(&mut self, scope: &GroupScope) -> GroupId {
        let Instruction::StartGroup {
            id, end_offset: 0, ..
        } = &mut self.elements[scope.start]
        else {
            unreachable!("group scope must still be open");
        };
        *id.get_or_insert_with(|| Self::reserve_group_id(&mut self.group_count))
    }

    /// Closes the innermost open group and completes its cached break effect.
    pub fn end_group(&mut self, scope: GroupScope) {
        let GroupScope { start, outer } = scope;
        let distance = instruction_offset(self.elements.len() - start);
        let Instruction::StartGroup { request, id, .. } = self.elements[start] else {
            unreachable!("group scope retains its opening instruction");
        };
        let inner = self.facts.end_group(request, id, outer);
        let effect = inner.effect();
        self.elements[start] = if id.is_none()
            && !effect.preferred_breaks()
            && self.last_unmeasured_group_end <= start
            && let Some(summary) = super::flat_summary(&self.elements[start + 1..])
        {
            Instruction::StartGroupWithFlatWidth {
                summary,
                end_offset: distance,
            }
        } else {
            // An enclosing summary cannot cross a child without flat measurements.
            self.last_unmeasured_group_end = self.elements.len() + 1;
            Instruction::StartGroup {
                request,
                effect,
                id,
                end_offset: distance,
            }
        };
        self.elements.push(Instruction::EndGroup(inner));
    }

    /// Add one indentation level to lines that begin within this scope.
    pub fn indent<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let scope = self.begin_indent();
        let result = write(self);
        self.end_indent(scope);
        result
    }

    /// Opens an indentation scope for an iterative producer. Close all inner
    /// scopes before passing its handle to this writer's [`Self::end_indent`].
    #[inline]
    pub fn begin_indent(&mut self) -> IndentScope {
        self.elements.push(Instruction::StartIndent);
        IndentScope(())
    }

    /// Closes the innermost open indentation scope.
    #[inline]
    pub fn end_indent(&mut self, _scope: IndentScope) {
        self.elements.push(Instruction::EndIndent);
    }

    /// Gives a complete scope its own root-relative indentation.
    pub fn absolute_indent<T>(&mut self, width: usize, write: impl FnOnce(&mut Self) -> T) -> T {
        let width = indentation_width(width);
        self.indent_scope(Instruction::StartAbsoluteIndent { width }, write)
    }

    /// Uses the column after a prefix of spaces and tabs as an absolute indent.
    /// Tab stops are resolved when printing. An empty prefix restores the root.
    pub fn absolute_indent_prefix<T>(
        &mut self,
        prefix: &'a str,
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        assert!(
            super::indent::valid_prefix(prefix),
            "indentation must contain only spaces and tabs"
        );
        self.indent_scope(
            Instruction::StartAbsoluteIndentPrefix(ThinStr::new(prefix)),
            write,
        )
    }

    /// Aligns continuations by the spaces left in one level after `used`
    /// columns. Tab indentation adds no alignment.
    pub fn indent_remainder<T>(&mut self, used: usize, write: impl FnOnce(&mut Self) -> T) -> T {
        let part = IndentPart::Remainder(indentation_width(used));
        self.indent_scope(Instruction::StartIndentPart(part), write)
    }

    /// Uses a single indent in tab mode and a fixed alignment in space mode.
    /// Both layouts share the same contents.
    pub fn indent_or_align<T>(&mut self, columns: usize, write: impl FnOnce(&mut Self) -> T) -> T {
        let part = IndentPart::Prefix(indentation_width(columns));
        self.indent_scope(Instruction::StartIndentPart(part), write)
    }

    fn indent_scope<T>(&mut self, start: Instruction<'a>, write: impl FnOnce(&mut Self) -> T) -> T {
        self.elements.push(start);
        let result = write(self);
        self.elements.push(Instruction::EndIndent);
        result
    }

    /// Writes one tab or the spaces left in a level after `used` columns,
    /// with at least one space between adjacent tokens.
    pub fn indent_padding(&mut self, used: usize) {
        self.elements
            .push(Instruction::IndentPadding(indentation_width(used)));
    }

    /// Add one indentation level only if the named group breaks.
    pub fn indent_if_break<T>(&mut self, group: GroupId, write: impl FnOnce(&mut Self) -> T) -> T {
        self.indent_if_break_with_options(
            IndentIfBreakOptions {
                target: ConditionTarget::Group(group),
                negate: false,
            },
            write,
        )
    }

    /// Indents the scope when the selected group mode matches the options.
    pub fn indent_if_break_with_options<T>(
        &mut self,
        options: IndentIfBreakOptions,
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let start = self.elements.len();
        self.facts.indent_if_break(options.target);
        self.elements.push(Instruction::StartIndentIfBreak {
            target: options.target,
            negate: options.negate,
            end_offset: 0,
        });
        let result = write(self);
        let end_offset = instruction_offset(self.elements.len() - start);
        self.elements[start] = Instruction::StartIndentIfBreak {
            target: options.target,
            negate: options.negate,
            end_offset,
        };
        self.elements.push(Instruction::EndIndent);
        result
    }

    /// Add a fixed number of columns to the indentation in this scope.
    /// Use [`Self::align_spaces`] when the language requires literal spaces.
    pub fn align<T>(&mut self, width: usize, write: impl FnOnce(&mut Self) -> T) -> T {
        if width == 0 {
            return write(self);
        }
        let width = indentation_width(width);
        self.elements.push(Instruction::StartAlign { width });
        let result = write(self);
        self.elements.push(Instruction::EndAlign { width });
        result
    }

    /// Indents by one printed level, always using at least one space.
    /// Nested indentation cannot turn these spaces into tabs.
    pub fn indent_spaces<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.space_indent(None, write)
    }

    /// Aligns the scope by a fixed number of spaces, even under tab indentation.
    pub fn align_spaces<T>(&mut self, width: usize, write: impl FnOnce(&mut Self) -> T) -> T {
        let Some(width) = NonZeroU32::new(indentation_width(width)) else {
            return write(self);
        };
        self.space_indent(Some(width), write)
    }

    fn space_indent<T>(
        &mut self,
        width: Option<NonZeroU32>,
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.facts.space_indent();
        self.elements.push(Instruction::StartSpaceIndent(width));
        let result = write(self);
        let kind = RichIndentKind::SpaceIndent(width);
        self.elements.push(Instruction::EndRichIndent(kind));
        result
    }

    /// Aligns the scope with an unchanged string prefix.
    pub fn align_text<T>(&mut self, prefix: &'a str, write: impl FnOnce(&mut Self) -> T) -> T {
        if prefix.is_empty() {
            return write(self);
        }
        let text = self.allocator.alloc(AlignText {
            source: prefix,
            width: crate::measure_text_width(prefix),
        });
        self.facts.require_rich_indent();
        self.elements.push(Instruction::StartAlignText(text));
        let result = write(self);
        self.elements
            .push(Instruction::EndRichIndent(RichIndentKind::AlignText));
        result
    }

    /// Undo the most recent indentation or alignment within this scope.
    pub fn dedent<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.facts.require_rich_indent();
        self.elements.push(Instruction::StartDedent);
        let result = write(self);
        self.elements
            .push(Instruction::EndRichIndent(RichIndentKind::Dedent));
        result
    }

    /// Make the current indentation the root for nested [`Self::dedent_to_root`]
    /// calls. This lets an embedded document return to its container prefix.
    pub fn mark_as_root<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.elements.push(Instruction::StartMarkRoot);
        let result = write(self);
        self.elements
            .push(Instruction::EndRichIndent(RichIndentKind::MarkRoot));
        result
    }

    /// Restore the indentation at the innermost [`Self::mark_as_root`] for
    /// this scope, or the document root if no explicit root is active.
    pub fn dedent_to_root<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.elements.push(Instruction::StartDedentToRoot);
        let result = write(self);
        self.elements
            .push(Instruction::EndRichIndent(RichIndentKind::DedentToRoot));
        result
    }

    /// Pack as many entries as fit on each line. Use [`Self::fill_entry`]
    /// for each piece of content and each intervening separator.
    pub fn fill<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.fill_with_separator_policy(|writer| (write(writer), FillSeparatorPolicy::Preserve))
    }

    /// Builds a Fill and applies the caller's separator policy to that same scope.
    /// Content and separator entries alternate; only separators containing exactly
    /// two hard lines are collapsed. Required parent breaks are retained.
    pub fn fill_with_separator_policy<T>(
        &mut self,
        write: impl FnOnce(&mut Self) -> (T, FillSeparatorPolicy),
    ) -> T {
        let start = self.elements.len();
        self.elements.push(Instruction::StartFill);
        let (result, policy) = write(self);
        let end = self.elements.len();
        self.elements.push(Instruction::EndFill);
        if policy == FillSeparatorPolicy::CollapseEmptyLines {
            self.collapse_empty_fill_separators(start + 1, end);
        }
        result
    }

    fn collapse_empty_fill_separators(&mut self, mut index: usize, scope_end: usize) {
        let mut separator = false;
        while index < scope_end {
            let Instruction::StartFillPart { end_offset } = self.elements[index] else {
                unreachable!("fill cleanup visits complete owned entries");
            };
            let end = index + end_offset as usize;
            debug_assert!(
                end < scope_end,
                "fill entry stays inside its completed scope"
            );
            if separator
                && matches!(
                    self.elements[index + 1..end],
                    [Instruction::HardLine, Instruction::HardLine]
                )
            {
                self.elements[end - 1] = Instruction::BreakParent;
            }
            separator = !separator;
            index = end + 1;
        }
    }

    /// Fill entries alternate between content and its following separator.
    pub fn fill_entry<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.fill_entry_with_handle(write).1
    }

    /// Return a handle so [`Self::extend_fill_entry`] can add a suffix
    /// before the next entry starts.
    pub fn fill_entry_with_handle<T>(
        &mut self,
        write: impl FnOnce(&mut Self) -> T,
    ) -> (FillEntry, T) {
        let start = self.elements.len();
        self.elements
            .push(Instruction::StartFillPart { end_offset: 0 });
        let result = write(self);
        let end_offset = instruction_offset(self.elements.len() - start);
        self.elements[start] = Instruction::StartFillPart { end_offset };
        self.elements.push(Instruction::EndFillPart);
        let end = self.elements.len();
        (FillEntry { start, end }, result)
    }

    /// Keep additional text in the same layout decision as the previous entry.
    ///
    /// # Panics
    ///
    /// Panics if the entry no longer ends at the writer's current position.
    pub fn extend_fill_entry(&mut self, entry: FillEntry, write: impl FnOnce(&mut Self)) {
        assert_eq!(
            self.elements.len(),
            entry.end,
            "a fill suffix must extend the writer's final completed entry"
        );
        self.elements.pop();
        write(self);
        let end_offset = instruction_offset(self.elements.len() - entry.start);
        self.elements[entry.start] = Instruction::StartFillPart { end_offset };
        self.elements.push(Instruction::EndFillPart);
    }

    /// Writes once and measures only appended instructions; the slice never escapes.
    pub fn write_with_clean_text_width<E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<(), E>,
    ) -> Result<Option<usize>, E> {
        let start = self.elements.len();
        write(self)?;
        Ok(super::text::clean_text_width(&self.elements[start..]))
    }

    /// Writes once and checks the appended primary document for line instructions
    /// or multiline text.
    pub fn write_with_line_breaks<E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<(), E>,
    ) -> Result<bool, E> {
        let start = self.elements.len();
        write(self)?;
        Ok(query::has_line_breaks_in(&self.elements[start..]))
    }

    /// Observes this construction scope without scanning its instruction stream.
    pub fn write_with_intrinsic_lines<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<(T, bool), E> {
        let outer = mem::take(&mut self.facts.observed_line);
        let result = write(self);
        let intrinsic_lines = self.facts.observed_line;
        self.facts.observed_line |= outer;
        result.map(|value| (value, intrinsic_lines))
    }

    /// Syntax is consumed once; only completed documents are retained.
    pub fn record_with_value<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<(Fragment<'a>, T), E> {
        // The callback can replace the child. Seal into the parent arena.
        let allocator = self.allocator;
        let child = self.recording_writer();
        let value = write(child)?;
        let fragment = child.seal_recording(allocator);
        (self.group_count, self.tracked) = (child.group_count, child.tracked);
        Ok((fragment, value))
    }

    /// Collect the groups whose width-driven breaks should be retained when
    /// reconsidering an enclosing layout. Nested observations share the list.
    pub fn observe_breaks<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<(T, &'a [GroupId]), E> {
        let outer = self.tracked;
        let start = outer.unwrap_or(&TrackedGroup::Empty);
        self.tracked = Some(start);
        let result = write(self);
        let mut end = self.tracked.unwrap_or(start);
        if outer.is_none() || result.is_err() {
            self.tracked = outer;
        }
        let value = result?;
        if std::ptr::eq(start, end) {
            return Ok((value, &[]));
        }
        let mut groups = ArenaVec::with_capacity_in(1, self.allocator);
        while !std::ptr::eq(start, end) {
            let TrackedGroup::Group(id, previous) = end else {
                break;
            };
            groups.push(*id);
            end = previous;
        }
        Ok((value, groups.into_bump_slice()))
    }

    /// Like an automatic group, but when observed by [`Self::observe_breaks`]
    /// a break in the initial layout becomes required in the selected layout.
    pub fn retain_group_break<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let Some(_) = self.tracked else {
            return self.group(false, write);
        };
        let scope = self.begin_group(GroupRequest::Auto, None);
        let result = write(self);
        // A source-forced group cannot acquire another break. Otherwise its
        // existing open scope can report the mode without recording a copy.
        if !self.facts.scope.effect().preferred_breaks() {
            let id = self.name_open_group(&scope);
            let previous = self.tracked.expect("the enclosing observation is active");
            self.tracked = Some(self.allocator.alloc(TrackedGroup::Group(id, previous)));
        }
        self.end_group(scope);
        result
    }

    /// Select `yes` if any observed group broke while laying out `no`.
    pub fn if_measured_break(
        &mut self,
        groups: &'a [GroupId],
        yes: Fragment<'a>,
        no: Fragment<'a>,
    ) {
        if groups.is_empty() {
            self.write_fragment(no);
        } else {
            self.conditional(Condition::MeasuredBreak(ThinSlice::new(groups)), yes, no);
        }
    }

    fn seal_recording(&self, allocator: &'a Allocator) -> Fragment<'a> {
        let summary = self.facts.scope.finish(&self.elements);
        Fragment::seal(allocator, &self.elements, summary)
    }

    fn recording_writer(&mut self) -> &mut Self {
        // Keep one scratch writer per depth. Reset it here so that a failed
        // callback can only leave behind the buffers for this and deeper scopes.
        let child = self
            .recording
            .get_or_insert_with(|| Box::new(Self::new(self.allocator)));
        child.allocator = self.allocator;
        child.group_count = self.group_count;
        child.tracked = self.tracked;
        child.facts = Facts::default();
        child.last_unmeasured_group_end = 0;
        child.elements.clear();
        child
    }

    /// Record an anonymous group so the caller can choose between the
    /// whole group and its contents after inspecting the callback result.
    pub fn record_group_with_value<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<(RecordedGroup<'a>, T), E> {
        let (grouped, value) =
            self.record_with_value(|writer| writer.group_with_request(GroupRequest::Auto, write))?;
        let [
            Instruction::StartGroup { id: None, .. } | Instruction::StartGroupWithFlatWidth { .. },
            ..,
            Instruction::EndGroup(_),
        ] = grouped.elements()
        else {
            unreachable!("recorded group retains its complete anonymous outer scope");
        };
        Ok((RecordedGroup { grouped }, value))
    }

    /// Wraps a completed scope without recording its syntax or allocating a named group.
    pub fn group_fragment(&self, expand: bool, fragment: Fragment<'a>) -> Fragment<'a> {
        self.group_fragment_with_request(GroupRequest::from(expand), fragment)
    }

    pub fn group_fragment_with_request(
        &self,
        request: GroupRequest,
        fragment: Fragment<'a>,
    ) -> Fragment<'a> {
        self.group_fragment_with_id(request, None, fragment)
    }

    pub fn group_fragment_with_id(
        &self,
        request: GroupRequest,
        id: Option<GroupId>,
        fragment: Fragment<'a>,
    ) -> Fragment<'a> {
        let effect = BreakEffect::from_request(request).join(fragment.effect());
        let inner_capabilities = fragment.capabilities();
        let capabilities = if id.is_some() {
            FragmentCapabilities::General
        } else if effect.preferred_breaks() || fragment.conditional_lines() {
            FragmentCapabilities::from_flat(inner_capabilities.permits_flat())
        } else if inner_capabilities.is_neutral() {
            FragmentCapabilities::NeutralWithGroups
        } else {
            inner_capabilities
        };
        let mut facts = Facts::default();
        facts.fragment(fragment);
        facts.include_group(request, id);
        let elements = self.allocator.alloc([
            Instruction::StartGroup {
                request,
                effect,
                id,
                end_offset: 2,
            },
            Instruction::fragment(fragment),
            Instruction::EndGroup(facts.scope),
        ]);
        Fragment::new(elements, facts.scope.finish_with_capabilities(capabilities))
    }

    /// Write a Prettier `group` with independent `contents` and `expandedStates`.
    ///
    /// `[first, ...rest]` preserves the entire `expandedStates` array.
    /// Fitting starts with `contents`, skips `first` and tries the intermediate
    /// states in order. The last state is the fallback, including `first`
    /// when `rest` is empty.
    ///
    /// An inherited flat layout selects `contents`. Otherwise [`GroupRequest::Expanded`]
    /// selects the fallback without fitting. Use [`Self::write_alternatives`]
    /// when the first candidate also supplies `contents`.
    pub fn write_group_with_states(
        &mut self,
        request: GroupRequest,
        id: Option<GroupId>,
        contents: Fragment<'a>,
        first: Fragment<'a>,
        rest: &[Fragment<'a>],
    ) {
        let mut states = ArenaVec::with_capacity_in(rest.len() + 1, self.allocator);
        states.push(first);
        states.extend_from_slice(rest);
        let group = super::group::with_states(
            self.allocator,
            request,
            id,
            contents,
            states.into_bump_slice(),
        );
        self.facts.group(group);
        self.elements.push(group.element());
    }

    /// Imports an independent document as a fragment in this writer's group namespace.
    /// Each call reserves fresh named group IDs, including their conditional references.
    /// Reusing the returned fragment shares those IDs within this formatting call.
    /// Current-mode conditions and caller-owned label IDs retain their meaning.
    /// Supply the complete label table when encoding a composed document with label records.
    ///
    /// The document's arena and any borrowed source or encoded buffer must remain
    /// alive for `'a`. Shared scopes are retained while changed instructions are
    /// allocated in this writer's arena.
    pub fn import_doc(&mut self, doc: &Doc<'a>) -> Fragment<'a> {
        transform::import_doc(self.allocator, doc, &mut self.group_count)
    }

    /// Imports and appends an independent document. See [`Self::import_doc`] for
    /// group scoping and borrowed storage requirements.
    pub fn write_doc(&mut self, doc: &Doc<'a>) {
        let fragment = self.import_doc(doc);
        self.write_fragment(fragment);
    }

    /// Resolves labels in a fragment from this writer. Missing replacements
    /// keep their fallback contents. The result consumes the label namespace.
    pub fn resolve_labels(
        &self,
        root: Fragment<'a>,
        replacements: &[Option<Fragment<'a>>],
    ) -> Fragment<'a> {
        if !root.summary.has_labels() {
            return root;
        }
        transform::rewrite(
            self.allocator,
            root,
            transform::Operation::Labels(replacements),
        )
    }

    /// Renders a complete fragment in this writer's group namespace at unlimited width.
    /// Returns its text as a fragment only when the selected layout fits on one line.
    pub fn single_line_fragment(
        &self,
        fragment: Fragment<'a>,
        options: PrintOptions,
    ) -> Option<Fragment<'a>> {
        // The probe's group modes and indentation stacks can be released before
        // the outer document is printed.
        let scratch = Allocator::new();
        let doc = Doc {
            allocator: &scratch,
            root: fragment,
            group_count: self.group_count,
            label_data: &[],
        };
        let options = PrintOptions {
            line_ending: LineEnding::Lf,
            ..options
        };
        let result =
            super::printer::print(doc, options, usize::MAX, super::printer::Target::TEXT, 0)
                .expect("cursor collection is disabled");
        (!result.text.contains('\n'))
            .then(|| self.text_fragment(self.allocator.alloc_str(&result.text)))
    }

    /// Builds a zero-based interpolation slot for a guest document.
    /// Insert it with [`Self::write_fragment`]. [`Self::interpolate`] fills it
    /// with the parent fragment at the same index.
    #[must_use]
    pub fn interpolation_slot(&self, index: u32) -> Fragment<'a> {
        transform::summarize_array(
            self.allocator,
            [
                Instruction::StartLabel(LabelId(index)),
                Instruction::EndLabel,
            ],
        )
    }

    /// Imports a guest and fills its [interpolation slots](Self::interpolation_slot).
    /// Each executable layout must use every slot exactly once in source order.
    pub fn interpolate(&mut self, guest: &Doc<'a>, holes: &[Fragment<'a>]) -> Option<Fragment<'a>> {
        if !guest.has_interpolation_slots(holes.len()) {
            return None;
        }
        let guest = self.import_doc(guest);
        let replacements: Vec<_> = holes.iter().copied().map(Some).collect();
        Some(self.resolve_labels(guest, &replacements))
    }

    /// Appends a fragment created or imported in this writer's group namespace.
    pub fn write_fragment(&mut self, fragment: Fragment<'a>) {
        self.facts.fragment(fragment);
        self.elements.push(Instruction::fragment(fragment));
    }

    #[cold]
    #[inline(never)]
    fn write_labeled_flat_fragment(&mut self, fragment: FlatFragment<'a>) {
        self.write_fragment(super::labels::project(self.allocator, fragment));
    }

    #[inline]
    pub fn write_flat_fragment(&mut self, fragment: FlatFragment<'a>) {
        if fragment.0.summary.has_labels() {
            self.write_labeled_flat_fragment(fragment);
            return;
        }
        self.facts.flat_fragment(fragment.0);
        self.elements.push(Instruction::flat_fragment(fragment));
    }

    /// Writes a recorded scope with optional lines removed, retaining its group IDs.
    /// Uses the same transformation as [`Doc::remove_lines`].
    pub fn write_fragment_without_lines(&mut self, fragment: Fragment<'a>) {
        self.write_fragment(transform::remove_lines(self.allocator, fragment));
    }

    /// Emits a scope's primary layout without optional lines or width-dependent alternatives.
    /// Named group bindings and required lines remain in the recorded scope.
    pub fn write_inline_fragment(&mut self, fragment: Fragment<'a>) {
        self.write_fragment(transform::inline(self.allocator, fragment));
    }

    pub fn write_neutral_fragment(&mut self, NeutralFragment(fragment): NeutralFragment<'a>) {
        if matches!(
            fragment.capabilities(),
            FragmentCapabilities::NeutralWithGroups
        ) {
            // A group can reset remeasurement even if it emits no optional lines.
            self.write_fragment(fragment);
        } else {
            self.write_flat_fragment(FlatFragment(fragment));
        }
    }

    /// Write Prettier's `conditionalGroup([...preferred, fallback])`.
    /// The first preferred layout supplies `contents`. If `preferred` is
    /// empty, `fallback` serves as both the primary and final layout.
    /// Break requests inside candidates stop at the conditional group.
    pub fn write_alternatives(&mut self, preferred: &[Fragment<'a>], fallback: Fragment<'a>) {
        let mut choices = ArenaVec::with_capacity_in(preferred.len().max(1), self.allocator);
        if preferred.is_empty() {
            choices.push(fallback);
        } else {
            choices.extend_from_slice(preferred);
        }
        let group = super::group::compact(self.allocator, choices.into_bump_slice(), fallback);
        self.facts.group(group);
        self.elements.push(group.element());
    }

    /// Move the completed document into the arena. Use [`Self::with_doc`]
    /// for immediate printing or encoding without retaining the root there.
    pub fn finish(self) -> Doc<'a> {
        drop(self.recording);
        let summary = self.facts.scope.finish(&self.elements);
        Doc {
            allocator: self.allocator,
            group_count: self.group_count,
            root: Fragment::seal(self.allocator, &self.elements, summary),
            label_data: &[],
        }
    }

    /// Consumes a document while its root instructions are still in the writer's buffer.
    pub fn with_doc<T>(self, consume: impl FnOnce(Doc<'_>) -> T) -> T {
        drop(self.recording);
        let root = Fragment::new(&self.elements, self.facts.scope.finish(&self.elements));
        consume(Doc {
            allocator: self.allocator,
            group_count: self.group_count,
            root,
            label_data: &[],
        })
    }
}
