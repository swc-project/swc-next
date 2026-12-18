//! One forward JSX sibling stream prepares borrowed words and their boundaries.

mod text;

use self::text::{
    JsxSeparator, JsxTextChunk, JsxTextChunks, jsx_text_has_trailing_inline_space,
    jsx_text_may_need_edge_protection,
};
use swc_next_ecma_ast::{
    Expr, ExprData, GetSpan, JsxChild, JsxChildData, JsxExpressionContainer, JsxExpressionData,
    Span, SubRange,
};

use super::{Formatter, JsxBraceRole};
use crate::formatter::expressions::parentheses::ExpressionContent;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, QuoteStyle,
    document::{ConditionTarget, FillEntry, Fragment, GroupId, Writer, WriterExt},
};

#[derive(Default)]
pub(super) struct JsxChildrenLayout {
    pub(super) has_content: bool,
    pub(super) contains_tag: bool,
    pub(super) multiple_expressions: bool,
    pub(super) template_only: bool,
    pub(super) leading_line: JsxBoundaryLine,
    pub(super) trailing_line: JsxBoundaryLine,
    pub(super) source: Option<Span>,
    pub(super) group: Option<GroupId>,
    grouped_text: bool,
    leading_space: Option<JsxLeadingSpace>,
    trailing_space: bool,
    only_space: bool,
    single_quote: bool,
    fixed_line: bool,
}

#[derive(Clone, Copy)]
enum JsxLeadingSpace {
    Separator(LineConstraint),
    Literal,
}

impl JsxChildrenLayout {
    fn space_layout(&self) -> JsxSpaceLayout {
        if self.fixed_line {
            JsxSpaceLayout::Fixed
        } else {
            JsxSpaceLayout::Conditional(ConditionTarget::Current)
        }
    }

    pub(super) fn write<'ast>(&self, content: Fragment<'ast>, writer: &mut Writer<'ast>) {
        if self.only_space {
            write_jsx_space(self.single_quote, None, self.space_layout(), writer);
            return;
        }
        let write = |writer: &mut Writer<'ast>| {
            if let Some(JsxLeadingSpace::Separator(following)) = self.leading_space {
                write_jsx_space(
                    self.single_quote,
                    Some(following),
                    self.space_layout(),
                    writer,
                );
            }
            writer.write_fragment(content);
        };
        if self.grouped_text {
            writer.group(false, write);
        } else {
            write(writer);
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) enum JsxBoundaryLine {
    #[default]
    Soft,
    SourceBreak,
    Inline,
    Hard,
}

impl JsxBoundaryLine {
    fn for_text_edge(touches_space: bool, multiline: bool) -> Self {
        match (touches_space, multiline) {
            (false, _) => Self::Soft,
            (true, false) => Self::Inline,
            (true, true) => Self::Hard,
        }
    }

    pub(super) fn write(self, writer: &mut Writer<'_>) {
        match self {
            Self::Soft => writer.soft_line(),
            Self::SourceBreak => writer.group(true, Writer::soft_line),
            Self::Inline => {}
            Self::Hard => writer.hard_line(),
        }
    }
}

#[derive(Clone, Copy)]
enum JsxContentEdge {
    Word {
        single_utf16_unit: bool,
        before_self_closing: bool,
        starts_with_space: bool,
        ends_with_space: bool,
    },
    NonText {
        self_closing: bool,
        nested_jsx: bool,
    },
    WhitespaceLiteral {
        leading: bool,
    },
}

impl JsxContentEdge {
    fn starts_with_space(self) -> bool {
        matches!(
            self,
            Self::Word {
                starts_with_space: true,
                ..
            }
        )
    }

    fn ends_with_space(self) -> bool {
        matches!(
            self,
            Self::Word {
                ends_with_space: true,
                ..
            }
        )
    }

    fn line_to(self, next: Self, text_line: bool, opaque_text_edges: bool) -> JsxBoundaryLine {
        use JsxBoundaryLine::{Hard, Inline, Soft};

        let (single_unit, adjacent_self_closing, following_self_closing) = match (self, next) {
            (
                Self::Word {
                    single_utf16_unit, ..
                },
                Self::NonText { self_closing, .. },
            ) => (single_utf16_unit, self_closing, self_closing),
            (
                Self::NonText { self_closing, .. },
                Self::Word {
                    single_utf16_unit,
                    before_self_closing,
                    ..
                },
            ) => (single_utf16_unit, self_closing, before_self_closing),
            _ if text_line => return Hard,
            (Self::WhitespaceLiteral { leading }, Self::NonText { nested_jsx, .. })
                if leading || !nested_jsx =>
            {
                return Hard;
            }
            (Self::WhitespaceLiteral { .. }, _) => return Soft,
            (_, Self::WhitespaceLiteral { .. }) | (Self::Word { .. }, Self::Word { .. }) => {
                return Inline;
            }
            (Self::NonText { .. }, Self::NonText { .. }) => return Hard,
        };
        // A source line tests the sibling after the entire text run, even
        // when deciding whether its first word can join the preceding child.
        let can_join = single_unit || !adjacent_self_closing;
        if text_line && !opaque_text_edges {
            if single_unit && !following_self_closing {
                return Soft;
            }
            // A source newline may be a soft separator that wrapped on the
            // previous pass. Keep it broken without invalidating later groups.
            if can_join {
                return JsxBoundaryLine::SourceBreak;
            }
        } else if can_join {
            return Soft;
        }
        Hard
    }
}

#[derive(Default)]
struct JsxChildrenStream {
    layout: JsxChildrenLayout,
    previous: Option<(JsxContentEdge, Span, FillEntry)>,
    pending: Option<(JsxSeparator, Span)>,
    contains_text: bool,
    seen_expression: bool,
    has_empty_line: bool,
    opaque_text_edges: bool,
    mdx_root: bool,
}

impl JsxChildrenStream {
    fn text<'ast>(
        &mut self,
        chunks: impl Iterator<Item = (JsxTextChunk<'ast>, Span)>,
        text_span: Span,
        before_self_closing: bool,
        formatter: &Formatter<'ast, '_>,
        writer: &mut Writer<'ast>,
    ) -> bool {
        let mut meaningful = text_span.start == text_span.end;
        for (chunk, source) in chunks {
            match chunk {
                JsxTextChunk::Word {
                    text,
                    starts_with_space,
                    ends_with_space,
                } => {
                    let edge = JsxContentEdge::Word {
                        single_utf16_unit: text.encode_utf16().nth(1).is_none(),
                        before_self_closing,
                        starts_with_space,
                        ends_with_space,
                    };
                    self.boundary(edge, source, formatter, writer);
                    let (entry, ()) = writer.fill_entry_with_handle(|writer| writer.text(text));
                    self.after(edge, source, entry);
                    self.contains_text = true;
                    meaningful = true;
                }
                JsxTextChunk::Separator(separator) => {
                    meaningful |= matches!(separator, JsxSeparator::Space);
                    self.separator(separator, source, formatter, writer);
                }
            }
        }
        meaningful
    }

    fn separator(
        &mut self,
        separator: JsxSeparator,
        source: Span,
        formatter: &Formatter<'_, '_>,
        writer: &mut Writer<'_>,
    ) {
        // A lone physical line break between children has no JSX value. Keep
        // the boundary selected by those children, including after a space literal.
        if matches!(separator, JsxSeparator::Newline { empty_line: false })
            || matches!(separator, JsxSeparator::Newline { .. })
                && self.previous.as_ref().is_some_and(|(edge, ..)| {
                    matches!(edge, JsxContentEdge::WhitespaceLiteral { .. })
                })
        {
            return;
        }
        if let Some((JsxSeparator::Space, previous)) = self.pending
            && matches!(separator, JsxSeparator::Space)
            && matches!(
                formatter.line_constraint(previous.end, source.start),
                LineConstraint::NewLine(_)
            )
        {
            self.pending = None;
            self.space_literal(previous, formatter, writer);
        }
        match (&mut self.pending, separator) {
            (Some((JsxSeparator::Space, span)), JsxSeparator::Space) => {
                span.end = source.end;
            }
            (Some((JsxSeparator::Space, _)), _) => {}
            (pending, separator) => *pending = Some((separator, source)),
        }
        self.contains_text |= matches!(separator, JsxSeparator::Space);
    }

    fn space_literal(
        &mut self,
        source: Span,
        formatter: &Formatter<'_, '_>,
        writer: &mut Writer<'_>,
    ) {
        let edge = JsxContentEdge::WhitespaceLiteral {
            leading: self.previous.is_none(),
        };
        self.boundary(edge, source, formatter, writer);
        let (entry, ()) = writer.fill_entry_with_handle(|writer| {
            write_jsx_space(
                self.layout.single_quote,
                None,
                JsxSpaceLayout::Explicit,
                writer,
            );
        });
        self.after(edge, source, entry);
        self.contains_text = true;
    }

    fn boundary(
        &mut self,
        next: JsxContentEdge,
        source: Span,
        formatter: &Formatter<'_, '_>,
        writer: &mut Writer<'_>,
    ) {
        let pending = self.pending.take();
        let Some((previous, previous_source, _)) = self.previous.as_ref() else {
            let start = if let Some((JsxSeparator::Space, space)) = pending {
                self.layout.leading_space = Some(JsxLeadingSpace::Separator(jsx_line_constraint(
                    formatter,
                    space.end,
                    source.start,
                    next.starts_with_space(),
                )));
                space.start
            } else {
                if matches!(next, JsxContentEdge::WhitespaceLiteral { .. }) {
                    self.layout.leading_space = Some(JsxLeadingSpace::Literal);
                }
                source.start
            };
            self.layout.source = Some(Span::new(start, source.end));
            self.layout.leading_line = if self.layout.leading_space.is_none() {
                JsxBoundaryLine::for_text_edge(
                    next.starts_with_space(),
                    matches!(pending, Some((JsxSeparator::TextLine, _))),
                )
            } else {
                JsxBoundaryLine::Soft
            };
            return;
        };
        let previous = *previous;
        let previous_end = previous_source.end;
        let touches_space = previous.ends_with_space() || next.starts_with_space();
        writer.fill_entry(|writer| match pending {
            Some((JsxSeparator::Space, space)) => {
                if self.mdx_root {
                    writer.line();
                    return;
                }
                let before = jsx_line_constraint(
                    formatter,
                    previous_end,
                    space.start,
                    previous.ends_with_space(),
                );
                let following = jsx_line_constraint(
                    formatter,
                    space.end,
                    source.start,
                    next.starts_with_space(),
                );
                before.write(writer, FlatSeparator::Empty, |_| {});
                let layout = if matches!(before, LineConstraint::NewLine(_)) {
                    JsxSpaceLayout::Explicit
                } else {
                    self.layout.space_layout()
                };
                write_jsx_space(self.layout.single_quote, Some(following), layout, writer);
            }
            Some((JsxSeparator::Words, _)) => {
                let constraint =
                    jsx_line_constraint(formatter, previous_end, source.start, touches_space);
                constraint.write_breakable(writer, FlatSeparator::Space);
            }
            Some((JsxSeparator::Newline { empty_line }, _)) => {
                let constraint = formatter.line_constraint(previous_end, source.start);
                constraint.write(writer, FlatSeparator::Empty, |writer| {
                    writer.hard_line();
                    if empty_line {
                        writer.hard_line();
                        self.has_empty_line = true;
                    }
                });
            }
            Some((JsxSeparator::TextLine, _)) | None => {
                let text_line = pending.is_some();
                let constraint =
                    jsx_line_constraint(formatter, previous_end, source.start, touches_space);
                constraint.write(writer, FlatSeparator::Empty, |writer| {
                    previous
                        .line_to(next, text_line, self.opaque_text_edges)
                        .write(writer);
                });
            }
        });
    }

    fn after(&mut self, edge: JsxContentEdge, source: Span, entry: FillEntry) {
        self.previous = Some((edge, source, entry));
        self.layout.has_content = true;
        self.layout.source.get_or_insert(source).end = source.end;
        self.layout.trailing_space = matches!(edge, JsxContentEdge::WhitespaceLiteral { .. });
    }

    fn finish(
        mut self,
        formatter: &Formatter<'_, '_>,
        writer: &mut Writer<'_>,
    ) -> JsxChildrenLayout {
        if let Some((edge, ..)) = self.previous {
            self.layout.trailing_line = JsxBoundaryLine::for_text_edge(
                edge.ends_with_space(),
                matches!(self.pending, Some((JsxSeparator::TextLine, _))),
            );
        }
        if let Some((JsxSeparator::Space, source)) = self.pending {
            self.layout.source.get_or_insert(source).end = source.end;
            if let Some((edge, previous, entry)) = self.previous {
                self.layout.trailing_space = true;
                self.layout.trailing_line = JsxBoundaryLine::Soft;
                let before = jsx_line_constraint(
                    formatter,
                    previous.end,
                    source.start,
                    edge.ends_with_space(),
                );
                // The trailing space belongs to the enclosing JSX layout, while
                // its retained fill entry may independently fit on one line.
                let layout = if matches!(before, LineConstraint::NewLine(_)) {
                    JsxSpaceLayout::Explicit
                } else {
                    self.layout.group = (!self.layout.fixed_line).then(|| writer.next_group_id());
                    self.layout
                        .group
                        .map_or(self.layout.space_layout(), |group| {
                            JsxSpaceLayout::Conditional(ConditionTarget::Group(group))
                        })
                };
                writer.extend_fill_entry(entry, |writer| {
                    before.write(writer, FlatSeparator::Empty, |_| {});
                    write_jsx_space(self.layout.single_quote, None, layout, writer);
                });
            } else {
                self.layout.only_space = true;
                self.layout.has_content = true;
            }
        }
        self.layout.grouped_text = self.contains_text
            && self.layout.leading_space.is_none()
            && !self.layout.trailing_space
            && !self.layout.only_space;
        self.layout
    }
}

fn jsx_line_constraint(
    formatter: &Formatter<'_, '_>,
    start: u32,
    end: u32,
    touches_space: bool,
) -> LineConstraint {
    let constraint = formatter.line_constraint(start, end);
    if constraint != LineConstraint::Unconstrained || !touches_space {
        return constraint;
    }
    // Moving a physical line can activate or trim significant text whitespace.
    if formatter.line_breaks(start, end) == 0 {
        LineConstraint::SameLine
    } else {
        LineConstraint::NewLine(1)
    }
}

#[derive(Clone, Copy)]
enum JsxSpaceLayout {
    Explicit,
    Fixed,
    Conditional(ConditionTarget),
}

fn write_jsx_space<'ast>(
    single_quote: bool,
    following: Option<LineConstraint>,
    layout: JsxSpaceLayout,
    writer: &mut Writer<'ast>,
) {
    let space = if single_quote { "{' '}" } else { "{\" \"}" };
    if following.is_some_and(|boundary| matches!(boundary, LineConstraint::NewLine(_))) {
        // Text space before a required line break has no JSX value.
        writer.text(space);
    } else {
        match layout {
            JsxSpaceLayout::Explicit => writer.text(space),
            JsxSpaceLayout::Fixed => writer.text(" "),
            JsxSpaceLayout::Conditional(target) => {
                writer.if_break_for(target, space);
                writer.if_flat_for(target, " ");
            }
        }
    }
    if let Some(boundary) = following {
        boundary.write_breakable(writer, FlatSeparator::Empty);
    }
}

/// Child eligibility and its eventual printer share the actual prepared core.
struct JsxChildExpression {
    original: Expr,
    content: Option<ExpressionContent>,
    kind: JsxChildExpressionKind,
}

#[derive(Clone, Copy)]
enum JsxChildExpressionKind {
    Expression,
    Space,
    Template,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_jsx_children(
        &mut self,
        children: SubRange<JsxChild>,
        fixed_line: bool,
        mdx_root: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<JsxChildrenLayout, FormatError> {
        self.with_recursion_scope(|formatter| {
            formatter.format_jsx_children_inner(children, fixed_line, mdx_root, writer)
        })
    }

    fn format_jsx_children_inner(
        &mut self,
        children: SubRange<JsxChild>,
        fixed_line: bool,
        mdx_root: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<JsxChildrenLayout, FormatError> {
        let ast = self.ast;
        let mut stream = JsxChildrenStream {
            mdx_root,
            ..Default::default()
        };
        stream.layout.single_quote = self.options.quote_style == QuoteStyle::Single;
        stream.layout.fixed_line = fixed_line;
        let prepare_text = children.len() > 1
            && children.iter().any(|id| {
                let child = ast.get_node_in_sub_range(id);
                match ast.jsx_child_data(child) {
                    JsxChildData::JsxText(text) => {
                        jsx_text_may_need_edge_protection(ast.get_utf8(text.value(ast)))
                    }
                    _ => false,
                }
            });
        let mut prepared_text = Vec::new();
        // Plain ASCII text has no protected edges to coordinate.
        if prepare_text {
            for id in children.iter() {
                let child = ast.get_node_in_sub_range(id);
                if let JsxChildData::JsxText(text) = ast.jsx_child_data(child) {
                    let mut chunks =
                        JsxTextChunks::new(ast.get_utf8(text.value(ast)), text.span(ast));
                    prepared_text.extend(chunks.by_ref());
                    stream.opaque_text_edges |= chunks.preserves_whitespace;
                }
            }
        }
        let mut prepared_text = prepared_text.into_iter().peekable();
        let mut previous_ignore = false;
        writer.fill_with_empty_line_policy(|writer| {
            for (index, id) in children.iter().enumerate() {
                let child = ast.get_node_in_sub_range(id);
                let data = ast.jsx_child_data(child);
                let expression = match data {
                    JsxChildData::JsxExpressionContainer(container) => {
                        self.prepare_jsx_child_expression(container)
                    }
                    _ => None,
                };
                // A sole template owns wrapping through its interpolations.
                stream.layout.template_only = children.len() == 1
                    && expression.as_ref().is_some_and(|expression| {
                        matches!(expression.kind, JsxChildExpressionKind::Template)
                    });
                if let Some(JsxChildExpression {
                    kind: JsxChildExpressionKind::Space,
                    ..
                }) = expression.as_ref()
                {
                    previous_ignore = false;
                    if matches!(stream.pending, Some((JsxSeparator::Newline { .. }, _))) {
                        stream.pending = None;
                    }
                    let touches_text_space = stream
                        .previous
                        .as_ref()
                        .is_some_and(|(edge, ..)| edge.ends_with_space())
                        || prepared_text.peek().is_some_and(|(chunk, source)| {
                            source.start == child.span(ast).end
                                && matches!(
                                    chunk,
                                    JsxTextChunk::Word {
                                        starts_with_space: true,
                                        ..
                                    }
                                )
                        });
                    if touches_text_space {
                        stream.space_literal(child.span(ast), self, writer);
                    } else {
                        stream.separator(JsxSeparator::Space, child.span(ast), self, writer);
                    }
                    continue;
                }
                if let JsxChildData::JsxText(text) = data {
                    let span = text.span(ast);
                    let raw = ast.get_utf8(text.value(ast));
                    // A trailing same-line space separates this text run from the next tag.
                    let before_self_closing = children
                        .get_node(ast, index + 1)
                        .and_then(|next| next.as_jsx_element(ast))
                        .is_some_and(|element| element.opening_element(ast).self_closing(ast))
                        && !jsx_text_has_trailing_inline_space(raw);
                    let meaningful = if !prepare_text {
                        let chunks = JsxTextChunks::new(raw, span);
                        stream.text(chunks, span, before_self_closing, self, writer)
                    } else {
                        let chunks = std::iter::from_fn(|| {
                            prepared_text.next_if(|(_, source)| source.end <= span.end)
                        });
                        stream.text(chunks, span, before_self_closing, self, writer)
                    };
                    // Ignore follows the original sibling, not its canonical spelling.
                    if meaningful {
                        previous_ignore = false;
                    }
                    continue;
                }
                let self_closing = match data {
                    JsxChildData::JsxElement(element) => {
                        stream.layout.contains_tag = true;
                        element.opening_element(ast).self_closing(ast)
                    }
                    JsxChildData::JsxFragment(_) => {
                        stream.layout.contains_tag = true;
                        false
                    }
                    JsxChildData::JsxExpressionContainer(_) => {
                        stream.layout.multiple_expressions |= stream.seen_expression;
                        stream.seen_expression = true;
                        false
                    }
                    _ => false,
                };
                let nested_jsx = matches!(
                    data,
                    JsxChildData::JsxElement(_) | JsxChildData::JsxFragment(_)
                ) && !self_closing;
                let edge = JsxContentEdge::NonText {
                    self_closing,
                    nested_jsx,
                };
                let source = child.span(ast);
                stream.boundary(edge, source, self, writer);
                let ignored = previous_ignore
                    && matches!(
                        data,
                        JsxChildData::JsxElement(_) | JsxChildData::JsxFragment(_)
                    );
                let next_ignore = if self.has_suppression {
                    match data {
                        JsxChildData::JsxExpressionContainer(container) => {
                            matches!(
                                ast.jsx_expression_data(container.expression(ast)),
                                JsxExpressionData::JsxEmptyExpression(_)
                            ) && self.source_content_mode(container.span(ast))
                                == ContentMode::Verbatim
                        }
                        _ => false,
                    }
                } else {
                    false
                };
                let (entry, result) = writer.fill_entry_with_handle(|writer| {
                    if ignored {
                        return self.format_verbatim_with_comments(
                            source,
                            self.source_comments_in_range(source),
                            writer,
                        );
                    }
                    match data {
                        JsxChildData::JsxText(_) => {
                            unreachable!("text siblings are consumed before child dispatch")
                        }
                        JsxChildData::JsxExpressionContainer(container) => {
                            if let Some(expression) = expression {
                                self.format_jsx_braced_expression_prepared(
                                    expression.original,
                                    container.span(ast),
                                    false,
                                    JsxBraceRole::Child,
                                    expression.content,
                                    writer,
                                )
                            } else {
                                self.format_jsx_container(container, JsxBraceRole::Child, writer)
                            }
                        }
                        JsxChildData::JsxSpreadChild(spread) => self.format_jsx_braced_expression(
                            spread.expression(ast),
                            spread.span(ast),
                            true,
                            JsxBraceRole::Child,
                            writer,
                        ),
                        JsxChildData::JsxElement(element) => {
                            self.format_jsx_element(element, writer)
                        }
                        JsxChildData::JsxFragment(fragment) => {
                            self.format_jsx_fragment(fragment, writer)
                        }
                    }
                });
                result?;
                previous_ignore = next_ignore;
                stream.after(edge, source, entry);
            }
            let collapse_empty_lines = stream.has_empty_line && stream.contains_text;
            Ok((stream.finish(self, writer), collapse_empty_lines))
        })
    }

    fn prepare_jsx_child_expression(
        &self,
        container: JsxExpressionContainer,
    ) -> Option<JsxChildExpression> {
        let JsxExpressionData::Expr(original) =
            self.ast.jsx_expression_data(container.expression(self.ast))
        else {
            return None;
        };
        let data = self.ast.expr_data(original);
        let content = matches!(data, ExprData::ParenthesizedExpression(_))
            .then(|| self.expression_content(original));
        let printed = content.as_ref().map_or(data, |content| content.data);
        let kind = match printed {
            ExprData::TemplateLiteral(_) | ExprData::TaggedTemplateExpression(_) => {
                JsxChildExpressionKind::Template
            }
            ExprData::StringLiteral(literal)
                if self.ast.get_wtf8(literal.value(self.ast)).as_str() == Some(" ")
                    && self
                        .source_comments_in_range(container.span(self.ast))
                        .is_empty()
                    && !matches!(
                        self.line_constraint(
                            container.span(self.ast).start,
                            container.span(self.ast).end,
                        ),
                        LineConstraint::NewLine(_)
                    ) =>
            {
                JsxChildExpressionKind::Space
            }
            _ => JsxChildExpressionKind::Expression,
        };
        Some(JsxChildExpression {
            original,
            content,
            kind,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_statement_in;
    use swc_next_ecma_ast::Lang;

    fn check_child_comments(source: &str, check: impl Fn(&str)) {
        with_first_statement_in(source, Lang::Tsx, |formatter, _| {
            let ast = formatter.ast;
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let mut writer = Writer::new(formatter.allocator);
                f.format_program(&mut writer).unwrap();
                let out = writer.finish().print(formatter.options.into());
                for (i, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        out.matches(formatter.source(comment.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
                check(&out);
            }
        });
    }

    #[test]
    fn whitespace_expressions() {
        check_child_comments(
            "<Item>{/* first */ ' ' /* prettier-ignore */}</Item>;",
            |out| {
                assert!(out.contains('{'));
            },
        );

        check_child_comments("<Item>{' '}</Item>;", |out| assert!(!out.contains('{')));
    }

    #[test]
    fn ignored_siblings() {
        check_child_comments(
            "<Box>{/* prettier-ignore */}<Item   x = {/* guarded */ value} /></Box>;",
            |out| {
                assert!(out.contains("<Item   x = "));
            },
        );
    }
}
