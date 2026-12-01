//! Constructor parameter properties retain their modifier and binding boundaries.

use swc_next_ecma_ast::{Comment, GetSpan, Span, TsParameterProperty};

use super::{CallableParameter, Formatter, ParameterConsumer, PreparedParameterItem};
use crate::formatter::comments::{CommentBoundary, ExpressionTail};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::TypeGap;
use crate::{
    FormatError,
    document::{Fragment, Writer},
};

#[derive(Clone, Copy)]
enum ParameterModifierKind {
    Accessibility(&'static str),
    Override,
    Readonly,
}

impl ParameterModifierKind {
    fn keyword(self) -> &'static str {
        match self {
            Self::Accessibility(keyword) => keyword,
            Self::Override => "override",
            Self::Readonly => "readonly",
        }
    }

    fn canonical_index(self) -> usize {
        match self {
            Self::Accessibility(_) => 0,
            Self::Override => 1,
            Self::Readonly => 2,
        }
    }
}

struct ParameterModifier<'ast> {
    kind: ParameterModifierKind,
    after: CommentBoundary<'ast>,
}

enum ParameterModifierGap<'ast> {
    Space,
    Layout(Fragment<'ast>),
}

struct ParameterPropertyPrefix<'ast> {
    leading: CommentBoundary<'ast>,
    modifiers: [Option<ParameterModifier<'ast>>; 3],
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn prepare_constructor_parameter_item(
        &self,
        property: TsParameterProperty,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        let parameter = property.parameter(self.ast);
        self.prepare_parameter_item(
            CallableParameter::Formal(parameter),
            parameter.type_annotation(self.ast),
            parameter.optional(self.ast),
            ParameterConsumer::ConstructorProperty(property),
        )
    }

    pub(super) fn format_constructor_parameter_property(
        &mut self,
        property: TsParameterProperty,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_verbatim(property.span(self.ast), writer)?;
            return Ok(None);
        }
        let prepared = self.prepare_constructor_parameter_item(property)?;
        if prepared.is_source() {
            return self.format_prepared_parameter_item(prepared, writer);
        }
        let start = property.span(self.ast).start;
        writer.group(false, |writer| {
            self.format_parameter_property_core(property, start, prepared, writer)
        })
    }

    pub(super) fn format_parameter_property_core(
        &mut self,
        property: TsParameterProperty,
        start: u32,
        prepared: PreparedParameterItem<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let modifiers = Span::new(start, property.parameter(self.ast).span(self.ast).start);
        let comments = self.source_comments_in_range(modifiers);
        if self.content_mode(comments) == ContentMode::Verbatim {
            self.format_remaining_verbatim(Span::new(start, property.span(self.ast).end), writer)?;
            return Ok(None);
        }
        let prefix = self.prepare_parameter_property_prefix(property, modifiers, comments)?;
        self.format_parameter_property_prefix(prefix, writer)?;
        self.format_prepared_parameter_item(prepared, writer)
    }

    fn format_parameter_property_prefix(
        &mut self,
        prefix: ParameterPropertyPrefix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_gap(
            TypeGap::Formatted(prefix.leading),
            FlatSeparator::Empty,
            writer,
        )?;
        let mut modifiers = std::array::from_fn::<_, 3, _>(|_| None);
        // Claim each source boundary once before replaying the AST's modifier order.
        for modifier in prefix.modifiers.into_iter().flatten() {
            let after = if modifier.after.is_empty() && !modifier.after.gap().requires_line() {
                ParameterModifierGap::Space
            } else {
                let (fragment, ()) = writer.record_with_value(|writer| {
                    self.format_type_gap(
                        TypeGap::Formatted(modifier.after),
                        FlatSeparator::Space,
                        writer,
                    )
                })?;
                ParameterModifierGap::Layout(fragment)
            };
            modifiers[modifier.kind.canonical_index()] = Some((modifier.kind, after));
        }
        for (kind, after) in modifiers.into_iter().flatten() {
            writer.text(kind.keyword());
            match after {
                ParameterModifierGap::Space => writer.space(),
                ParameterModifierGap::Layout(fragment) => writer.write_fragment(fragment),
            }
        }
        Ok(())
    }

    fn prepare_parameter_property_prefix(
        &self,
        property: TsParameterProperty,
        span: Span,
        mut comments: &'ast [Comment],
    ) -> Result<ParameterPropertyPrefix<'ast>, FormatError> {
        let ast = self.ast;
        let accessibility = match property.accessibility(ast) {
            swc_next_ecma_ast::Accessibility::None => None,
            swc_next_ecma_ast::Accessibility::Public => Some("public"),
            swc_next_ecma_ast::Accessibility::Protected => Some("protected"),
            swc_next_ecma_ast::Accessibility::Private => Some("private"),
        };
        let kinds = [
            accessibility.map(ParameterModifierKind::Accessibility),
            property
                .r#override(ast)
                .then_some(ParameterModifierKind::Override),
            property
                .readonly(ast)
                .then_some(ParameterModifierKind::Readonly),
        ];
        let mut tokens = [None; 3];
        for (slot, kind) in tokens.iter_mut().zip(kinds) {
            let Some(kind) = kind else {
                continue;
            };
            let keyword = kind.keyword();
            let position = self.find_token(span, comments, keyword).ok_or_else(|| {
                self.unsupported("constructor parameter modifier boundary", property)
            })?;
            *slot = Some((position, kind));
        }
        tokens.sort_unstable_by_key(|token| token.map(|(position, _)| position));
        let mut tokens = tokens.into_iter().flatten().peekable();
        let leading_end = tokens.peek().map_or(span.end, |(position, _)| *position);
        let split = comments.partition_point(|comment| comment.span.end <= leading_end);
        let (leading, following) = comments.split_at(split);
        let leading = self.prepare_comment_boundary(leading, span.start, leading_end);
        comments = following;
        let mut modifiers = std::array::from_fn(|_| None);
        for modifier in &mut modifiers {
            let Some((position, kind)) = tokens.next() else {
                break;
            };
            let end = position + kind.keyword().len() as u32;
            let next = tokens.peek().map_or(span.end, |(position, _)| *position);
            let split = comments.partition_point(|comment| comment.span.end <= next);
            let (after, following) = comments.split_at(split);
            *modifier = Some(ParameterModifier {
                kind,
                after: self.prepare_comment_boundary(after, end, next),
            });
            comments = following;
        }
        Ok(ParameterPropertyPrefix { leading, modifiers })
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::test_support::assert_output_after_claims;

    #[test]
    fn modifier_comments() {
        let ignored = "class C { constructor(public /* same */ /* prettier-ignore */ readonly /* same */ value  :  string) {} }";
        assert_output_after_claims(ignored, "value  :  string");

        let ordinary = "class C { constructor(public /* prettier-ignore reason */ readonly value  :  string) {} }";
        assert_output_after_claims(ordinary, "value: string");
    }
}
