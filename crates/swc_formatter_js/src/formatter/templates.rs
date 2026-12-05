//! Borrowed template text and physical quasi/slot delimiter geometry.

use swc_next_ecma_ast::{
    AstNode, Comment, GetSpan, Span, SubRange, TemplateElement, TemplateLiteral,
};

use super::Formatter;
use super::comments::{CommentGap, CommentRunLayout, HeadGapPlacement};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::suppression::ContentMode;
use crate::{
    FormatError,
    document::{Fragment, Writer, record},
};

struct TemplateQuasi<'ast> {
    span: Span,
    raw: &'ast str,
    tail: bool,
}

impl TemplateQuasi<'_> {
    fn indentation(&self, previous: usize, tab_width: usize) -> usize {
        // Match Prettier's LF-only indentation boundaries. The parser already
        // normalizes CR/CRLF; LS/PS remain literal text.
        let Some((_, line)) = self.raw.rsplit_once('\n') else {
            return previous;
        };
        let mut width = 0;
        for byte in line.bytes() {
            match byte {
                b' ' => width += 1,
                b'\t' => width += tab_width - width % tab_width,
                _ => break,
            }
        }
        width
    }
}

/// The actual interpolation interior, independent of normalized raw byte length.
#[derive(Clone, Copy)]
pub(super) struct TemplateSlot {
    pub(super) content: Span,
    pub(super) interior: Span,
    source_newline: bool,
}

/// The child or its interpolation boundaries own finite-width layout.
#[derive(Clone, Copy)]
pub(super) enum TemplateSlotLayout {
    Child,
    Boundaries(ContentMode),
}

impl TemplateSlotLayout {
    fn with_boundaries(self) -> Self {
        match self {
            Self::Child => Self::Boundaries(ContentMode::Formatted),
            Self::Boundaries(_) => self,
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    /// Both kinds of interpolation own their source gaps even after another owner
    /// claims a prefix. Emission consumes only the pending portion of each gap.
    pub(super) fn template_slot_comments(
        &self,
        slot: TemplateSlot,
    ) -> (&'ast [Comment], &'ast [Comment]) {
        if slot.interior == slot.content {
            return (&[], &[]);
        }
        (
            self.source_comments_in_range(Span::new(slot.interior.start, slot.content.start)),
            self.source_comments_in_range(Span::new(slot.content.end, slot.interior.end)),
        )
    }

    pub(super) fn template_slot_head_layout(
        &self,
        comments: &[Comment],
        next: u32,
    ) -> CommentRunLayout {
        let placement = if comments
            .first()
            .is_some_and(|comment| self.layout_position_starts_line(comment.span.start))
        {
            HeadGapPlacement::OwnLine
        } else {
            HeadGapPlacement::Inline
        };
        CommentRunLayout::SourceLeading { next, placement }
    }

    /// Template Raw Value comes from the AST. Delimiter offsets come from source spans.
    pub(super) fn template_element_raw(&self, node: TemplateElement) -> &'ast str {
        self.ast.get_utf8(node.raw(self.ast))
    }

    pub(super) fn template_raw_parts(
        &self,
        template: TemplateLiteral,
    ) -> impl Iterator<Item = &'ast str> {
        template
            .quasis(self.ast)
            .iter()
            .map(|id| self.template_element_raw(self.ast.get_node_in_sub_range(id)))
    }

    pub(super) fn single_template_raw(&self, template: TemplateLiteral) -> Option<&'ast str> {
        if !template.expressions(self.ast).is_empty() {
            return None;
        }
        self.single_template_element(template.quasis(self.ast))
            .map(|element| self.template_element_raw(element))
    }

    fn single_template_element(
        &self,
        quasis: SubRange<TemplateElement>,
    ) -> Option<TemplateElement> {
        let id = quasis.first().filter(|_| quasis.len() == 1)?;
        Some(self.ast.get_node_in_sub_range(id))
    }

    fn template_quasi(&self, node: TemplateElement) -> TemplateQuasi<'ast> {
        TemplateQuasi {
            span: node.span(self.ast),
            raw: self.template_element_raw(node),
            tail: node.tail(self.ast),
        }
    }

    fn template_token(&self, span: Span, token: &str) -> bool {
        self.ast
            .source()
            .get(span.start as usize..span.end as usize)
            == Some(token)
    }

    fn template_slot_between(
        &self,
        template: Span,
        preceding: &TemplateQuasi<'_>,
        following: &TemplateQuasi<'_>,
        content: Span,
    ) -> Result<TemplateSlot, FormatError> {
        if following.span.end >= template.end
            || following.span.start > following.span.end
            || preceding.span.start > preceding.span.end
            || preceding.tail
            || preceding.span.end > content.start
            || content.start > content.end
            || content.end >= following.span.start
            || !self.template_token(Span::new(preceding.span.end, preceding.span.end + 2), "${")
            || !self.template_token(
                Span::new(following.span.start - 1, following.span.start),
                "}",
            )
            || preceding.span.end + 2 > content.start
        {
            return Err(FormatError::unsupported(
                "template slot geometry",
                None,
                template,
            ));
        }
        let interior = Span::new(preceding.span.end + 2, following.span.start - 1);
        Ok(TemplateSlot {
            content,
            interior,
            source_newline: self.source(interior).contains(['\r', '\n']),
        })
    }

    /// Complete child and comment scopes once. A newline in the source or in a
    /// resolved nested guest lets the child use its finite-width layout.
    pub(super) fn format_template_slot(
        &mut self,
        slot: TemplateSlot,
        opening: LineConstraint,
        closing: CommentGap,
        layout: TemplateSlotLayout,
        writer: &mut Writer<'ast>,
        format: impl FnOnce(
            &mut Self,
            TemplateSlotLayout,
            &mut Writer<'ast>,
        ) -> Result<CommentGap, FormatError>,
    ) -> Result<(), FormatError> {
        if matches!(opening, LineConstraint::NewLine(_)) || closing.requires_line() {
            let layout = layout.with_boundaries();
            return Self::write_template_slot(layout, opening, writer, |writer| {
                format(self, layout, writer)
            });
        }
        let source_newline = slot.source_newline;
        if source_newline
            && matches!(
                layout,
                TemplateSlotLayout::Boundaries(ContentMode::Verbatim)
            )
        {
            return Self::write_template_slot(layout, opening, writer, |writer| {
                format(self, layout, writer)
            });
        }
        let (content, closing) = writer.record_with_value(|writer| format(self, layout, writer))?;
        let layout = if closing.requires_line() {
            // A child can release comments from an interior pair. The slot's
            // actual closing delimiter owns that line even without an outer run.
            layout.with_boundaries()
        } else {
            layout
        };
        let multiline = |writer: &mut Writer<'ast>| {
            Self::write_template_slot(layout, opening, writer, |writer| {
                writer.write_fragment(content);
                Ok(closing)
            })
        };
        if !closing.requires_line() && !source_newline {
            if content.has_labels() {
                // A nested guest can introduce a line after this JS expression is built.
                // Keep the ordinary JS fallback in the label until the host has its Docs.
                let (multiline, ()) = writer.record_with_value(multiline)?;
                let id = self
                    .template_records()
                    .register_interpolation(content, multiline);
                writer.label(id, |w| {
                    if !write_inline_slot(w, content) {
                        w.write_fragment(multiline);
                    }
                });
                return Ok(());
            }
            if write_inline_slot(writer, content) {
                return Ok(());
            }
        }
        multiline(writer)
    }

    fn write_template_slot(
        layout: TemplateSlotLayout,
        opening: LineConstraint,
        writer: &mut Writer<'ast>,
        format: impl FnOnce(&mut Writer<'ast>) -> Result<CommentGap, FormatError>,
    ) -> Result<(), FormatError> {
        writer.group(false, |writer| match layout {
            TemplateSlotLayout::Child => format(writer).map(|_| ()),
            TemplateSlotLayout::Boundaries(_) => {
                let closing = writer.indent(|writer| {
                    opening.write_breakable(writer, FlatSeparator::Empty);
                    format(writer)
                })?;
                closing
                    .constraint()
                    .write_breakable(writer, FlatSeparator::Empty);
                Ok(())
            }
        })
    }

    pub(super) fn format_zero_slot_template(
        &mut self,
        template: TemplateLiteral,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if !template.expressions(self.ast).is_empty() {
            return Err(self.unsupported("template literal expression slots", template));
        }
        writer.text("`");
        self.format_template_without_slots(
            template.span(self.ast),
            template.quasis(self.ast),
            writer,
        )?;
        writer.text("`");
        Ok(())
    }

    fn format_template_without_slots(
        &self,
        span: Span,
        quasis: SubRange<TemplateElement>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let Some(element) = self.single_template_element(quasis) else {
            return Err(FormatError::unsupported("template quasi count", None, span));
        };
        let quasi = self.template_quasi(element);
        if quasi.span.start > quasi.span.end
            || !quasi.tail
            || span.start >= span.end
            || quasi.span.start != span.start + 1
            || quasi.span.end != span.end - 1
            || !self.template_token(Span::new(span.start, quasi.span.start), "`")
            || !self.template_token(Span::new(quasi.span.end, span.end), "`")
        {
            return Err(FormatError::unsupported(
                "template quasi geometry",
                None,
                span,
            ));
        }
        writer.literal_text(quasi.raw);
        Ok(())
    }

    pub(super) fn format_template_body<S>(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement>,
        slots: SubRange<S>,
        mut embedded_holes: Option<&mut Vec<Fragment<'ast>>>,
        mut format_slot: impl FnMut(
            &mut Self,
            S,
            TemplateSlot,
            &mut Writer<'ast>,
        ) -> Result<(), FormatError>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError>
    where
        S: GetSpan + AstNode,
    {
        if slots.is_empty() {
            return self.format_template_without_slots(span, quasis, writer);
        }
        if quasis.len() != slots.len() + 1 {
            return Err(FormatError::unsupported("template quasi count", None, span));
        }
        let ast = self.ast;
        let mut quasis = quasis.iter().map(|id| ast.get_node_in_sub_range(id));
        let Some(first) = quasis.next() else {
            return Err(FormatError::unsupported("template quasi count", None, span));
        };
        let mut current = self.template_quasi(first);
        if span.end as usize > ast.source().len()
            || span.start >= span.end
            || current.span.start != span.start + 1
            || !self.template_token(Span::new(span.start, current.span.start), "`")
        {
            return Err(FormatError::unsupported(
                "template opening geometry",
                None,
                span,
            ));
        }
        writer.literal_text(current.raw);
        let tab_width = usize::from(self.options.indent_width.value().max(1));
        let mut indentation = 0;
        for slot in slots.iter().map(|id| ast.get_node_in_sub_range(id)) {
            let Some(next) = quasis.next() else {
                return Err(FormatError::unsupported("template quasi count", None, span));
            };
            let next = self.template_quasi(next);
            let geometry = self.template_slot_between(span, &current, &next, slot.span(ast))?;
            indentation = current.indentation(indentation, tab_width);
            let absolute = indentation > 0 || current.raw.ends_with('\n');
            let indent = absolute.then_some(indentation);
            let format = |writer: &mut Writer<'ast>| format_slot(self, slot, geometry, writer);
            if let Some(holes) = embedded_holes.as_deref_mut() {
                // Both views share the expression, its group IDs and its one comment claim.
                let (expression, ()) = writer.record_with_value(format)?;
                let hole = record(writer, |w| {
                    write_interpolation(w, None, |w| w.write_fragment(expression))
                });
                holes.push(hole);
                if indent.is_some() {
                    write_interpolation(writer, indent, |w| w.write_fragment(expression));
                } else {
                    writer.write_fragment(hole);
                }
            } else {
                write_interpolation(writer, indent, format)?;
            }
            writer.literal_text(next.raw);
            current = next;
        }
        if !current.tail
            || current.span.end != span.end - 1
            || !self.template_token(Span::new(current.span.end, span.end), "`")
        {
            return Err(FormatError::unsupported(
                "template closing geometry",
                None,
                span,
            ));
        }
        Ok(())
    }
}

fn write_inline_slot<'a>(writer: &mut Writer<'a>, content: Fragment<'a>) -> bool {
    if content.preferred_breaks() {
        return false;
    }
    if let Some(flat) = content.try_flat() {
        writer.write_flat_fragment(flat);
    } else if !content.has_intrinsic_lines() {
        // Local group bindings can prevent a flat view. The slot still owns its
        // child's optional lines and alternatives.
        writer.write_inline_fragment(content);
    } else {
        return false;
    }
    true
}

fn write_interpolation<'a, T>(
    writer: &mut Writer<'a>,
    source_indent: Option<usize>,
    write: impl FnOnce(&mut Writer<'a>) -> T,
) -> T {
    writer.text("${");
    let result = match source_indent {
        Some(width) => writer.absolute_indent(width, write),
        None => write(writer),
    };
    writer.line_suffix_boundary();
    writer.text("}");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_statement;

    fn check_slot_comments(source: &str, operand: &str) {
        with_first_statement(source, |formatter, _| {
            let ast = formatter.ast;
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let mut writer = Writer::new(formatter.allocator);
                f.format_program(&mut writer).unwrap();
                let output = writer.finish().print(formatter.options.into());
                assert!(output.contains(operand));
                for (index, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        output.matches(formatter.source(comment.span)).count(),
                        usize::from(index >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn interpolation_expression_comments() {
        check_slot_comments(
            "const q = `${/* first */ /* prettier-ignore */ call(  a ,b  ) /* last */}`;",
            "call(  a ,b  )",
        );

        check_slot_comments(
            "const q = `${/* first */ call(  a ,b  ) /* prettier-ignore */}`;",
            "call(  a ,b  )",
        );

        check_slot_comments(
            "const q = `${/* first */ call(  a ,b  ) /* last */}`;",
            "call(a, b)",
        );
    }

    #[test]
    fn interpolation_type_comments() {
        check_slot_comments(
            "type T = `${/* first */ /* prettier-ignore */ Box<  string  > /* last */}`;",
            "Box<  string  >",
        );

        check_slot_comments(
            "type T = `${/* first */ Box<  string  > /* prettier-ignore */}`;",
            "Box<  string  >",
        );

        check_slot_comments(
            "type T = `${/* first */ Box<  string  > /* last */}`;",
            "Box<string>",
        );
    }
}
