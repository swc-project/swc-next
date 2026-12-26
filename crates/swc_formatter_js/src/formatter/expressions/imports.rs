//! Shared import source/options slots retain their real expressions and delimiters.

use swc_next_ecma_ast::{
    Comment, Expr, ExprData, GetSpan, ImportExpression, ImportPhase, ObjectExpression, Span,
};

use super::arguments::TemplateArgumentLayout;
use super::arrows::ArrowLayout;
use super::parentheses::ExpressionContent;
use super::{ExpressionContext, ExpressionPosition, Formatter, RecordedCollection};
use crate::formatter::comments::{CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::lists::{FollowingItem, ItemBoundary, ListLayout};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
    document::{FlatFragment, Fragment, Writer, WriterExt},
};

pub(in crate::formatter) struct ImportArguments {
    pub(in crate::formatter) source: Expr,
    pub(in crate::formatter) options: Option<Expr>,
    pub(in crate::formatter) keyword_end: u32,
    pub(in crate::formatter) modifier: Option<ImportModifier>,
    pub(in crate::formatter) closing: u32,
    pub(in crate::formatter) last_mode: ContentMode,
}

pub(in crate::formatter) enum ImportModifier {
    Phase(ImportPhase),
    Sync,
}

struct ImportListLayout {
    content: Span,
    source_mode: ContentMode,
    trailing_comma: bool,
}

/// The full source prefix determines suppression even after its comments are claimed.
struct ImportOpening<'ast> {
    token: u32,
    prefix: &'ast [Comment],
}

struct ImportSlot {
    expression: Expr,
    span: Span,
    content: ExpressionContent,
    content_start: u32,
}

enum RecordedImportOptions<'a> {
    Ordinary(Fragment<'a>),
    Selected(RecordedCollection<'a>),
}

fn flat_import_fragment(fragment: Fragment<'_>) -> Option<FlatFragment<'_>> {
    if fragment.preferred_breaks() {
        return None;
    }
    fragment.try_flat()
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    fn import_opening(&self, keyword_end: u32, source: Span) -> Option<ImportOpening<'ast>> {
        let gap = Span::new(keyword_end, source.start);
        let (token, comments) = self.source_delimiter(gap, b'(')?;
        let prefix = &comments[..comments.partition_point(|comment| comment.span.end <= token)];
        Some(ImportOpening { token, prefix })
    }

    pub(super) fn format_import_expression(
        &mut self,
        node: ImportExpression,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let keyword_end = span.start + 6;
        let source = node.source(ast);
        let options = node.options(ast);
        let modifier = if node.sync(ast) {
            Some(ImportModifier::Sync)
        } else {
            node.phase(ast).map(ImportModifier::Phase)
        };
        writer.text("import");
        self.format_import_arguments(
            ImportArguments {
                source,
                options,
                keyword_end,
                modifier,
                closing: span.end - 1,
                last_mode: ContentMode::Formatted,
            },
            writer,
        )?;
        Ok(None)
    }

    fn format_import_prefix(
        &mut self,
        keyword_end: u32,
        modifier: Option<ImportModifier>,
        opening: ImportOpening<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let modifier = modifier.map(|modifier| match modifier {
            ImportModifier::Sync => "sync",
            ImportModifier::Phase(ImportPhase::Source) => "source",
            ImportModifier::Phase(ImportPhase::Defer) => "defer",
        });
        if opening.prefix.is_empty() {
            if let Some(name) = modifier {
                writer.text(".");
                writer.text(name);
            }
            return Ok(());
        }
        let start = if let Some(name) = modifier {
            let gap = Span::new(keyword_end, opening.token);
            let dot = self
                .find_token(gap, opening.prefix, ".")
                .ok_or_else(|| FormatError::unsupported("import phase dot boundary", None, gap))?;
            let phase = Span::new(dot + 1, opening.token);
            let start = self
                .find_token(phase, opening.prefix, name)
                .ok_or_else(|| {
                    FormatError::unsupported("import phase keyword boundary", None, phase)
                })?;
            self.format_call_gap(Span::new(keyword_end, dot), false, writer)?;
            writer.text(".");
            self.format_call_gap(Span::new(dot + 1, start), false, writer)?;
            writer.text(name);
            start + name.len() as u32
        } else {
            keyword_end
        };
        self.format_call_gap(Span::new(start, opening.token), false, writer)?;
        Ok(())
    }

    pub(in crate::formatter) fn format_import_arguments(
        &mut self,
        arguments: ImportArguments,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ImportArguments {
            source,
            options,
            keyword_end,
            modifier,
            closing,
            last_mode,
        } = arguments;
        let opening = self
            .import_opening(keyword_end, source.span(self.ast))
            .ok_or_else(|| self.unsupported("import opening boundary", source))?;
        let content = Span::new(opening.token + 1, closing);
        let source_mode = self.content_mode(opening.prefix);
        // Dynamic imports omit trailing commas for compatibility with older engines.
        let trailing_comma = matches!(modifier, Some(ImportModifier::Sync))
            && self.options.trailing_commas == TrailingCommas::All;
        self.format_import_prefix(keyword_end, modifier, opening, writer)?;
        let source = self.prepare_import_slot(source);
        let options = options.map(|expression| self.prepare_import_slot(expression));
        let source_span = source.span;
        let expand = options
            .as_ref()
            .is_some_and(|option| self.next_line_is_empty(source_span.end, option.span.start));
        let selected = options.as_ref().and_then(|option| {
            let ExprData::ObjectExpression(object) = option.content.data else {
                return None;
            };
            if option.expression != option.content.expression
                || matches!(source.content.data, ExprData::ObjectExpression(_))
                || expand
                || last_mode == ContentMode::Verbatim
            {
                return None;
            }
            if object.properties(self.ast).is_empty()
                && self
                    .comments
                    .in_range(Span::new(option.span.start + 1, option.span.end - 1))
                    .is_empty()
            {
                return None;
            }
            Some(object)
        });
        let options = match (selected, options) {
            (Some(object), Some(option)) => {
                return self.format_selected_import_arguments(
                    source,
                    option,
                    object,
                    ImportListLayout {
                        content,
                        source_mode,
                        trailing_comma,
                    },
                    writer,
                );
            }
            (_, options) => options,
        };
        let hugged = options.is_none()
            && (matches!(source.content.data, ExprData::StringLiteral(_))
                && self.comments.in_range(content).is_empty()
                || self.template_argument_layout(source.expression, content)
                    == TemplateArgumentLayout::Multiline);
        writer.group(!hugged && expand, |writer| {
            writer.text("(");
            let write_items = |writer: &mut Writer<'ast>| {
                if !hugged {
                    self.write_list_opening(Span::new(content.start, source.span.start), writer);
                }
                let mut expressions = [Some(source), options].into_iter().flatten().peekable();
                let mut previous: Option<ItemBoundary> = None;
                while let Some(expression) = expressions.next() {
                    let item_span = expression.span;
                    let end = previous.map_or(content.start, |boundary| boundary.end);
                    if let Some(boundary) = previous {
                        ListLayout::Lines.separator(boundary.separator, writer);
                    }
                    let following = expressions
                        .peek()
                        .map_or(FollowingItem::End, |next| FollowingItem::Node(next.span));
                    let mut item = self.prepare_call_argument_item(
                        item_span,
                        following,
                        Span::new(end, content.end),
                        !hugged && trailing_comma,
                        previous.as_ref(),
                        writer,
                    )?;
                    if let Some(previous) = previous {
                        item.set_leading_mode(previous.following_mode);
                    } else if source_mode == ContentMode::Verbatim {
                        item.set_leading_mode(source_mode);
                    }
                    if expressions.peek().is_none() && last_mode == ContentMode::Verbatim {
                        item.set_leading_mode(last_mode);
                    }
                    let tail = self.format_import_slot(expression, item.mode, writer)?;
                    previous = Some(self.finish_delimited_item(item, tail, writer)?);
                }
                let end = previous.map_or(content.start, |boundary| boundary.end);
                self.format_argument_dangling(Span::new(end, content.end), writer)?;
                Ok::<_, FormatError>(())
            };
            if hugged {
                write_items(writer)?;
            } else {
                writer.indent(write_items)?;
                writer.soft_line();
            }
            writer.text(")");
            Ok(())
        })
    }

    fn prepare_import_slot(&self, expression: Expr) -> ImportSlot {
        let content = self.expression_content(expression);
        let content_start = content.expression.span(self.ast).start;
        ImportSlot {
            expression,
            span: expression.span(self.ast),
            content,
            content_start,
        }
    }

    fn format_import_slot(
        &mut self,
        slot: ImportSlot,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_expression_with_leading_comments(
            slot.expression,
            slot.content,
            NodeHead {
                comments: &[],
                content_start: slot.content_start,
                layout: CommentRunLayout::Source,
                gap_end: None,
            },
            ExpressionContext::at(ExpressionPosition::Nested)
                .with_content_mode(mode)
                .with_arrow_layout(ArrowLayout::Argument),
            writer,
        )
    }

    fn format_selected_import_arguments(
        &mut self,
        source: ImportSlot,
        options: ImportSlot,
        object: ObjectExpression,
        layout: ImportListLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ImportListLayout {
            content,
            source_mode,
            trailing_comma,
        } = layout;
        let (prefix, item) = writer.record_with_value(|writer| {
            self.write_list_opening(Span::new(content.start, source.span.start), writer);
            let mut item = self.prepare_call_argument_item(
                source.span,
                FollowingItem::Node(options.span),
                content,
                false,
                None,
                writer,
            )?;
            if source_mode == ContentMode::Verbatim {
                item.set_leading_mode(source_mode);
            }
            let tail = self.format_import_slot(source, item.mode, writer)?;
            let boundary = self.finish_delimited_item(item, tail, writer)?;
            ListLayout::Lines.separator(boundary.separator, writer);
            let mut item = self.prepare_call_argument_item(
                options.span,
                FollowingItem::End,
                Span::new(boundary.end, content.end),
                trailing_comma,
                Some(&boundary),
                writer,
            )?;
            item.set_leading_mode(boundary.following_mode);
            Ok::<_, FormatError>(item)
        })?;
        let (value, tail) = if item.mode == ContentMode::Formatted
            && !self.argument_has_boundary_comments(&item)
        {
            (
                RecordedImportOptions::Selected(self.record_object(object, writer)?),
                None,
            )
        } else {
            let (value, tail) = writer
                .record_with_value(|writer| self.format_import_slot(options, item.mode, writer))?;
            (RecordedImportOptions::Ordinary(value), tail)
        };
        let (suffix, ()) = writer.record_with_value(|writer| {
            let boundary =
                writer.indent(|writer| self.finish_delimited_item(item, tail, writer))?;
            self.format_argument_dangling(Span::new(boundary.end, content.end), writer)?;
            writer.soft_line();
            Ok::<_, FormatError>(())
        })?;
        let normal = match value {
            RecordedImportOptions::Ordinary(value) => value,
            RecordedImportOptions::Selected(object) => object.normal,
        };
        let fallback = writer.indented_delimited_fragment("(", prefix, normal, suffix, ")");
        if let RecordedImportOptions::Selected(object) = value
            && let Some(prefix) = flat_import_fragment(prefix)
            && let Some(suffix) = flat_import_fragment(suffix)
        {
            // Import options own their surrounding expansion independently of
            // the conditional group's candidate-local break requests.
            if object.normal.preferred_breaks() {
                writer.break_parent();
            }
            let grouped = writer.flat_delimited_fragment("(", prefix, object.normal, suffix, ")");
            if let Some(forced) = object.forced {
                let expanded = writer.flat_delimited_fragment("(", prefix, forced, suffix, ")");
                writer.write_alternatives(&[grouped, expanded], fallback);
            } else {
                writer.write_alternatives(&[grouped], fallback);
            }
        } else {
            writer.write_fragment(fallback);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_expression;

    fn check(source: &str, argument: &str) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let keyword = source.find("import").unwrap() as u32;
            let start = source.find(argument).unwrap() as u32;
            let span = Span::new(start, start + argument.len() as u32);
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let opening = f.import_opening(keyword + 6, span).unwrap();
                assert_eq!(opening.token, source.rfind('(').unwrap() as u32);
                assert_eq!(opening.prefix, &comments[..1]);
                let mut writer = Writer::new(f.allocator);
                f.format_expression(
                    expression,
                    ExpressionContext::at(ExpressionPosition::Nested),
                    &mut writer,
                )
                .unwrap();
                let output = writer.finish().print(Default::default());
                assert!(output.contains(argument));
                for (index, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        output.matches(f.source(comment.span)).count(),
                        usize::from(index >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn import_opening_comments() {
        check("import /* ( */ (/* prettier-ignore */ a  .  b);", "a  .  b");

        check("x as import /* prettier-ignore */ ('p').T;", "'p'");
    }
}
