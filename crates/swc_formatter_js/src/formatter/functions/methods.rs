//! Method owners share one signature while retaining their lexical prefixes.

use swc_next_ecma_ast::{
    Comment, ExprData, Function, GetSpan, MethodDefinition, MethodDefinitionKind, ObjectProperty,
    PropertyKey, PropertyKeyData, PropertyKind, Span, TsMethodDefinition,
};

use super::{
    FunctionNameModes, FunctionSignatureOwner, MethodSignatureKind, PreparedFunctionSignature,
};
use crate::formatter::classes::member_prefix::{ClassMemberPrefix, ClassMemberPrefixOwner};
use crate::formatter::comments::{CommentBinding, CommentBoundary};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::property_keys::{PropertyKeyContext, PropertyKeyQuoting};
use crate::formatter::suppression::DelimitedFollowing;
use crate::formatter::{
    Formatter,
    suppression::{ContentMode, SuppressionPosition},
};
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy)]
pub(in crate::formatter) enum MethodOwner {
    Object {
        property: ObjectProperty,
        has_coverage: bool,
    },
    Class(MethodDefinition),
}

pub(in crate::formatter) struct SourceMethodHeader<'ast> {
    prefix: SourceMethodPrefix,
    parameter_gap: Option<Span>,
    source: Option<Span>,
    covered_signature: Option<Span>,
    signature: MethodSignature<'ast>,
}

pub(in crate::formatter) struct SourceMethodPrefix {
    member: ClassMemberPrefix,
    source_to_key: Option<Span>,
    keyword: Option<(&'static str, Span)>,
    star: Option<u32>,
    pub(in crate::formatter) key: PropertyKey,
    computed: Option<Span>,
    question: Option<Span>,
    pub(in crate::formatter) key_mode: ContentMode,
    pub(in crate::formatter) following_mode: ContentMode,
    key_context: PropertyKeyContext,
    quoting: PropertyKeyQuoting,
}

struct MethodKeyInput {
    start: u32,
    key: PropertyKey,
    computed: bool,
    optional: bool,
    is_static: bool,
    keyword: Option<&'static str>,
    generator: bool,
    has_generics: bool,
    header_start: u32,
    class: Option<ClassMemberPrefixOwner>,
    quoting: PropertyKeyQuoting,
}

#[expect(
    clippy::large_enum_variant,
    reason = "Keep the prepared borrowed header inline instead of allocating per method."
)]
enum MethodSignature<'ast> {
    Formatted(PreparedFunctionSignature<'ast>),
    FunctionValue {
        function: Function,
        prefix: MethodFunctionPrefix<'ast>,
    },
}

struct MethodFunctionPrefix<'ast> {
    boundary: CommentBoundary<'ast>,
    binding: CommentBinding,
    following: LineConstraint,
}

impl MethodOwner {
    fn span(self, ast: &swc_next_ecma_ast::Ast<'_>) -> Span {
        match self {
            Self::Object { property, .. } => property.span(ast),
            Self::Class(method) => method.span(ast),
        }
    }
}

impl SourceMethodHeader<'_> {
    pub(in crate::formatter) fn needs_field_separator(
        &self,
        formatter: &Formatter<'_, '_>,
    ) -> bool {
        if let Some(span) = self.source {
            formatter.source_class_member_needs_field_separator(span, self.prefix.key)
        } else {
            self.prefix.needs_field_separator(formatter)
        }
    }
}

impl SourceMethodPrefix {
    pub(in crate::formatter) fn end(&self, ast: &swc_next_ecma_ast::Ast<'_>) -> u32 {
        if let Some(question) = self.question {
            return question.end;
        }
        self.computed
            .map_or(self.key.span(ast).end, |span| span.end)
    }
    pub(in crate::formatter) fn needs_field_separator(
        &self,
        formatter: &Formatter<'_, '_>,
    ) -> bool {
        if let Some(span) = self.source_to_key.or(self.member.source_span()) {
            return formatter.source_class_member_needs_field_separator(span, self.key);
        }
        if self.member.has_modifiers() || self.keyword.is_some() {
            return false;
        }
        self.star.is_some()
            || self.computed.is_some()
            || matches!(
                formatter.property_key_identifier(
                    self.key,
                    self.key_context,
                    self.key_mode,
                    self.quoting
                ),
                Some("in" | "instanceof")
            )
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn source_method_header(
        &self,
        owner: MethodOwner,
        quoting: PropertyKeyQuoting,
    ) -> Result<SourceMethodHeader<'ast>, FormatError> {
        self.source_method_header_at(owner, owner.span(self.ast).start, quoting)
    }

    pub(in crate::formatter) fn source_method_header_at(
        &self,
        owner: MethodOwner,
        start: u32,
        quoting: PropertyKeyQuoting,
    ) -> Result<SourceMethodHeader<'ast>, FormatError> {
        let ast = self.ast;
        let (function, key, computed, optional, keyword, is_static) = match owner {
            MethodOwner::Object { property, .. } => {
                let value = property.value(ast);
                let ExprData::Function(function) = ast.expr_data(value) else {
                    return Err(self.unsupported("object method value", value));
                };
                let keyword = match property.kind(ast) {
                    PropertyKind::Get => Some("get"),
                    PropertyKind::Set => Some("set"),
                    PropertyKind::Init if function.r#async(ast) => Some("async"),
                    PropertyKind::Init => None,
                };
                (
                    function,
                    property.key(ast),
                    property.computed(ast),
                    false,
                    keyword,
                    false,
                )
            }
            MethodOwner::Class(method) => {
                if method.optional(ast) && method.kind(ast) != MethodDefinitionKind::Method {
                    return Err(self.unsupported("typed or decorated class method", method));
                }
                let function = method.value(ast);
                let keyword = match method.kind(ast) {
                    MethodDefinitionKind::Get => Some("get"),
                    MethodDefinitionKind::Set => Some("set"),
                    _ if function.r#async(ast) => Some("async"),
                    _ => None,
                };
                (
                    function,
                    method.key(ast),
                    method.computed(ast),
                    method.optional(ast),
                    keyword,
                    method.r#static(ast),
                )
            }
        };
        let (ordinary_header, getter_header) = match owner {
            MethodOwner::Object { property, .. } => match property.kind(ast) {
                PropertyKind::Init => (true, false),
                PropertyKind::Get => (false, true),
                PropertyKind::Set => (false, false),
            },
            MethodOwner::Class(method) => match method.kind(ast) {
                MethodDefinitionKind::Method => (true, false),
                MethodDefinitionKind::Get => (false, true),
                MethodDefinitionKind::Set | MethodDefinitionKind::Constructor => (false, false),
            },
        };
        if !ordinary_header
            && (function.type_parameters(ast).is_some()
                || (!getter_header && function.return_type(ast).is_some()))
        {
            return Err(self.unsupported("typed accessor or constructor header", function));
        }
        if !ordinary_header && function.this_param(ast).is_some() {
            return Err(self.unsupported("typed function", function));
        }
        // Babel's JS private methods use generic attachment. TS MethodDefinition
        // remains function-like, including private keys.
        let kind = if !ast.lang().is_typescript()
            && matches!(ast.property_key_data(key), PropertyKeyData::Expr(expression)
                if matches!(ast.expr_data(expression), ExprData::PrivateIdentifier(_)))
        {
            MethodSignatureKind::Private
        } else {
            MethodSignatureKind::Public
        };
        let signature_owner = match owner {
            MethodOwner::Class(method) if method.kind(ast) == MethodDefinitionKind::Constructor => {
                FunctionSignatureOwner::Constructor { method, key }
            }
            _ => FunctionSignatureOwner::Method { key, kind },
        };
        let mut signature = self.source_function_signature(function, signature_owner)?;
        let header_start = signature.header_start(ast);
        let has_generics = signature.has_generics();
        let mut prefix = self.source_method_key_prefix(MethodKeyInput {
            start,
            key,
            computed,
            optional,
            is_static,
            keyword,
            generator: function.generator(ast),
            has_generics,
            header_start,
            quoting,
            class: match owner {
                MethodOwner::Object { .. } => None,
                MethodOwner::Class(method) => Some(ClassMemberPrefixOwner::Method(method)),
            },
        })?;
        let computed = prefix.computed;
        let key_span = key.span(ast);
        let mut parameter_gap = self.source_parameter_prefix_gap(&signature, prefix.end(ast));
        let modes = match kind {
            _ if has_generics || prefix.question.is_some() => FunctionNameModes {
                name: ContentMode::Formatted,
                following: ContentMode::Formatted,
            },
            MethodSignatureKind::Public
                if self.has_suppression
                    && matches!(owner, MethodOwner::Object { .. })
                    && computed.is_none()
                    && matches!(
                        ast.property_key_data(key),
                        PropertyKeyData::IdentifierName(_)
                    ) =>
            {
                // Babel attaches this method-name prefix to the actual Identifier
                // key. It does not suppress a Function value or its first formal.
                FunctionNameModes {
                    name: self.source_content_mode(Span::new(key_span.end, header_start)),
                    following: ContentMode::Formatted,
                }
            }
            MethodSignatureKind::Public => {
                self.function_name_modes(Span::new(key_span.end, header_start))
            }
            MethodSignatureKind::Private => {
                let mut modes = FunctionNameModes {
                    name: ContentMode::Formatted,
                    following: ContentMode::Formatted,
                };
                if self.has_suppression {
                    let gap = Span::new(key_span.end, header_start);
                    let comments = self.source_comments_in_range(gap);
                    for position in self.suppression_positions(comments, header_start) {
                        parameter_gap = Some(gap);
                        match position {
                            SuppressionPosition::OwnLine => modes.following = ContentMode::Verbatim,
                            SuppressionPosition::Inline if signature.has_parameters() => {
                                modes.following = ContentMode::Verbatim
                            }
                            _ => modes.name = ContentMode::Verbatim,
                        }
                    }
                }
                modes
            }
        };
        // The class member owns decorators outside this method core.
        let source = (signature.enclosing_mode() == ContentMode::Verbatim)
            .then(|| Span::new(start, owner.span(ast).end));
        let function_prefix = if self.has_suppression
            && source.is_none()
            && (prefix.question.is_none() || prefix.following_mode == ContentMode::Verbatim)
            && match owner {
                MethodOwner::Object { .. } => {
                    computed.is_none()
                        && match ast.property_key_data(key) {
                            PropertyKeyData::IdentifierName(_) => has_generics,
                            PropertyKeyData::Expr(expression) => {
                                matches!(ast.expr_data(expression), ExprData::StringLiteral(_))
                            }
                        }
                }
                MethodOwner::Class(_) => {
                    ast.lang().is_typescript()
                        && (signature.has_parameters() || function.return_type(ast).is_some())
                }
            } {
            let function_span = function.span(ast);
            let key_end = prefix.end(ast);
            let gap = Span::new(key_end, function_span.start);
            let comments = self.source_comments_in_range(gap);
            if prefix.following_mode == ContentMode::Verbatim
                || self
                    .suppression_positions(comments, function_span.start)
                    .any(|position| {
                        if has_generics {
                            !matches!(position, SuppressionPosition::EndOfLine)
                        } else {
                            matches!(position, SuppressionPosition::OwnLine)
                        }
                    })
            {
                // The real method value owns the complete Function, including
                // its parameters and body, rather than a first formal.
                let binding = self.comment_binding(comments, gap, Some(function_span));
                let boundary =
                    self.prepare_comment_boundary(comments, key_end, function_span.start);
                let following = self.source_line_constraint(boundary.end(), function_span.start);
                Some(MethodFunctionPrefix {
                    boundary,
                    binding,
                    following,
                })
            } else {
                None
            }
        } else {
            None
        };
        if function_prefix.is_none() {
            let following_mode = if prefix.following_mode == ContentMode::Verbatim {
                prefix.following_mode
            } else {
                modes.following
            };
            signature.set_leading_mode(following_mode);
            if matches!(owner, MethodOwner::Class(_)) && self.has_lint_line_directives() {
                let body = &mut signature.body;
                let end = body
                    .comments
                    .last()
                    .map_or(body.signature_end, |comment| comment.span.end);
                body.constraint = self
                    .lint_gap_constraint(end.saturating_sub(1), body.body.span(ast).start)
                    .unwrap_or(body.constraint);
            }
        }
        let (signature, signature_key_mode) = match function_prefix {
            Some(prefix) => {
                let key_mode = signature.key_mode(key);
                (
                    MethodSignature::FunctionValue { function, prefix },
                    key_mode,
                )
            }
            None => {
                let signature = self.prepare_function_signature(signature, prefix.end(ast))?;
                let key_mode = signature.key_mode(key);
                (MethodSignature::Formatted(signature), key_mode)
            }
        };
        let key_mode = if prefix.key_mode == ContentMode::Verbatim
            || signature_key_mode == ContentMode::Verbatim
            || modes.name == ContentMode::Verbatim
        {
            ContentMode::Verbatim
        } else if self.has_suppression {
            self.source_content_mode(Span::new(start, key_span.start))
        } else {
            ContentMode::Formatted
        };
        let key_context = if matches!(owner, MethodOwner::Object { .. })
            && matches!(signature, MethodSignature::FunctionValue { .. })
        {
            // Unquoting would turn the actual StringLiteral into an Identifier
            // and move this effective Function-value binding to the key.
            PropertyKeyContext::FunctionValueBinding
        } else {
            prefix.key_context
        };
        prefix.key_context = key_context;
        prefix.key_mode = self.method_key_mode(&prefix, key_mode);
        let covered_signature = if source.is_none()
            && let MethodSignature::Formatted(signature) = &signature
        {
            let head = Span::new(start, signature.body.signature_end);
            match owner {
                MethodOwner::Class(_) => {
                    self.has_lint_line_directives()
                        && self
                            .lint_line_at(head.start)
                            .is_some_and(|line| head.end <= line.end)
                }
                MethodOwner::Object { has_coverage, .. } => {
                    has_coverage
                        && self.coverage_lines.covers_single_line(
                            ast.source(),
                            Span::new(head.start, signature.body.body.span(ast).start + 1),
                        )
                }
            }
            .then_some(head)
        } else {
            None
        };
        Ok(SourceMethodHeader {
            prefix,
            parameter_gap,
            source,
            covered_signature,
            signature,
        })
    }

    fn source_method_key_prefix(
        &self,
        input: MethodKeyInput,
    ) -> Result<SourceMethodPrefix, FormatError> {
        let ast = self.ast;
        let MethodKeyInput {
            start,
            key,
            computed,
            optional,
            is_static,
            keyword,
            generator,
            has_generics,
            header_start,
            class,
            quoting,
        } = input;
        let key_context = class.map_or(PropertyKeyContext::ObjectMethod, |owner| {
            owner.key_context(ast)
        });
        let quoting = self.property_key_quoting(key, computed, key_context, quoting);
        let class = match class {
            Some(owner) => self.source_class_member_prefix_at(owner, start)?,
            None => None,
        };
        let typed_prefix = class.is_some();
        let (member, prepared_keyword, prepared_star, prepared_opening) = match class {
            Some(parts) => (parts.member, parts.keyword, parts.star, parts.opening),
            None => (
                ClassMemberPrefix::ordinary(start, is_static),
                None,
                None,
                None,
            ),
        };
        let prefix_end = member.end();
        let key_span = key.span(ast);
        let keyword = if typed_prefix {
            prepared_keyword
        } else {
            keyword
                .map(|keyword| {
                    let position = if is_static {
                        let gap = Span::new(prefix_end, key_span.start);
                        self.find_source_token(gap, keyword)
                            .ok_or_else(|| self.unsupported("method keyword boundary", key))?
                    } else {
                        start
                    };
                    Ok::<_, FormatError>((
                        keyword,
                        Span::new(position, position + keyword.len() as u32),
                    ))
                })
                .transpose()?
        };
        let keyword_end = keyword.map_or(prefix_end, |(_, span)| span.end);
        let star = if typed_prefix {
            prepared_star
        } else if generator {
            let gap = Span::new(keyword_end, key_span.start);
            Some(
                self.find_source_token(gap, "*")
                    .ok_or_else(|| self.unsupported("method generator boundary", key))?,
            )
        } else {
            None
        };
        let head_end = star.map_or(keyword_end, |star| star + 1);
        let computed = if computed {
            let before = Span::new(head_end, key_span.start);
            let opening = match prepared_opening {
                Some(opening) => opening,
                None => self
                    .find_source_token(before, "[")
                    .ok_or_else(|| self.unsupported("computed method opening boundary", key))?,
            };
            let after = Span::new(key_span.end, header_start);
            let closing = self
                .find_source_token(after, "]")
                .ok_or_else(|| self.unsupported("computed method closing boundary", key))?;
            Some(Span::new(opening, closing + 1))
        } else {
            None
        };
        let mut key_mode = ContentMode::Formatted;
        let mut following_mode = ContentMode::Formatted;
        let question = if optional {
            let key_end = computed.map_or(key_span.end, |span| span.end);
            let gap = Span::new(key_end, header_start);
            let (position, comments) = self
                .source_delimiter(gap, b'?')
                .ok_or_else(|| self.unsupported("optional method question boundary", key))?;
            if self.has_suppression {
                let split = comments.partition_point(|comment| comment.span.end <= position);
                let (before, after) = comments.split_at(split);
                for position in self.suppression_positions(before, position) {
                    match position {
                        SuppressionPosition::OwnLine => following_mode = ContentMode::Verbatim,
                        _ => key_mode = ContentMode::Verbatim,
                    }
                }
                for position in self.suppression_positions(after, header_start) {
                    match position {
                        SuppressionPosition::OwnLine => following_mode = ContentMode::Verbatim,
                        SuppressionPosition::Inline if has_generics => {
                            following_mode = ContentMode::Verbatim
                        }
                        _ => key_mode = ContentMode::Verbatim,
                    }
                }
            }
            Some(Span::new(position, position + 1))
        } else {
            None
        };
        let key_start = computed.map_or(key_span.start, |span| span.start);
        let source_to_key = (matches!(key_context, PropertyKeyContext::ClassMethod { .. })
            && self.lint_gap_is_covered(start, key_start)
            && self.source_line_breaks(start, key_start) != 0)
            .then_some(Span::new(start, key_start));
        Ok(SourceMethodPrefix {
            member,
            source_to_key,
            keyword,
            star,
            key,
            computed,
            question,
            key_mode,
            following_mode,
            key_context,
            quoting,
        })
    }

    pub(in crate::formatter) fn source_bodyless_method_prefix(
        &self,
        node: TsMethodDefinition,
        header_start: u32,
        has_generics: bool,
        core_start: u32,
        quoting: PropertyKeyQuoting,
    ) -> Result<SourceMethodPrefix, FormatError> {
        let ast = self.ast;
        let keyword = match node.kind(ast) {
            MethodDefinitionKind::Get => Some("get"),
            MethodDefinitionKind::Set => Some("set"),
            MethodDefinitionKind::Method | MethodDefinitionKind::Constructor => None,
        };
        let mut prefix = self.source_method_key_prefix(MethodKeyInput {
            start: core_start,
            key: node.key(ast),
            computed: node.computed(ast),
            optional: node.optional(ast),
            is_static: node.r#static(ast),
            keyword,
            generator: false,
            has_generics,
            header_start,
            class: Some(ClassMemberPrefixOwner::Bodyless(node)),
            quoting,
        })?;
        if prefix.key_mode == ContentMode::Formatted && self.has_suppression {
            prefix.key_mode = self
                .source_content_mode(Span::new(prefix.member.start(), prefix.key.span(ast).start));
        }
        Ok(prefix)
    }

    pub(in crate::formatter) fn method_key_mode(
        &self,
        prefix: &SourceMethodPrefix,
        mode: ContentMode,
    ) -> ContentMode {
        if prefix.question.is_none() {
            return mode;
        }
        self.unquoted_key_mode(
            prefix.key,
            prefix.computed,
            prefix.key_context,
            mode,
            prefix.quoting,
        )
    }

    pub(in crate::formatter) fn format_method_header(
        &mut self,
        header: SourceMethodHeader<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let SourceMethodHeader {
            prefix,
            parameter_gap,
            source,
            covered_signature,
            signature,
        } = header;
        if let Some(span) = source {
            return self.format_remaining_verbatim(span, writer);
        }
        let key_end = prefix.end(self.ast);
        match signature {
            MethodSignature::Formatted(signature) => {
                let write = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                    formatter.format_method_key_prefix(prefix, writer)?;
                    formatter.format_method_parameter_gap(
                        parameter_gap,
                        key_end,
                        &signature,
                        writer,
                    )?;
                    formatter.format_function_signature(signature, writer)
                };
                let body = if let Some(span) = covered_signature {
                    self.format_covered_signature(span, writer, write)?
                } else {
                    write(self, writer)?
                };
                self.format_function_body_boundary(body, writer)
            }
            MethodSignature::FunctionValue {
                function,
                prefix: value_prefix,
            } => {
                self.format_method_key_prefix(prefix, writer)?;
                // A token-only gap does not carry the Function target. Keep the
                // prepared source relationship when its annotation cannot move there.
                let boundary = value_prefix.boundary.pending(&self.comments);
                self.format_comment_boundary(&boundary, writer)?;
                if value_prefix.binding.allows_relocation(None) {
                    boundary
                        .line_constraint()
                        .write(writer, FlatSeparator::Empty, |_| {});
                } else {
                    value_prefix
                        .following
                        .write(writer, FlatSeparator::Empty, |_| {});
                }
                self.format_remaining_verbatim(function.span(self.ast), writer)
            }
        }
    }

    fn format_method_parameter_gap(
        &mut self,
        parameter_gap: Option<Span>,
        key_end: u32,
        signature: &PreparedFunctionSignature<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some(gap) = parameter_gap {
            self.format_parameter_prefix_source_gap(gap, writer)?;
        } else if !signature.has_generics() {
            self.format_source_token_gap(key_end, signature.span.start, false, writer)?;
        }
        Ok(())
    }

    pub(in crate::formatter) fn format_method_key_prefix(
        &mut self,
        prefix: SourceMethodPrefix,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let key_span = prefix.key.span(self.ast);
        let key_start = prefix.computed.map_or(key_span.start, |span| span.start);
        let leading = self.format_method_modifiers(&prefix, key_start, writer)?;
        let SourceMethodPrefix {
            key,
            computed,
            question,
            key_mode,
            key_context,
            quoting,
            ..
        } = prefix;
        if let Some(span) = computed {
            self.format_computed_property_key(key, span, leading, key_mode, key_context, writer)?;
        } else {
            self.format_static_property_key(key, key_mode, key_context, quoting, writer)?;
        }
        if let Some(question) = question {
            let key_end = computed.map_or(key_span.end, |span| span.end);
            self.format_source_token_gap(key_end, question.start, false, writer)?;
            writer.text("?");
        }
        Ok(())
    }

    fn format_method_modifiers(
        &mut self,
        prefix: &SourceMethodPrefix,
        key_start: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<&'ast [Comment], FormatError> {
        if let Some(span) = prefix.source_to_key {
            let gap = self.format_delimited_source_gap(span, DelimitedFollowing::Node, writer)?;
            self.source_line_constraint(gap.end, span.end).write(
                writer,
                FlatSeparator::Space,
                Writer::space,
            );
            return Ok(&[]);
        }
        let member = &prefix.member;
        let keyword = prefix.keyword;
        let star = prefix.star;
        let formatted_prefix = member.is_formatted();
        let mut head_end = member.end();
        self.format_class_member_prefix(member, writer)?;
        if !formatted_prefix && (member.has_modifiers() || member.is_source()) {
            let next = keyword.map_or_else(|| star.unwrap_or(key_start), |(_, span)| span.start);
            let space = member.has_modifiers() || member.source_span().is_some();
            if next != key_start {
                self.format_source_token_gap(head_end, next, space, writer)?;
                head_end = next;
            }
        }
        if let Some((keyword, span)) = keyword {
            writer.text(keyword);
            head_end = span.end;
        }
        if let Some(star) = star {
            if formatted_prefix {
                if keyword.is_some() {
                    writer.space();
                }
            } else {
                self.format_source_token_gap(head_end, star, keyword.is_some(), writer)?;
            }
            writer.text("*");
            head_end = star + 1;
        }
        self.format_class_member_key_gap(
            member,
            head_end,
            key_start,
            prefix.computed.is_some()
                && matches!(prefix.key_context, PropertyKeyContext::ClassMethod { .. }),
            keyword.is_some() && star.is_none()
                || !formatted_prefix && head_end == member.end() && member.has_modifiers(),
            writer,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};
    use swc_next_ecma_ast::{ClassElementData, DeclData, StmtData};

    fn check_optional_prefix(source: &str, key_protected: bool, signature_protected: bool) {
        with_statement_claims(source, |f, statement| {
            let ast = f.ast;
            let StmtData::Declaration(declaration) = ast.stmt_data(statement) else {
                panic!("expected a declaration");
            };
            let DeclData::Class(class) = ast.decl_data(declaration) else {
                panic!("expected a class");
            };
            let member = f.class_body_first_member(class.body(ast)).unwrap();
            let ClassElementData::TsMethodDefinition(method) = ast.class_element_data(member)
            else {
                panic!("expected a bodyless method");
            };
            let signature = f.source_bodyless_signature(method.value(ast));
            let prefix = f
                .source_bodyless_method_prefix(
                    method,
                    signature.header_start(ast),
                    signature.generic.is_some(),
                    method.span(ast).start,
                    PropertyKeyQuoting::AsNeeded,
                )
                .unwrap();
            assert_eq!(
                prefix.question.unwrap().start as usize,
                source.rfind('?').unwrap()
            );
            assert_eq!(prefix.key_mode == ContentMode::Verbatim, key_protected);
            assert_eq!(
                prefix.following_mode == ContentMode::Verbatim,
                signature_protected
            );
        });
    }

    #[test]
    fn optional_method_comments() {
        let source = "abstract class Service { abstract ['load'] /* prettier-ignore */ /* ? note */ ?(): void; }";
        check_optional_prefix(source, true, false);
        assert_output_after_claims(source, "['load']");

        let source = "abstract class Service { abstract [key] /* ? note */ ? /* prettier-ignore */ < T >(value: T): void; }";
        check_optional_prefix(source, false, true);
        assert_output_after_claims(source, "< T >");
    }
}
