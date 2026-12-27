//! AST-selected decorator lists and their distinct source/core envelopes.

use swc_next_ecma_ast::{
    Ast, Class, ClassElement, ClassElementData, Comment, DeclData, Decorator,
    ExportDefaultDeclarationKindData, ExprData, GetSpan, PropertyKeyData, Span, Stmt, StmtData,
    SubRange,
};

use super::Formatter;
use super::comments::{CommentBinding, CommentRunLayout, NodeHead};
use super::expressions::{ExpressionContext, ExpressionPosition};
use super::line_layout::FlatSeparator;
use super::source::{is_source_horizontal_whitespace, is_source_whitespace};
use super::suppression::{ContentMode, SuppressionPosition};
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy)]
pub(super) struct DecoratorSequence {
    first: Decorator,
    remaining: SubRange<Decorator>,
    physical: Span,
}

impl DecoratorSequence {
    fn new(ast: &Ast<'_>, mut nodes: SubRange<Decorator>) -> Option<Self> {
        let first = ast.get_node_in_sub_range(nodes.first()?);
        let remaining = nodes.split_off(1);
        let mut physical = first.span(ast);
        for id in remaining.iter() {
            let span = ast.get_node_in_sub_range(id).span(ast);
            physical.start = physical.start.min(span.start);
            physical.end = physical.end.max(span.end);
        }
        Some(Self {
            first,
            remaining,
            physical,
        })
    }

    fn envelope(self, native: Span) -> Span {
        Span::new(
            native.start.min(self.physical.start),
            native.end.max(self.physical.end),
        )
    }

    pub(super) fn with_envelope(self, envelope: Span) -> DecoratorPrefix {
        DecoratorPrefix {
            first: self.first,
            remaining: self.remaining,
            physical: self.physical,
            envelope,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct DecoratorPrefix {
    pub(super) first: Decorator,
    pub(super) remaining: SubRange<Decorator>,
    pub(super) envelope: Span,
    pub(super) physical: Span,
}

impl DecoratorPrefix {
    pub(super) fn new(ast: &Ast<'_>, nodes: SubRange<Decorator>, native: Span) -> Option<Self> {
        let sequence = DecoratorSequence::new(ast, nodes)?;
        let envelope = sequence.envelope(native);
        Some(sequence.with_envelope(envelope))
    }
}

#[derive(Clone, Copy)]
pub(super) enum StatementDecorators {
    Class {
        node: Class,
        sequence: DecoratorSequence,
    },
    Export {
        node: Class,
        sequence: DecoratorSequence,
        native: Span,
        default: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) enum DecoratorLayout {
    Class,
    /// The decorated declaration supplies the group, including its class body.
    ClassShared,
    Member,
    Parameter,
    ParameterShared,
    ParameterProperty,
    ParameterPropertyShared,
}

pub(super) struct RemovedDecoratorHead<'ast> {
    source_comments: &'ast [Comment],
    core_start: u32,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn source_starts_decorator(&self, span: Span) -> bool {
        self.ast.source().as_bytes().get(span.start as usize) == Some(&b'@')
    }

    pub(super) fn removed_decorator_head(
        &self,
        native: Span,
        core_start: u32,
    ) -> Result<Option<RemovedDecoratorHead<'ast>>, FormatError> {
        if core_start == native.start || self.ast.comments().is_empty() {
            return Ok(None);
        }
        let span = Span::new(native.start, core_start);
        let comments = self.source_comments_in_range(span);
        if comments.is_empty() {
            return Ok(None);
        }
        let binding = self.comment_binding(comments, None);
        if !binding.allows_relocation(None) {
            let construct = match binding {
                CommentBinding::BoundTo(_) => "removed decorator bound source target",
                CommentBinding::SourceBound => "removed decorator unknown source binding",
                CommentBinding::Unbound => "removed decorator source binding",
            };
            return Err(FormatError::unsupported(construct, None, native));
        }
        Ok(Some(RemovedDecoratorHead {
            source_comments: comments,
            core_start,
        }))
    }

    pub(super) fn format_removed_decorator_head(
        &mut self,
        head: RemovedDecoratorHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = self.comments.claim_pending(head.source_comments)?;
        self.format_comment_run(comments, CommentRunLayout::Leading(head.core_start), writer)
    }

    /// Only the source geometry exception is scanned; canonical empty lists return directly.
    pub(super) fn removed_member_core_start(&self, native: Span, key_start: u32) -> u32 {
        let mut remaining = self.source_comments_in_range(Span::new(native.start, key_start));
        let bytes = self.ast.source().as_bytes();
        let mut end = key_start;
        let mut core_start = key_start;
        loop {
            let source = self.source(Span::new(native.start, end));
            end = native.start + source.trim_end_matches(is_source_whitespace).len() as u32;
            if let Some((comment, earlier)) = remaining.split_last()
                && comment.span.end == end
            {
                end = comment.span.start;
                remaining = earlier;
                continue;
            }
            if end > native.start && matches!(bytes[end as usize - 1], b'[' | b'*') {
                end -= 1;
                core_start = end;
                continue;
            }
            let mut start = end;
            while start > native.start && bytes[start as usize - 1].is_ascii_alphabetic() {
                start -= 1;
            }
            if start == end
                || start > native.start && matches!(bytes[start as usize - 1], b'@' | b'.')
            {
                return core_start;
            }
            match self.source(Span::new(start, end)) {
                "public" | "private" | "protected" | "static" | "declare" | "abstract"
                | "override" | "readonly" | "accessor" | "async" | "get" | "set" | "const"
                | "export" => {
                    end = start;
                    core_start = start;
                }
                _ => return core_start,
            }
        }
    }

    pub(super) fn removed_class_core_start(
        &self,
        class: Class,
        limit: u32,
    ) -> Result<u32, FormatError> {
        let ast = self.ast;
        let native = class.span(ast);
        let span = Span::new(native.start, limit);
        let mut remaining = self.source_comments_in_range(span);
        let mut end = limit;
        let mut heritage = if class
            .super_class(ast)
            .is_some_and(|node| node.span(ast).start == limit)
        {
            Some("extends")
        } else if class
            .implements(ast)
            .first()
            .is_some_and(|id| ast.get_node_in_sub_range(id).span(ast).start == limit)
        {
            Some("implements")
        } else {
            None
        };
        let keyword = loop {
            let source = self.source(Span::new(native.start, end));
            end = native.start + source.trim_end_matches(is_source_whitespace).len() as u32;
            if let Some((comment, earlier)) = remaining.split_last()
                && comment.span.end == end
            {
                end = comment.span.start;
                remaining = earlier;
                continue;
            }
            let source = self.source(Span::new(native.start, end));
            if let Some(keyword) = heritage
                && source.ends_with(keyword)
            {
                end -= keyword.len() as u32;
                heritage = None;
                continue;
            }
            if source.ends_with("class") {
                break end - 5;
            }
            return Err(self.unsupported("removed decorator class boundary", class));
        };
        if class.r#abstract(ast) || class.declare(ast) {
            Ok(self.removed_member_core_start(native, keyword))
        } else {
            Ok(keyword)
        }
    }

    pub(super) fn statement_decorators(
        &self,
        statement: Stmt,
    ) -> Option<(Span, StatementDecorators)> {
        let ast = self.ast;
        let native = statement.span(ast);
        let (node, export) = match ast.stmt_data(statement) {
            StmtData::Declaration(declaration) => match ast.decl_data(declaration) {
                DeclData::Class(node) => (node, None),
                _ => return None,
            },
            StmtData::ExportNamedDeclaration(export) => {
                let declaration = export.declaration(ast)?;
                let DeclData::Class(node) = ast.decl_data(declaration) else {
                    return None;
                };
                (node, Some(false))
            }
            StmtData::ExportDefaultDeclaration(export) => {
                let ExportDefaultDeclarationKindData::Class(node) =
                    ast.export_default_declaration_kind_data(export.declaration(ast))
                else {
                    return None;
                };
                (node, Some(true))
            }
            _ => return None,
        };
        let sequence = DecoratorSequence::new(ast, node.decorators(ast))?;
        let envelope = sequence.envelope(native);
        let decorators = match export {
            Some(default) => StatementDecorators::Export {
                node,
                sequence,
                native,
                default,
            },
            None => StatementDecorators::Class { node, sequence },
        };
        Some((envelope, decorators))
    }

    pub(super) fn member_decorators(&self, node: ClassElement) -> Option<DecoratorPrefix> {
        let ast = self.ast;
        let decorators = match ast.class_element_data(node) {
            ClassElementData::MethodDefinition(node) => node.decorators(ast),
            ClassElementData::TsMethodDefinition(node) => node.decorators(ast),
            ClassElementData::PropertyDefinition(node) => node.decorators(ast),
            _ => return None,
        };
        DecoratorPrefix::new(ast, decorators, node.span(ast))
    }

    /// This bound excludes decorator expressions, not AST-selected modifiers.
    pub(super) fn decorator_core_start(
        &self,
        prefix: DecoratorPrefix,
        native: Span,
        limit: u32,
    ) -> Result<u32, FormatError> {
        let mut start = native.start.max(prefix.physical.end);
        if start > limit {
            return Err(FormatError::unsupported(
                "decorator core boundary",
                None,
                native,
            ));
        }
        if !self.ast.comments().is_empty() {
            for comment in self.source_comments_in_range(Span::new(start, limit)) {
                if !self
                    .source(Span::new(start, comment.span.start))
                    .chars()
                    .all(is_source_whitespace)
                {
                    break;
                }
                start = comment.span.end;
            }
        }
        let whitespace = self
            .source(Span::new(start, limit))
            .chars()
            .take_while(|&character| is_source_whitespace(character))
            .map(|character| character.len_utf8() as u32)
            .sum::<u32>();
        Ok(start + whitespace)
    }

    fn split_decorator_comments(
        &self,
        comments: &'ast [Comment],
        previous: Span,
        next: Span,
        allow_suppression_relocation: bool,
    ) -> Option<(&'ast [Comment], &'ast [Comment])> {
        if comments.is_empty()
            || previous.start >= previous.end
            || next.start >= next.end
            || previous.end > next.start
            || !self.source_starts_decorator(previous)
            || !self.source_starts_decorator(next)
        {
            return None;
        }
        let source = self.ast.source();
        let mut end = previous.end;
        for comment in comments {
            if comment.span.start < end
                || comment.span.end < comment.span.start
                || comment.span.end > next.start
                || !source
                    .get(end as usize..comment.span.start as usize)?
                    .chars()
                    .all(is_source_whitespace)
            {
                return None;
            }
            end = comment.span.end;
        }
        if !source
            .get(end as usize..next.start as usize)?
            .chars()
            .all(is_source_whitespace)
            || !self
                .comment_binding(comments, allow_suppression_relocation.then_some(next))
                .allows_relocation(Some(next))
        {
            return None;
        }
        Some(self.split_separator_comments(comments, 0, previous.end, Some(next.start)))
    }

    pub(super) fn format_decorators(
        &mut self,
        prefix: DecoratorPrefix,
        layout: DecoratorLayout,
        core_start: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let mut previous_end = prefix.first.span(ast).end;
        let source_break = !matches!(layout, DecoratorLayout::ClassShared)
            && (self.line_breaks(prefix.physical.end, core_start) != 0
                || prefix.remaining.iter().any(|id| {
                    let span = ast.get_node_in_sub_range(id).span(ast);
                    let gap = ast.source().get(previous_end as usize..span.start as usize);
                    previous_end = span.end;
                    gap.is_some_and(|source| {
                        source
                            .trim_start_matches(is_source_horizontal_whitespace)
                            .starts_with(['\n', '\r'])
                            || source
                                .trim_end_matches(is_source_horizontal_whitespace)
                                .ends_with(['\n', '\r'])
                    })
                }));
        let mut write_sequence = |writer: &mut Writer<'ast>| {
            let mut current = prefix.first;
            let mut remaining = prefix.remaining;
            let mut incoming_mode = ContentMode::Formatted;
            loop {
                let next = remaining.first().map(|id| ast.get_node_in_sub_range(id));
                let span = current.span(ast);
                let following = next.map_or(core_start, |node| node.span(ast).start);
                if following < span.end {
                    return Err(FormatError::unsupported(
                        "decorator source order",
                        None,
                        prefix.envelope,
                    ));
                }
                let (preceding_is_suppressed, following_mode, allow_suppression_relocation) =
                    if self.has_suppression {
                        let comments = self.comments.in_range(Span::new(span.end, following));
                        let mut following_is_suppressed = false;
                        let mut preceding_is_suppressed = false;
                        for position in self.suppression_positions(comments, following) {
                            if next.is_none() {
                                preceding_is_suppressed |= match layout {
                                    DecoratorLayout::Class
                                    | DecoratorLayout::ClassShared
                                    | DecoratorLayout::ParameterProperty
                                    | DecoratorLayout::ParameterPropertyShared => true,
                                    DecoratorLayout::Member => {
                                        !matches!(position, SuppressionPosition::Inline)
                                    }
                                    DecoratorLayout::Parameter
                                    | DecoratorLayout::ParameterShared => {
                                        !matches!(position, SuppressionPosition::OwnLine)
                                    }
                                };
                            } else {
                                match position {
                                    SuppressionPosition::EndOfLine => {
                                        preceding_is_suppressed = true
                                    }
                                    SuppressionPosition::OwnLine
                                        if matches!(
                                            layout,
                                            DecoratorLayout::Member
                                                | DecoratorLayout::ParameterProperty
                                                | DecoratorLayout::ParameterPropertyShared
                                        ) =>
                                    {
                                        preceding_is_suppressed = true;
                                    }
                                    SuppressionPosition::OwnLine | SuppressionPosition::Inline => {
                                        following_is_suppressed = true;
                                    }
                                }
                            }
                        }
                        (
                            preceding_is_suppressed,
                            if following_is_suppressed {
                                ContentMode::Verbatim
                            } else {
                                ContentMode::Formatted
                            },
                            following_is_suppressed && !preceding_is_suppressed,
                        )
                    } else {
                        (false, ContentMode::Formatted, false)
                    };
                let keep_inline_suppression = allow_suppression_relocation
                    && matches!(
                        layout,
                        DecoratorLayout::Member
                            | DecoratorLayout::ParameterProperty
                            | DecoratorLayout::ParameterPropertyShared
                    )
                    && self.source_line_breaks(span.end, following) == 0;
                let expression = current.expression(ast);
                if let Some(templates) = &self.embedded_templates
                    && let Some(call) = expression.as_call_expression(ast)
                {
                    templates.mark_component_properties(ast, call);
                }
                let marker_end = span.start + u32::from(self.source(span).starts_with('@'));
                let expression_span = expression.span(ast);
                let physical_head =
                    if expression_span.start >= marker_end && expression_span.end <= span.end {
                        Span::new(marker_end, expression_span.start)
                    } else {
                        Span::new(marker_end, span.end.max(marker_end))
                    };
                let comments = self.comments.between(physical_head)?;
                if expression_span.start < marker_end || expression_span.end > span.end {
                    let binding = self.comment_binding(comments, None);
                    if !binding.allows_relocation(None) {
                        return Err(FormatError::unsupported(
                            "replaced decorator unknown source binding",
                            None,
                            span,
                        ));
                    }
                }
                let expression_start = physical_head.end;
                let content = self.expression_content(expression);
                let mode = if incoming_mode == ContentMode::Verbatim || preceding_is_suppressed {
                    ContentMode::Verbatim
                } else if self.has_suppression {
                    self.content_mode(comments)
                } else {
                    ContentMode::Formatted
                };
                self.comments.claim(comments)?;
                writer.text("@");
                let tail = self.format_prepared_expression_with_leading_comments(
                    expression,
                    content,
                    NodeHead {
                        comments,
                        content_start: expression_start,
                        layout: CommentRunLayout::Source,
                        gap_end: (!comments.is_empty()).then_some(expression_start),
                    },
                    ExpressionContext::at(ExpressionPosition::Decorator).with_content_mode(mode),
                    writer,
                )?;
                let adjacency = self.format_expression_tail_adjacency(tail, writer)?;
                let comments = self.comments.between(Span::new(span.end, following))?;
                let (trailing, leading) = next
                    .and_then(|node| {
                        self.split_decorator_comments(
                            comments,
                            span,
                            node.span(ast),
                            allow_suppression_relocation,
                        )
                    })
                    .unwrap_or((comments, &[]));
                let leading_start = leading
                    .first()
                    .map_or(following, |comment| comment.span.start);
                let boundary = self.prepare_comment_boundary(trailing, span.end, leading_start);
                self.format_comment_boundary_after(&boundary, adjacency, writer)?;
                boundary
                    .line_constraint()
                    .write(writer, FlatSeparator::Space, |writer| {
                        if keep_inline_suppression {
                            writer.space();
                        } else if matches!(layout, DecoratorLayout::Class) {
                            writer.hard_line();
                        } else {
                            writer.line();
                        }
                    });
                if !leading.is_empty() {
                    self.comments.claim(leading)?;
                    if matches!(
                        layout,
                        DecoratorLayout::Member
                            | DecoratorLayout::ParameterProperty
                            | DecoratorLayout::ParameterPropertyShared
                    ) {
                        self.format_comment_run(leading, CommentRunLayout::Source, writer)?;
                        self.prepare_comment_boundary(leading, leading_start, following)
                            .line_constraint()
                            .write(writer, FlatSeparator::Space, |writer| {
                                if keep_inline_suppression {
                                    writer.space();
                                } else {
                                    writer.line();
                                }
                            });
                    } else {
                        self.format_comment_run(
                            leading,
                            CommentRunLayout::Leading(following),
                            writer,
                        )?;
                    }
                }
                let Some(node) = next else { break };
                current = node;
                remaining = remaining.split_off(1);
                incoming_mode = following_mode;
            }
            Ok(())
        };
        if matches!(
            layout,
            DecoratorLayout::ClassShared
                | DecoratorLayout::ParameterShared
                | DecoratorLayout::ParameterPropertyShared
        ) {
            if source_break {
                writer.break_parent();
            }
            write_sequence(writer)
        } else {
            writer.group(source_break, write_sequence)
        }
    }

    pub(super) fn decorator_expression_is_unparenthesized(&self, mut data: ExprData) -> bool {
        if let ExprData::ChainExpression(chain) = data {
            data = self.ast.expr_data(chain.expression(self.ast));
        }
        if let ExprData::CallExpression(call) = data {
            return !call.optional(self.ast)
                && self.decorator_member_expression(self.ast.expr_data(call.callee(self.ast)));
        }
        self.decorator_member_expression(data)
    }

    fn decorator_member_expression(&self, mut data: ExprData) -> bool {
        loop {
            match data {
                ExprData::IdentifierReference(_) => return true,
                ExprData::MemberExpression(member)
                    if !member.computed(self.ast)
                        && !member.optional(self.ast)
                        && matches!(
                            self.ast.property_key_data(member.property(self.ast)),
                            PropertyKeyData::IdentifierName(_)
                        ) =>
                {
                    data = self.ast.expr_data(member.object(self.ast));
                }
                _ => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::Lang;
    use swc_next_ecma_parser::Options;

    use super::*;
    use crate::{EcmaDocumentProducer, FormatOptions};

    fn with_class(
        source: &str,
        edit: impl FnOnce(&mut Ast<'_>, Class),
        check: impl FnOnce(&mut Formatter<'_, '_>, Class),
    ) {
        let allocator = Allocator::new();
        let producer = EcmaDocumentProducer::new(Options {
            lang: Lang::Ts,
            ..Default::default()
        });
        let mut parsed = producer.parse(&allocator, source).unwrap();
        // SAFETY: The handles used for the decorator edit come from this program.
        let ast = unsafe { parsed.ast_mut() };
        let statement = ast.root_program().body(ast).get_node(ast, 0).unwrap();
        let StmtData::Declaration(declaration) = ast.stmt_data(statement) else {
            panic!("expected a class declaration");
        };
        let DeclData::Class(class) = ast.decl_data(declaration) else {
            panic!("expected a class");
        };
        edit(ast, class);
        let mut formatter = Formatter::new(ast, FormatOptions::prettier(), &allocator);
        check(&mut formatter, class);
    }

    fn check_after_claims(formatter: &mut Formatter<'_, '_>, check: impl Fn(&Formatter<'_, '_>)) {
        check(formatter);
        for _ in formatter.ast.comments() {
            formatter.comments.take(1);
            check(formatter);
        }
    }

    fn first_method(ast: &Ast<'_>, class: Class) -> swc_next_ecma_ast::MethodDefinition {
        let member = class.body(ast).body(ast).get_node(ast, 0).unwrap();
        let ClassElementData::MethodDefinition(method) = ast.class_element_data(member) else {
            panic!("expected a method");
        };
        method
    }

    fn remove_class_decorators(ast: &mut Ast<'_>, class: Class) {
        class.set_decorators(ast, SubRange::empty());
    }

    #[test]
    fn decorator_core() {
        let source = "@memo\n/* abstract */\nclass C {}";
        with_class(
            source,
            |_, _| {},
            |formatter, class| {
                let ast = formatter.ast;
                let native = class.span(ast);
                let name = class.id(ast).unwrap().span(ast).start;
                let prefix = DecoratorPrefix::new(ast, class.decorators(ast), native).unwrap();
                let expected = source.find("class C").unwrap() as u32;
                check_after_claims(formatter, |formatter| {
                    assert_eq!(
                        formatter
                            .decorator_core_start(prefix, native, name)
                            .unwrap(),
                        expected
                    );
                });
            },
        );
    }

    #[test]
    fn removed_class_core() {
        let source = "@memo\nclass // class\nC {}";
        with_class(source, remove_class_decorators, |formatter, class| {
            let limit = class.id(formatter.ast).unwrap().span(formatter.ast).start;
            let expected = source.find("class //").unwrap() as u32;
            check_after_claims(formatter, |formatter| {
                assert_eq!(
                    formatter.removed_class_core_start(class, limit).unwrap(),
                    expected
                );
            });
        });
    }

    #[test]
    fn removed_member_core() {
        let source = "class C { @memo\n// static\npublic *[// [\nkey]() {} }";
        with_class(
            source,
            |ast, class| first_method(ast, class).set_decorators(ast, SubRange::empty()),
            |formatter, class| {
                let ast = formatter.ast;
                let method = first_method(ast, class);
                let native = method.span(ast);
                let key = method.key(ast).span(ast).start;
                let expected = source.find("public").unwrap() as u32;
                check_after_claims(formatter, |formatter| {
                    assert_eq!(formatter.removed_member_core_start(native, key), expected);
                });
            },
        );
    }

    #[test]
    fn removed_decorator_binding() {
        let source = "@memo(/* prettier-ignore */ call( 1 ))\nclass C {}";
        with_class(source, remove_class_decorators, |formatter, class| {
            let native = class.span(formatter.ast);
            let start = source.find("class C").unwrap() as u32;
            check_after_claims(formatter, |formatter| {
                assert!(matches!(
                    formatter.removed_decorator_head(native, start),
                    Err(error) if matches!(error.kind(), crate::FormatErrorKind::Unsupported { .. })
                ));
            });
        });
    }

    #[test]
    fn removed_decorator_comments() {
        let source = "@memo(/* first */ call() /* second */)\nclass C {}";
        with_class(source, remove_class_decorators, |formatter, class| {
            let native = class.span(formatter.ast);
            let start = source.find("class C").unwrap() as u32;
            let comments = formatter.ast.comments();
            for claimed in 0..=comments.len() {
                let mut formatter =
                    Formatter::new(formatter.ast, formatter.options, formatter.allocator);
                formatter.comments.claim(&comments[..claimed]).unwrap();
                let head = formatter
                    .removed_decorator_head(native, start)
                    .unwrap()
                    .unwrap();
                assert_eq!(head.source_comments, comments);
                let mut writer = Writer::new(formatter.allocator);
                formatter
                    .format_removed_decorator_head(head, &mut writer)
                    .unwrap();
                let output = writer.finish().print(formatter.options.into());
                assert_eq!(
                    output.matches("/* first */").count(),
                    usize::from(claimed == 0)
                );
                assert_eq!(
                    output.matches("/* second */").count(),
                    usize::from(claimed < 2)
                );
                assert!(formatter.comments.first().is_none());
            }
        });
    }
}
