//! Property-name spelling is shared by member lookahead and emission.
//! Each syntax owner supplies its key grammar and its group's quote policy.

use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, ExprData, GetSpan, PropertyKey, PropertyKeyData, Span,
    StringLiteral,
};

use super::Formatter;
use super::comments::{CommentRunLayout, NodeHead};
use super::expressions::{
    ExpressionContext, ExpressionPosition, OperandIndent, targets::SimpleTarget,
};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::literals::StringContext;
use super::suppression::ContentMode;
use crate::{
    FormatError, QuoteProperties, QuoteStyle,
    document::{Fragment, Writer},
};

/// A whole key group resolves `consistent` once before formatting any member.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum PropertyKeyQuoting {
    AsNeeded,
    Preserve,
    Quote,
}

#[derive(Clone, Copy)]
pub(super) enum PropertyKeyContext {
    Ordinary,
    ObjectMethod,
    FunctionValueBinding,
    ClassField,
    ModuleAttribute,
    TypeProperty,
    TypeMethod,
    ClassMethod { preserve_constructor_spelling: bool },
}

struct PreparedComputedKey<'ast> {
    transparent: bool,
    indent_inner: bool,
    inner: Fragment<'ast>,
    opening: LineConstraint,
    closing: LineConstraint,
}

impl<'ast> PreparedComputedKey<'ast> {
    fn write(self, writer: &mut Writer<'ast>) {
        if !self.transparent {
            // Keep comment packets inside their delimiter scope so their source
            // attachment remains stable when the formatted key is parsed again.
            writer.group(false, |writer| {
                writer.text("[");
                writer.indent(|writer| {
                    self.opening.write_breakable(writer, FlatSeparator::Empty);
                    writer.write_fragment(self.inner);
                });
                self.closing.write_breakable(writer, FlatSeparator::Empty);
                writer.text("]");
            });
        } else {
            writer.text("[");
            self.opening.write(writer, FlatSeparator::Empty, |_| {});
            if self.indent_inner {
                writer.indent(|writer| writer.write_fragment(self.inner));
            } else {
                writer.write_fragment(self.inner);
            }
            self.closing.write(writer, FlatSeparator::Empty, |_| {});
            writer.text("]");
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_string_property_name(
        &self,
        literal: StringLiteral,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) {
        if let Some(content) = self.unquoted_string_key(literal, context, quoting) {
            writer.text(content);
        } else {
            self.format_string_literal(literal, StringContext::Expression, writer);
        }
    }

    pub(super) fn unquoted_string_key(
        &self,
        literal: StringLiteral,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
    ) -> Option<&'ast str> {
        if quoting != PropertyKeyQuoting::AsNeeded {
            return None;
        }
        self.unquoted_string_key_content(literal, context)
    }

    fn unquoted_string_key_content(
        &self,
        literal: StringLiteral,
        context: PropertyKeyContext,
    ) -> Option<&'ast str> {
        if matches!(context, PropertyKeyContext::FunctionValueBinding)
            || matches!(context, PropertyKeyContext::ClassField) && self.ast.lang().is_typescript()
            || self.property_key_quoting(
                PropertyKey::Expr(Expr::StringLiteral(literal)),
                false,
                context,
                PropertyKeyQuoting::AsNeeded,
            ) == PropertyKeyQuoting::Preserve
        {
            return None;
        }
        let content = self.string_literal_raw_content(literal);
        if matches!(context, PropertyKeyContext::TypeMethod) && content == "new" {
            return None;
        }
        (crate::formatter::es5_identifier::is_es5_identifier_name(content)
            || !matches!(context, PropertyKeyContext::ModuleAttribute)
                && !self.ast.lang().is_typescript()
                && numeric_property_name(content))
        .then_some(content)
    }

    pub(super) fn property_key_identifier(
        &self,
        key: PropertyKey,
        context: PropertyKeyContext,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
    ) -> Option<&'ast str> {
        match self.ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(identifier)
                if quoting != PropertyKeyQuoting::Quote || mode == ContentMode::Verbatim =>
            {
                Some(self.ast.get_utf8(identifier.name(self.ast)))
            }
            PropertyKeyData::Expr(expression) if mode == ContentMode::Formatted => {
                if let ExprData::StringLiteral(literal) = self.ast.expr_data(expression) {
                    self.unquoted_string_key(literal, context, quoting)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(super) fn unquoted_key_mode(
        &self,
        key: PropertyKey,
        computed: Option<Span>,
        context: PropertyKeyContext,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
    ) -> ContentMode {
        if computed.is_some() || mode == ContentMode::Formatted {
            return mode;
        }
        if let PropertyKeyData::Expr(expression) = self.ast.property_key_data(key)
            && let ExprData::StringLiteral(literal) = self.ast.expr_data(expression)
            && self
                .unquoted_string_key(literal, context, quoting)
                .is_some()
        {
            return ContentMode::Formatted;
        }
        mode
    }

    pub(super) fn property_group_quoting(
        &self,
        requires_quotes: impl FnOnce() -> bool,
    ) -> PropertyKeyQuoting {
        match self.options.quote_properties {
            QuoteProperties::AsNeeded => PropertyKeyQuoting::AsNeeded,
            QuoteProperties::Preserve => PropertyKeyQuoting::Preserve,
            QuoteProperties::Consistent if requires_quotes() => PropertyKeyQuoting::Quote,
            QuoteProperties::Consistent => PropertyKeyQuoting::AsNeeded,
        }
    }

    pub(super) fn property_key_requires_quotes(
        &self,
        key: PropertyKey,
        computed: bool,
        context: PropertyKeyContext,
    ) -> bool {
        !computed
            && matches!(self.ast.property_key_data(key), PropertyKeyData::Expr(expression)
                if matches!(self.ast.expr_data(expression), ExprData::StringLiteral(literal)
                    if self.unquoted_string_key_content(literal, context).is_none()))
    }

    pub(super) fn format_identifier_property_name(
        &self,
        name: &'ast str,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) {
        if quoting == PropertyKeyQuoting::Quote {
            let quote = match self.options.quote_style {
                QuoteStyle::Double => "\"",
                QuoteStyle::Single => "'",
            };
            writer.text(quote);
            writer.text(name);
            writer.text(quote);
        } else {
            writer.text(name);
        }
    }

    pub(super) fn property_key_quoting(
        &self,
        key: PropertyKey,
        computed: bool,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
    ) -> PropertyKeyQuoting {
        if !self.ast.lang().is_typescript()
            || computed
            || !matches!(
                context,
                PropertyKeyContext::ClassMethod {
                    preserve_constructor_spelling: true
                }
            )
        {
            return quoting;
        }
        let constructor = match self.ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(identifier) => {
                self.ast.get_utf8(identifier.name(self.ast)) == "constructor"
            }
            PropertyKeyData::Expr(expression) => {
                if let ExprData::StringLiteral(literal) = self.ast.expr_data(expression) {
                    self.string_literal_raw_content(literal) == "constructor"
                } else {
                    false
                }
            }
        };
        if constructor {
            PropertyKeyQuoting::Preserve
        } else {
            quoting
        }
    }

    pub(super) fn is_short_object_key(
        &self,
        key: PropertyKey,
        computed: bool,
        width: usize,
    ) -> bool {
        // Keep the default two-space cutoff for both property values and bindings.
        const MAX_SHORT_KEY_WIDTH: usize = 4;

        if width > MAX_SHORT_KEY_WIDTH {
            return false;
        }
        if !computed {
            return true;
        }

        // These expression printers can emit only text even though their
        // reference counterparts retain call, access, or delimiter scopes.
        let ast = self.ast;
        let PropertyKeyData::Expr(mut expression) = ast.property_key_data(key) else {
            return false;
        };
        loop {
            expression = match self.expression_data(expression) {
                ExprData::UnaryExpression(unary) => unary.argument(ast),
                ExprData::UpdateExpression(update) => {
                    SimpleTarget::new(ast, update.argument(ast)).expression()
                }
                ExprData::AwaitExpression(awaited) => awaited.argument(ast),
                ExprData::YieldExpression(yielded) => {
                    let Some(argument) = yielded.argument(ast) else {
                        return true;
                    };
                    argument
                }
                ExprData::TsNonNullExpression(assertion) => assertion.expression(ast),
                ExprData::TsAsExpression(assertion) => assertion.expression(ast),
                ExprData::TsSatisfiesExpression(assertion) => assertion.expression(ast),
                ExprData::TsTypeAssertion(assertion) => assertion.expression(ast),
                ExprData::TsInstantiationExpression(instantiation) => instantiation.expression(ast),
                ExprData::MemberExpression(_)
                | ExprData::CallExpression(_)
                | ExprData::ChainExpression(_)
                | ExprData::NewExpression(_)
                | ExprData::ImportExpression(_)
                | ExprData::TemplateLiteral(_)
                | ExprData::TaggedTemplateExpression(_)
                | ExprData::ArrayExpression(_)
                | ExprData::ObjectExpression(_)
                | ExprData::Function(_)
                | ExprData::ArrowFunctionExpression(_) => return false,
                _ => return true,
            };
        }
    }

    pub(super) fn format_property_key(
        &mut self,
        key: PropertyKey,
        computed: Option<Span>,
        mode: ContentMode,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match computed {
            Some(span) => self.format_computed_property_key(key, span, &[], mode, context, writer),
            None => self.format_static_property_key(key, mode, context, quoting, writer),
        }
    }

    pub(super) fn format_static_property_key(
        &mut self,
        key: PropertyKey,
        mode: ContentMode,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        if mode == ContentMode::Verbatim {
            return self.format_remaining_verbatim(key.span(ast), writer);
        }
        match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(identifier) => {
                self.format_identifier_property_name(
                    ast.get_utf8(identifier.name(ast)),
                    quoting,
                    writer,
                );
            }
            PropertyKeyData::Expr(expression) => match ast.expr_data(expression) {
                ExprData::StringLiteral(literal) => {
                    self.format_string_property_name(literal, context, quoting, writer);
                }
                ExprData::NumericLiteral(literal)
                    if quoting == PropertyKeyQuoting::Quote && !ast.lang().is_typescript() =>
                {
                    let text = self.numeric_literal_text(literal);
                    if numeric_property_name(&text) {
                        let quote = match self.options.quote_style {
                            QuoteStyle::Double => "\"",
                            QuoteStyle::Single => "'",
                        };
                        writer.text(quote);
                        writer.text(text);
                        writer.text(quote);
                    } else {
                        writer.text(text);
                    }
                }
                ExprData::NumericLiteral(literal) => self.format_numeric_literal(literal, writer),
                ExprData::BigIntLiteral(literal) => self.format_bigint_literal(literal, writer),
                ExprData::PrivateIdentifier(identifier) => {
                    writer.text("#");
                    writer.text(ast.get_utf8(identifier.name(ast)));
                }
                _ => return Err(self.unsupported("object property key", key)),
            },
        }
        Ok(())
    }

    pub(super) fn format_computed_property_key(
        &mut self,
        key: PropertyKey,
        computed: Span,
        prefix: &[Comment],
        mode: ContentMode,
        context: PropertyKeyContext,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let PropertyKeyData::Expr(expression) = self.ast.property_key_data(key) else {
            return Err(self.unsupported("computed object key", key));
        };
        let key_span = expression.span(self.ast);
        let closing = computed.end - 1;
        let content = Span::new(computed.start + 1, closing);
        // A class member can transfer comments preceding the opening bracket.
        let leading_start = prefix
            .first()
            .map_or(content.start, |comment| comment.span.start);
        let comments = self.comments.in_range(Span::new(leading_start, closing));
        let has_comments = !comments.is_empty();
        let expression_content = self.expression_content(expression);
        let child_span = expression_content.expression.span(self.ast);
        let function_owns_comments = matches!(
            expression_content.data,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) && comments
            .first()
            .is_some_and(|comment| child_span.start <= comment.span.start)
            && comments
                .last()
                .is_some_and(|comment| comment.span.end <= child_span.end);
        let class_method = matches!(context, PropertyKeyContext::ClassMethod { .. });
        let lint_opening = class_method
            .then(|| self.lint_opening_constraint(content.start, key_span.start))
            .flatten();
        let opening_constraint =
            lint_opening.unwrap_or_else(|| self.opening_line_constraint(content));
        let closing_constraint = if self.has_suppression {
            let comments = self.comments.in_range(Span::new(key_span.end, closing));
            if self.content_mode(comments) == ContentMode::Verbatim {
                comments
                    .last()
                    .map(|comment| self.source_line_constraint(comment.span.end, closing))
            } else {
                None
            }
        } else {
            None
        };
        // A function owns comments within its own span; other packets select
        // the bracket frame before child width decisions.
        let transparent = !matches!(lint_opening, Some(LineConstraint::NewLine(_)))
            && (!has_comments
                || (mode == ContentMode::Formatted
                    && opening_constraint == LineConstraint::Unconstrained
                    && !self.diagnostic_range_is_sensitive(computed)
                    && (function_owns_comments
                        || (comments.iter().all(|comment| {
                            comment.kind == CommentKind::Block
                                && self.line_breaks(comment.span.start, comment.span.end) == 0
                                && (!self.layout_line_starts_line(comment.span.start)
                                    || child_span.start <= comment.span.start
                                        && comment.span.end <= child_span.end)
                                && self.comment_roles(*comment).is_empty()
                                && !self.comment_is_jsdoc_binding(*comment)
                                && self.comment_directive(*comment).is_none()
                        }) && self
                            .comment_binding(comments, content, None)
                            .allows_relocation(None)))));
        let method = matches!(
            context,
            PropertyKeyContext::ObjectMethod
                | PropertyKeyContext::TypeMethod
                | PropertyKeyContext::ClassMethod { .. }
        );
        let position = match context {
            PropertyKeyContext::TypeProperty => ExpressionPosition::TypePropertyKey,
            _ => ExpressionPosition::Nested,
        };
        let (inner, (tail_constraint, indent_inner)) = writer.record_with_value(|writer| {
            let leading = self
                .comments
                .between(Span::new(leading_start, key_span.start))?;
            let content = expression_content;
            let indent_inner = transparent
                && matches!(context, PropertyKeyContext::TypeProperty)
                && matches!(
                    content.data,
                    ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
                );
            let mode = if mode == ContentMode::Verbatim {
                mode
            } else {
                self.content_mode(leading)
            };
            let operand_indent = if mode == ContentMode::Formatted
                && (matches!(content.data, ExprData::ConditionalExpression(_))
                    || (transparent
                        && !method
                        && matches!(
                            content.data,
                            ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
                        ))) {
                OperandIndent::Parent
            } else {
                OperandIndent::Expression
            };
            let leading = self.comments.take(leading.len());
            let tail = self.format_prepared_expression_with_leading_comments(
                expression,
                content,
                NodeHead {
                    comments: leading,
                    content_start: key_span.start,
                    layout: CommentRunLayout::GroupedLeading(key_span.start),
                    gap_end: None,
                },
                ExpressionContext::at(position)
                    .with_operand_indent(operand_indent)
                    .with_content_mode(mode),
                writer,
            )?;
            let tail = self.capture_expression_tail(Span::new(key_span.end, closing), tail)?;
            let comments = tail.as_ref().map_or(&[][..], |tail| tail.comments);
            let end = comments
                .last()
                .map_or(key_span.end, |comment| comment.span.end);
            let lint_closing = class_method
                .then(|| self.lint_gap_constraint(end.saturating_sub(1), closing))
                .flatten();
            let tail_constraint = lint_closing.unwrap_or_else(|| {
                self.line_constraint_after_comments(comments, key_span.end, closing)
            });
            self.format_expression_tail(tail, writer)?;
            Ok::<_, FormatError>((tail_constraint, indent_inner))
        })?;
        let closing_constraint = closing_constraint.unwrap_or(tail_constraint);
        PreparedComputedKey {
            transparent,
            indent_inner,
            inner,
            opening: opening_constraint,
            closing: closing_constraint,
        }
        .write(writer);
        Ok(())
    }
}

fn numeric_property_name(content: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let (integer, fraction) = content
        .split_once('.')
        .map_or((content, None), |(integer, fraction)| {
            (integer, Some(fraction))
        });
    if !digits(integer) || fraction.is_some_and(|fraction| !digits(fraction)) {
        return false;
    }
    // Numeric keys must round-trip through ECMAScript's number-to-string conversion.
    content
        .parse::<f64>()
        .is_ok_and(|number| zmij_ecma::Buffer::new().format(number) == content)
}
