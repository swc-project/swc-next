//! Class heads and members retain real keys, signatures, and source terminators.

use swc_next_ecma_ast::{
    BindingIdentifier, Class, ClassBody, ClassElement, ClassElementData, Comment, CommentKind,
    Expr, ExprData, GetSpan, MethodDefinitionKind, PropertyDefinition, PropertyKey,
    PropertyKeyData, Span, StaticBlock, StmtData, SubRange, TsClassImplements, TsFunction,
    TsIndexSignature, TsMethodDefinition, TsType, TsTypeAnnotation, TsTypeParameterDeclaration,
};

pub(in crate::formatter) mod member_prefix;
#[cfg(test)]
mod tests;

use super::Formatter;
use super::bindings::InitializerLayout;
use super::comments::{
    CommentBinding, CommentBoundary, CommentGap, CommentRunLayout, ExpressionTail,
    HeadGapPlacement, NodeHead, PreparedHeadGap, PreparedHeadGaps,
};
use super::comments::{PunctuationDestination, PunctuationTail};
use super::decorators::{DecoratorLayout, DecoratorPrefix, RemovedDecoratorHead};
use super::expressions::assignment::{InitializerSource, RhsLayout};
use super::expressions::raw_tail::raw_expression_has_open_type_end;
use super::expressions::{
    ExpressionContext, ExpressionPosition, ExpressionRightEdge, ExpressionStart,
    ExpressionTypeArguments, OperandIndent, TailOwner,
};
use super::functions::bodyless::PreparedBodylessSignature;
use super::functions::{MethodOwner, SignaturePreceding, SourceMethodHeader, SourceMethodPrefix};
use super::heritage::{HeritageItem, HeritageLayout, HeritageOwners, HeritagePrefix};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::member_separator::{MemberBody, MemberSeparator, ts_member_modifier_needs_separator};
use super::property_keys::{PropertyKeyContext, PropertyKeyQuoting};
use super::source::{is_source_horizontal_whitespace, is_source_whitespace};
use super::statements::IncomingStatement;
use super::suppression::{
    ContentMode, DelimitedFollowing, DelimitedSourceGap, DelimitedSuppression, SuppressionPosition,
};
use super::types::generics::{TypeListKind, TypeListPrefix};
use super::types::members::PreparedIndexSignature;
use super::types::{PreparedAnnotation, TypeGap, type_requires_terminator};
use crate::{FormatError, QuoteProperties, document::Writer};
use member_prefix::{ClassMemberPrefix, ClassMemberPrefixOwner};

#[expect(
    clippy::large_enum_variant,
    reason = "Keep the prepared borrowed header inline instead of allocating per class."
)]
enum PreparedClassHead<'ast> {
    Verbatim,
    Source(SourceClassHead<'ast>),
}

pub(super) struct PreparedClass<'ast> {
    head: PreparedClassHead<'ast>,
    prefix: Option<DecoratorPrefix>,
    removed: Option<RemovedDecoratorHead<'ast>>,
    core_start: u32,
    span: Span,
}

impl PreparedClass<'_> {
    pub(super) fn is_verbatim(&self) -> bool {
        matches!(self.head, PreparedClassHead::Verbatim)
    }
    pub(super) fn core_start(&self) -> u32 {
        self.core_start
    }
}

struct SourceClassHead<'ast> {
    prefix: Option<SourceClassPrefix<'ast>>,
    keyword_end: u32,
    name: Option<BindingIdentifier>,
    name_mode: ContentMode,
    parameters: Option<SourceClassParameters<'ast>>,
    heritage: Option<SourceClassHeritage<'ast>>,
    implements: Option<SourceClassImplements<'ast>>,
    layout: HeritageLayout,
    body: ClassBody,
    body_mode: ContentMode,
    incoming: Option<IncomingClassMember>,
    body_boundary: CommentBoundary<'ast>,
    body_gap: CommentGap,
    opening_source_end: Option<u32>,
}

enum SourceClassPrefix<'ast> {
    Formatted {
        declare: bool,
        abstract_class: bool,
        name_gap: Option<CommentBoundary<'ast>>,
    },
    Source(Span),
}

struct SourceClassParameters<'ast> {
    node: TsTypeParameterDeclaration,
    prefix: TypeListPrefix<'ast>,
    mode: ContentMode,
}

#[derive(Clone, Copy)]
struct IncomingClassMember {
    node: ClassElement,
    mode: ContentMode,
}

#[derive(Clone, Copy)]
enum ClassCaller {
    Ordinary,
    Assignment,
}

struct SourceClassHeritage<'ast> {
    caller: ClassCaller,
    separate_superclass: bool,
    comments: SuperclassComments,
    expression: Expr,
    mode: ContentMode,
    prefix: HeritagePrefix<'ast>,
    arguments: Option<ExpressionTypeArguments<'ast>>,
}

/// Where the superclass prints its source comments after removing transparent pairs.
#[derive(Clone, Copy)]
enum SuperclassComments {
    None,
    Operand,
    EnclosedTail(LineConstraint),
    BeforeBody,
}

struct SourceClassImplements<'ast> {
    first: TsClassImplements,
    remaining: SubRange<TsClassImplements>,
    first_mode: ContentMode,
    end: u32,
    prefix: HeritagePrefix<'ast>,
}

struct PreparedClassMember<'ast> {
    node: ClassElement,
    span: Span,
    decorators: Option<DecoratorPrefix>,
    removed: Option<RemovedDecoratorHead<'ast>>,
    core_start: u32,
    content: ClassMemberContent<'ast>,
    sibling: Option<DelimitedSuppression>,
}

enum ClassMemberContent<'ast> {
    Verbatim(ClassMemberTerminal),
    Method(SourceMethodHeader<'ast>),
    Bodyless(SourceBodylessClassMethod<'ast>),
    BodylessValue {
        prefix: SourceMethodPrefix,
        value: TsFunction,
    },
    Field(SourceClassField<'ast>),
    Static(SourceStaticBlock<'ast>),
    Index(SourceClassIndexSignature<'ast>),
}

struct SourceBodylessClassMethod<'ast> {
    prefix: SourceMethodPrefix,
    signature: PreparedBodylessSignature<'ast>,
    terminal: ClassMemberTerminal,
}

struct SourceClassIndexSignature<'ast> {
    signature: PreparedIndexSignature<'ast>,
    terminal: ClassMemberTerminal,
}

struct SourceClassField<'ast> {
    key: PropertyKey,
    computed: Option<Span>,
    key_start: u32,
    key_mode: ContentMode,
    prefix: ClassMemberPrefix,
    accessor: Option<ClassFieldAccessor>,
    key_context: PropertyKeyContext,
    quoting: PropertyKeyQuoting,
    suffix: Option<FieldSuffix<'ast>>,
    initializer: Option<FieldInitializer<'ast>>,
    terminal: ClassMemberTerminal,
    source_terminal: Option<Span>,
}

#[derive(Clone, Copy)]
enum ClassFieldAccessor {
    Token(Span),
    SourcePrefix,
}

struct FieldInitializer<'ast> {
    right: Expr,
    layout: InitializerLayout<'ast>,
    literal_continuation: bool,
    decorated: bool,
}

struct SourceFieldSuffix {
    key_end: u32,
    marker: Option<(Span, &'static str)>,
    annotation: Option<TsTypeAnnotation>,
    end: u32,
}

struct FieldSuffix<'ast> {
    key_end: u32,
    marker: Option<(Span, &'static str)>,
    annotation: Option<PreparedAnnotation<'ast>>,
}

enum ClassMemberTerminal {
    Canonical {
        span: Span,
        separator: MemberSeparator,
    },
    Source(Span),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClassMemberEnd {
    Token,
    LineComment,
}

struct ClassMemberOutput<'ast> {
    end: ClassMemberEnd,
    pending: Option<ExpressionTail<'ast>>,
    punctuation_tail: Option<ClassOperatorTail<'ast>>,
}

struct ClassOperatorTail<'ast> {
    source_end: u32,
    packet: &'ast PunctuationTail<'ast>,
}

impl From<ClassMemberEnd> for ClassMemberOutput<'_> {
    fn from(end: ClassMemberEnd) -> Self {
        Self {
            end,
            pending: None,
            punctuation_tail: None,
        }
    }
}

struct ClassMemberBoundary<'ast> {
    following: bool,
    layout: ClassMemberBoundaryLayout<'ast>,
}

enum ClassMemberBoundaryLayout<'ast> {
    Formatted(ClassMemberGap<'ast>),
    Source(DelimitedSourceGap),
}

impl ClassMemberBoundary<'_> {
    fn has_formatted_tail_owner(&self) -> bool {
        matches!(self.layout, ClassMemberBoundaryLayout::Formatted(_))
    }

    fn requires_terminator(&self, terminal: ClassMemberEnd) -> bool {
        if !self.following || terminal == ClassMemberEnd::LineComment {
            return false;
        }
        match &self.layout {
            ClassMemberBoundaryLayout::Formatted(gap) => {
                matches!(
                    gap.trailing.gap(),
                    CommentGap::Source(LineConstraint::SameLine)
                ) && !gap.blank_before
            }
            ClassMemberBoundaryLayout::Source(gap) => {
                !gap.contains_line && gap.following == LineConstraint::SameLine
            }
        }
    }
}

struct ClassMemberGap<'ast> {
    trailing: CommentBoundary<'ast>,
    leading: Option<NodeHead<'ast>>,
    blank_before: bool,
}

struct SourceStaticBlock<'ast> {
    node: StaticBlock,
    braces: Span,
    incoming: Option<IncomingStatement>,
    whole: bool,
    boundary: CommentBoundary<'ast>,
    gap: CommentGap,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_class(
        &mut self,
        class: Class,
        position: ExpressionPosition,
        has_expression_parentheses: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let prefix =
            DecoratorPrefix::new(self.ast, class.decorators(self.ast), class.span(self.ast));
        let caller = if matches!(position, ExpressionPosition::AssignmentRight(_)) {
            ClassCaller::Assignment
        } else {
            ClassCaller::Ordinary
        };
        let prepared = self.prepare_class_with_caller(class, prefix, caller)?;
        if has_expression_parentheses
            && let Some(prefix) = prepared.prefix
            && !prepared.is_verbatim()
        {
            let head = prefix.physical.start;
            let opening = self.line_constraint(head, head);
            let closing = self.line_constraint(prepared.span.end, prepared.span.end);
            writer.group(false, |writer| {
                writer.indent(|writer| {
                    opening.write_breakable(writer, FlatSeparator::Empty);
                    self.format_prepared_class(prepared, true, writer)
                })?;
                closing.write_breakable(writer, FlatSeparator::Empty);
                Ok(())
            })
        } else {
            self.format_prepared_class(prepared, true, writer)
        }
    }

    pub(super) fn prepare_class(
        &self,
        class: Class,
        prefix: Option<DecoratorPrefix>,
    ) -> Result<PreparedClass<'ast>, FormatError> {
        self.prepare_class_with_caller(class, prefix, ClassCaller::Ordinary)
    }

    fn prepare_class_with_caller(
        &self,
        class: Class,
        prefix: Option<DecoratorPrefix>,
        caller: ClassCaller,
    ) -> Result<PreparedClass<'ast>, FormatError> {
        let native = class.span(self.ast);
        let span = prefix.map_or(native, |prefix| {
            Span::new(native.start.min(prefix.physical.start), native.end)
        });
        let displaced = prefix.is_none()
            && (self.source_starts_decorator(native)
                || !class.r#abstract(self.ast)
                    && !class.declare(self.ast)
                    && !self.source(native).starts_with("class"));
        let core_start = if prefix.is_some() || displaced {
            let ast = self.ast;
            let limit = class.id(ast).map_or_else(
                || {
                    class.type_parameters(ast).map_or_else(
                        || {
                            class
                                .super_class(ast)
                                .map_or(class.body(ast).span(ast).start, |node| {
                                    node.span(ast).start
                                })
                        },
                        |node| node.span(ast).start,
                    )
                },
                |node| node.span(ast).start,
            );
            let start = match prefix {
                Some(prefix) => self.decorator_core_start(prefix, native, limit)?,
                None => self.removed_class_core_start(class, limit)?,
            };
            if !class.r#abstract(ast)
                && !class.declare(ast)
                && !self.source(Span::new(start, limit)).starts_with("class")
            {
                self.removed_class_core_start(class, limit)?
            } else {
                start
            }
        } else {
            native.start
        };
        let removed = if displaced {
            self.removed_decorator_head(native, core_start)?
        } else {
            None
        };
        Ok(PreparedClass {
            head: self.source_class_head(class, core_start, caller)?,
            prefix,
            removed,
            core_start,
            span,
        })
    }

    pub(super) fn format_prepared_class(
        &mut self,
        prepared: PreparedClass<'ast>,
        print_prefix: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let head = match prepared.head {
            PreparedClassHead::Verbatim => {
                return self.format_remaining_verbatim(
                    if print_prefix {
                        prepared.span
                    } else {
                        Span::new(prepared.core_start, prepared.span.end)
                    },
                    writer,
                );
            }
            PreparedClassHead::Source(head) => head,
        };
        if let Some(head) = prepared.removed {
            self.format_removed_decorator_head(head, writer)?;
        }
        if print_prefix && let Some(prefix) = prepared.prefix {
            self.format_decorators(prefix, DecoratorLayout::Class, prepared.core_start, writer)?;
        }
        let SourceClassHead {
            prefix,
            keyword_end,
            name,
            name_mode,
            parameters,
            heritage,
            implements,
            layout,
            body,
            body_mode,
            incoming,
            body_boundary,
            body_gap,
            opening_source_end,
        } = head;
        let write_header = |writer: &mut Writer<'ast>| {
            let name_gap_formatted = match prefix {
                Some(SourceClassPrefix::Formatted {
                    declare,
                    abstract_class,
                    name_gap,
                }) => {
                    if declare {
                        writer.text("declare");
                        writer.space();
                    }
                    if abstract_class {
                        writer.text("abstract");
                        writer.space();
                    }
                    writer.text("class");
                    let has_name = name_gap.is_some();
                    if let Some(boundary) = name_gap {
                        self.format_type_gap(
                            TypeGap::Formatted(boundary),
                            FlatSeparator::Space,
                            writer,
                        )?;
                    }
                    has_name
                }
                Some(SourceClassPrefix::Source(span)) => {
                    self.format_remaining_verbatim(span, writer)?;
                    false
                }
                None => {
                    writer.text("class");
                    false
                }
            };
            if let Some(name) = name {
                if !name_gap_formatted {
                    self.format_source_token_gap(
                        keyword_end,
                        name.span(self.ast).start,
                        true,
                        writer,
                    )?;
                }
                if name_mode == ContentMode::Verbatim {
                    self.format_verbatim(name.span(self.ast), writer)?;
                } else {
                    writer.text(self.ast.get_utf8(name.name(self.ast)));
                }
            }
            if let Some(parameters) = parameters {
                self.format_declaration_type_parameters(
                    parameters.node,
                    parameters.prefix,
                    parameters.mode,
                    writer,
                )?;
            }
            let write_heritage = |writer: &mut Writer<'ast>| {
                let mut body_tail = None;
                if let Some(heritage) = heritage {
                    body_tail = self.format_class_heritage(
                        heritage,
                        if layout.grouped() {
                            HeritageLayout::Single
                        } else {
                            HeritageLayout::Inline
                        },
                        writer,
                    )?;
                }
                if let Some(implements) = implements {
                    self.format_class_implements(implements, layout, writer)?;
                }
                Ok::<_, FormatError>(body_tail)
            };
            let body_tail = if layout.grouped() {
                writer.indent(write_heritage)?
            } else {
                write_heritage(writer)?
            };
            self.format_operand_tail_on_source_lines(body_tail, writer)?;
            self.format_comment_boundary(&body_boundary.pending(&self.comments), writer)?;
            body_gap
                .constraint()
                .write(writer, FlatSeparator::Space, |writer| {
                    if layout.grouped()
                        && body_boundary.is_empty()
                        && !body.body(self.ast).is_empty()
                    {
                        writer.soft_line();
                        writer.if_flat(" ");
                    } else {
                        writer.space();
                    }
                });
            Ok(())
        };
        if layout.grouped() {
            writer.group(false, write_header)?;
        } else {
            write_header(writer)?;
        }
        self.format_class_body(body, body_mode, incoming, opening_source_end, writer)
    }

    fn source_class_head(
        &self,
        class: Class,
        core_start: u32,
        caller: ClassCaller,
    ) -> Result<PreparedClassHead<'ast>, FormatError> {
        let ast = self.ast;
        let body = class.body(ast);
        let span = class.span(ast);
        let header = Span::new(core_start, body.span(ast).start + 1);
        // A directive on the header need not freeze the class body.
        // Keep the source frame for internal directives and covered members.
        if self.lint_lines.intersects(header) {
            let head_only = self
                .lint_class_header_line_end(core_start, body.span(ast).start)
                .is_some_and(|end| {
                    !self.has_line_directive_in(header)
                        && self
                            .class_body_first_member(body)
                            .is_none_or(|member| member.span(ast).start >= end.get())
                });
            if !head_only {
                return Ok(PreparedClassHead::Verbatim);
            }
        }
        let name = class.id(ast);
        let (start, prefix) = if class.r#abstract(ast) || class.declare(ast) {
            let (end, prefix) = self.prepare_class_prefix(class, core_start)?;
            (end, Some(prefix))
        } else {
            (core_start + 5, None)
        };
        let mut name_mode = ContentMode::Formatted;
        if self.has_suppression {
            let prefix_start = if prefix.is_some() { core_start } else { start };
            let prefix_end = name.map_or(start, |name| name.span(ast).start);
            name_mode = self.source_content_mode(Span::new(prefix_start, prefix_end));
            if name.is_none() && name_mode == ContentMode::Verbatim {
                return Ok(PreparedClassHead::Verbatim);
            }
        }
        let superclass = class.super_class(ast);
        let mut implements_nodes = class.implements(ast);
        let first_implements: Option<TsClassImplements> = implements_nodes
            .first()
            .map(|id| ast.get_node_in_sub_range(id));
        let continuation_start = superclass
            .map(|node| node.span(ast).start)
            .or_else(|| first_implements.map(|node| node.span(ast).start));
        let mut end = name.map_or(start, |name| name.span(ast).end);
        let mut parameters = class.type_parameters(ast).map(|node| {
            let gap = Span::new(end, node.span(ast).start);
            let prefix =
                if let Some(following_start) = continuation_start.filter(|_| name.is_some()) {
                    self.prepare_declaration_type_list_prefix(gap, node, following_start)
                } else {
                    self.prepare_type_list_prefix(
                        gap,
                        TypeListKind::Parameters {
                            has_left_owner: name.is_some(),
                        },
                    )
                };
            if prefix.left_mode == ContentMode::Verbatim {
                name_mode = ContentMode::Verbatim;
            }
            end = node.span(ast).end;
            SourceClassParameters {
                node,
                mode: prefix.right_mode,
                prefix,
            }
        });
        let line_decorator =
            if self.has_suppression && (superclass.is_some() || !implements_nodes.is_empty()) {
                class
                    .decorators(ast)
                    .last()
                    .map(|id| ast.get_node_in_sub_range(id))
            } else {
                None
            };
        let mut grouped = parameters
            .as_ref()
            .is_some_and(|parameters| parameters.prefix.has_trailing_name_comment());
        let mut heritage = if let Some(expression) = superclass {
            let gap = Span::new(end, expression.span(ast).start);
            let comments = self.source_comments_in_range(gap);
            let extends = self
                .find_token(gap, comments, "extends")
                .ok_or_else(|| self.unsupported("class extends boundary", class))?;
            let extends = Span::new(extends, extends + "extends".len() as u32);
            let after_keyword =
                comments.partition_point(|comment| comment.span.end <= extends.start);
            if self.heritage_has_directive(&comments[after_keyword..]) {
                return Ok(PreparedClassHead::Verbatim);
            }
            let prepared = self.prepare_heritage_prefix(
                gap,
                extends,
                comments,
                || {
                    let preceding = parameters
                        .as_ref()
                        .map(|parameters| parameters.node.span(ast))
                        .or_else(|| name.map(|name| name.span(ast)));
                    HeritageOwners {
                        inline_before: preceding.unwrap_or_else(|| expression.span(ast)),
                        line_preceding: preceding.unwrap_or_else(|| expression.span(ast)),
                        line_decorator,
                    }
                },
                expression.span(ast),
            );
            match prepared.preceding {
                CommentBinding::Unbound => {}
                CommentBinding::SourceBound => return Ok(PreparedClassHead::Verbatim),
                CommentBinding::BoundTo(target)
                    if line_decorator.is_some_and(|node| node.span(ast) == target) =>
                {
                    return Ok(PreparedClassHead::Verbatim);
                }
                CommentBinding::BoundTo(_) => {
                    if let Some(parameters) = &mut parameters {
                        parameters.mode = ContentMode::Verbatim;
                    } else if name.is_some() {
                        name_mode = ContentMode::Verbatim;
                    } else {
                        return Ok(PreparedClassHead::Verbatim);
                    }
                }
            }
            let mut mode = prepared.first_mode;
            end = expression.span(ast).end;
            let arguments = if let Some(node) = class.super_type_arguments(ast) {
                let arguments = self.prepare_heritage_type_arguments(expression, node)?;
                if arguments.callee_mode == ContentMode::Verbatim {
                    mode = ContentMode::Verbatim;
                }
                grouped |= arguments.has_comments();
                end = node.span(ast).end;
                Some(arguments)
            } else {
                None
            };
            let comments = self.superclass_comments(
                expression,
                mode,
                arguments.is_some(),
                first_implements.is_none(),
            );
            grouped |= prepared.prefix.has_comments
                || matches!(
                    comments,
                    SuperclassComments::Operand | SuperclassComments::EnclosedTail(_)
                )
                || matches!(caller, ClassCaller::Ordinary)
                    && arguments.is_none()
                    && self.heritage_expression_is_member(expression);
            let prefix = if name.is_some() {
                prepared.prefix.with_class_preceding_line()
            } else {
                prepared.prefix
            };
            Some(SourceClassHeritage {
                caller,
                separate_superclass: mode == ContentMode::Formatted
                    && prefix.source_ends_at(extends.end),
                comments,
                expression,
                mode,
                prefix,
                arguments,
            })
        } else {
            None
        };
        let multiple = usize::from(heritage.is_some()) + implements_nodes.len() > 1;
        let implements = if let Some(first) = first_implements {
            let remaining = implements_nodes.split_off(1);
            let gap = Span::new(end, first.span(ast).start);
            let comments = self.source_comments_in_range(gap);
            let keyword = self
                .find_token(gap, comments, "implements")
                .ok_or_else(|| self.unsupported("class implements boundary", class))?;
            let after_keyword = comments.partition_point(|comment| comment.span.end <= keyword);
            if self.heritage_has_directive(&comments[after_keyword..]) {
                return Ok(PreparedClassHead::Verbatim);
            }
            let prepared = self.prepare_heritage_prefix(
                gap,
                Span::new(keyword, keyword + 10),
                comments,
                || {
                    let preceding_before = heritage
                        .as_ref()
                        .map(|heritage| {
                            heritage
                                .arguments
                                .as_ref()
                                .map_or(heritage.expression.span(ast), |arguments| {
                                    arguments.node().span(ast)
                                })
                        })
                        .or_else(|| {
                            parameters
                                .as_ref()
                                .map(|parameters| parameters.node.span(ast))
                        })
                        .or_else(|| name.map(|name| name.span(ast)));
                    let preceding_after = heritage.as_ref().map_or_else(
                        || {
                            parameters
                                .as_ref()
                                .map(|parameters| parameters.node.span(ast))
                                .or_else(|| name.map(|name| name.span(ast)))
                        },
                        |heritage| {
                            heritage
                                .arguments
                                .is_none()
                                .then(|| heritage.expression.span(ast))
                        },
                    );
                    HeritageOwners {
                        inline_before: preceding_before.unwrap_or(span),
                        line_preceding: preceding_after.unwrap_or(span),
                        line_decorator,
                    }
                },
                first.span(ast),
            );
            match prepared.preceding {
                CommentBinding::Unbound => {}
                CommentBinding::SourceBound => return Ok(PreparedClassHead::Verbatim),
                CommentBinding::BoundTo(target)
                    if target == span
                        || line_decorator.is_some_and(|node| node.span(ast) == target) =>
                {
                    return Ok(PreparedClassHead::Verbatim);
                }
                CommentBinding::BoundTo(target) => {
                    if let Some(heritage) = &mut heritage {
                        if let Some(arguments) = &mut heritage.arguments {
                            debug_assert_eq!(
                                target,
                                arguments.node().span(ast),
                                "a before-keyword ignore selects the actual superclass angle owner"
                            );
                            arguments.suppress();
                        } else {
                            heritage.mode = ContentMode::Verbatim;
                        }
                    } else if let Some(parameters) = &mut parameters {
                        parameters.mode = ContentMode::Verbatim;
                    } else {
                        name_mode = ContentMode::Verbatim;
                    }
                }
            }
            grouped |= prepared.prefix.has_comments
                || first.type_arguments(ast).is_none()
                    && self.heritage_expression_is_member(first.expression(ast));
            end = remaining.last().map_or(first.span(ast).end, |last| {
                ast.get_node_in_sub_range(last).span(ast).end
            });
            let mut prefix = prepared.prefix;
            // Superclass angle arguments have their own continuation owner;
            // other heads retain leading Line packets before the next keyword.
            if prefix.has_comments
                && !heritage
                    .as_ref()
                    .is_some_and(|heritage| heritage.arguments.is_some())
            {
                if name.is_some() {
                    prefix = prefix.with_class_preceding_line();
                }
                prefix = prefix.with_preceding_owner();
            }
            Some(SourceClassImplements {
                first,
                remaining,
                first_mode: prepared.first_mode,
                end,
                prefix,
            })
        } else {
            None
        };
        let layout = if multiple {
            HeritageLayout::Multiple
        } else if grouped {
            HeritageLayout::Single
        } else {
            HeritageLayout::Inline
        };
        let mut body_mode = ContentMode::Formatted;
        let mut incoming = None;
        let body_span = body.span(ast);
        let body_gap = Span::new(end, body_span.start);
        let body_comments = self.source_comments_in_range(body_gap);
        let opening_source_end = self.class_opening_source_end(body);
        // The header owns the comments up to the class body opener.
        let body_boundary = self.prepare_comment_boundary(body_comments, end, body_span.start);
        let mut body_gap = body_boundary.gap();
        if self.content_mode(body_comments) == ContentMode::Verbatim {
            let first = self.class_body_first_member(body);
            for position in self.suppression_positions(body_comments, body_span.start) {
                match position {
                    SuppressionPosition::Inline => body_mode = ContentMode::Verbatim,
                    _ if first.is_some() => {
                        incoming = first.map(|node| IncomingClassMember {
                            node,
                            mode: ContentMode::Verbatim,
                        })
                    }
                    _ => body_mode = ContentMode::Verbatim,
                }
            }
            if !matches!(body_gap, CommentGap::LineComment) {
                body_gap = CommentGap::Source(
                    self.source_line_constraint(body_boundary.end(), body_span.start),
                );
            }
        } else if let Some(&last) = body_comments.last()
            && last.kind == CommentKind::Block
        {
            body_gap = CommentGap::Source(self.comment_gap_after_constraint(last, body_span.start));
        }
        Ok(PreparedClassHead::Source(SourceClassHead {
            prefix,
            keyword_end: start,
            name,
            name_mode,
            parameters,
            heritage,
            implements,
            layout,
            body,
            body_mode,
            incoming,
            body_boundary,
            opening_source_end,
            body_gap,
        }))
    }

    fn prepare_class_prefix(
        &self,
        class: Class,
        core_start: u32,
    ) -> Result<(u32, SourceClassPrefix<'ast>), FormatError> {
        let ast = self.ast;
        let declare = class.declare(ast);
        let abstract_class = class.r#abstract(ast);
        let name = class.id(ast);
        let mut limit = class.body(ast).span(ast).start;
        if let Some(first) = class.implements(ast).first() {
            limit = ast.get_node_in_sub_range(first).span(ast).start;
        }
        if let Some(superclass) = class.super_class(ast) {
            limit = superclass.span(ast).start;
        }
        if let Some(parameters) = class.type_parameters(ast) {
            limit = parameters.span(ast).start;
        }
        if let Some(name) = name {
            limit = name.span(ast).start;
        }
        let span = Span::new(core_start, limit);
        let comments = self.source_comments_in_range(span);
        let keyword = self
            .find_token(span, comments, "class")
            .ok_or_else(|| self.unsupported("class modifier boundary", class))?;
        let keyword_end = keyword + "class".len() as u32;
        let target = name.map(|node| node.span(ast));
        let binding = self.comment_binding(comments, span, target);
        let prefix = if binding.allows_relocation(target) && (name.is_some() || comments.is_empty())
        {
            SourceClassPrefix::Formatted {
                declare,
                abstract_class,
                name_gap: name.map(|node| {
                    self.prepare_comment_boundary(comments, span.start, node.span(ast).start)
                }),
            }
        } else {
            SourceClassPrefix::Source(Span::new(span.start, keyword_end))
        };
        Ok((keyword_end, prefix))
    }

    fn superclass_comments(
        &self,
        expression: Expr,
        mode: ContentMode,
        has_arguments: bool,
        last_clause: bool,
    ) -> SuperclassComments {
        let span = expression.span(self.ast);
        let comments = self.source_comments_in_range(span);
        let Some((first, rest)) = comments.split_first() else {
            return SuperclassComments::None;
        };
        if mode == ContentMode::Verbatim {
            return SuperclassComments::Operand;
        }
        if !self.superclass_has_operand_comments(expression, comments) {
            return SuperclassComments::None;
        }
        if !matches!(
            self.ast.expr_data(expression),
            ExprData::ParenthesizedExpression(_)
        ) {
            return SuperclassComments::Operand;
        }
        let last = rest.last().unwrap_or(first);
        let own_line = self.source_position_starts_line(last.span.start);
        let line_comment = last.kind == CommentKind::Line;
        if last_clause && !has_arguments && (line_comment || own_line)
            || line_comment && own_line && has_arguments
        {
            let opening = self.source(Span::new(span.start + 1, first.span.start));
            let constraint = if opening
                .chars()
                .all(|ch| ch == '(' || is_source_horizontal_whitespace(ch))
            {
                LineConstraint::SameLine
            } else {
                LineConstraint::NewLine(1)
            };
            return SuperclassComments::EnclosedTail(constraint);
        }
        if last_clause && !has_arguments {
            let content =
                self.expression_content_for_position(expression, ExpressionPosition::Superclass);
            if content.expression.span(self.ast).end <= first.span.start
                && !self.expression_is_parenthesized(
                    content.data,
                    ExpressionContext::at(ExpressionPosition::Superclass),
                )
                && comments.iter().all(|&comment| {
                    comment.kind == CommentKind::Block
                        && self.comment_roles(comment).is_empty()
                        && !self.comment_is_jsdoc_binding(comment)
                })
            {
                return SuperclassComments::BeforeBody;
            }
        }
        SuperclassComments::Operand
    }

    /// Callee and receiver gaps contribute to heritage layout. Inside the
    /// child delimiters, the argument list or computed lookup owns its layout.
    #[cold]
    fn superclass_has_operand_comments(
        &self,
        mut expression: Expr,
        mut comments: &[Comment],
    ) -> bool {
        let ast = self.ast;
        while let Some(first) = comments.first() {
            let (head, types, opener) = match ast.expr_data(expression) {
                ExprData::CallExpression(call) => (
                    call.callee(ast),
                    call.type_arguments(ast),
                    (!call.arguments(ast).is_empty()).then_some(b'('),
                ),
                ExprData::MemberExpression(member) => (
                    member.object(ast),
                    None,
                    member.computed(ast).then_some(b'['),
                ),
                ExprData::TsInstantiationExpression(node) => {
                    (node.expression(ast), Some(node.type_arguments(ast)), None)
                }
                ExprData::ParenthesizedExpression(node) => (node.expression(ast), None, None),
                ExprData::ChainExpression(node) => (node.expression(ast), None, None),
                ExprData::TsNonNullExpression(node) => (node.expression(ast), None, None),
                _ => return true,
            };
            let head_span = head.span(ast);
            if first.span.start < head_span.start {
                return true;
            }
            let split = comments.partition_point(|comment| comment.span.end <= head_span.end);
            let (head_comments, mut suffix) = comments.split_at(split);
            let mut end = head_span.end;
            if let Some(types) = types {
                let types = types.span(ast);
                if suffix
                    .first()
                    .is_some_and(|comment| types.start <= comment.span.start)
                {
                    end = types.end;
                    suffix = &suffix[suffix.partition_point(|comment| comment.span.end <= end)..];
                }
            }
            // The first comment sees only punctuation and whitespace since
            // its preceding operand, so a delimiter here belongs to this suffix.
            if suffix.first().is_some_and(|comment| {
                opener.is_none_or(|opener| {
                    !self
                        .source(Span::new(end, comment.span.start))
                        .as_bytes()
                        .contains(&opener)
                })
            }) {
                return true;
            }
            expression = head;
            comments = head_comments;
        }
        false
    }

    fn format_class_heritage(
        &mut self,
        heritage: SourceClassHeritage<'ast>,
        layout: HeritageLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_heritage_clause(
            heritage.prefix,
            "extends",
            layout,
            writer,
            |formatter, writer| {
                if heritage.separate_superclass {
                    // A raw `extends` can be adjacent to a removed operand pair.
                    writer.space();
                }
                let context = ExpressionContext::at(ExpressionPosition::Superclass)
                    .with_content_mode(heritage.mode);
                let context = if heritage.arguments.is_some() {
                    context.with_tail_owner(TailOwner::ParentOperation)
                } else {
                    context
                };
                let format_superclass = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                    formatter.format_expression(heritage.expression, context, writer)
                };
                // This frame keeps a released tail on its superclass line and
                // before the type arguments or class body.
                let recorded = if let SuperclassComments::EnclosedTail(opening) = heritage.comments
                {
                    let (superclass, tail) =
                        writer.record_with_value(|writer| format_superclass(formatter, writer))?;
                    if tail.is_some() {
                        writer.text("(");
                        writer.indent(|writer| {
                            opening.write(writer, FlatSeparator::Empty, |_| {});
                            writer.write_fragment(superclass);
                            formatter.format_operand_tail_on_source_lines(tail, writer)
                        })?;
                        writer.hard_line();
                        writer.text(")");
                        if let Some(arguments) = heritage.arguments {
                            formatter.format_expression_type_arguments(&arguments, None, writer)?;
                        }
                        return Ok(None);
                    }
                    Some((superclass, tail))
                } else {
                    None
                };
                // An interior line comment can trigger recording without a
                // released tail. The caller still owns the superclass layout.
                let write_superclass =
                    |formatter: &mut Self, writer: &mut Writer<'ast>| match recorded {
                        Some((superclass, tail)) => {
                            writer.write_fragment(superclass);
                            Ok(tail)
                        }
                        None => format_superclass(formatter, writer),
                    };
                let tail = if matches!(heritage.caller, ClassCaller::Assignment)
                    && heritage.mode == ContentMode::Formatted
                    && !formatter
                        .diagnostic_range_is_sensitive(heritage.expression.span(formatter.ast))
                {
                    writer.group(false, |writer| {
                        writer.if_break("(");
                        let tail = writer.indent(|writer| {
                            writer.soft_line();
                            write_superclass(formatter, writer)
                        })?;
                        writer.soft_line();
                        writer.if_break(")");
                        Ok::<_, FormatError>(tail)
                    })?
                } else {
                    write_superclass(formatter, writer)?
                };
                if let Some(arguments) = heritage.arguments {
                    formatter.format_expression_type_arguments(&arguments, tail, writer)?;
                } else if matches!(heritage.comments, SuperclassComments::BeforeBody) {
                    return Ok(tail);
                } else {
                    formatter.format_operand_tail_on_source_lines(tail, writer)?;
                }
                Ok(None)
            },
        )
    }

    fn format_class_implements(
        &mut self,
        list: SourceClassImplements<'ast>,
        layout: HeritageLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let items = std::iter::once(list.first)
            .chain(
                list.remaining
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id)),
            )
            .map(|node| HeritageItem {
                span: node.span(ast),
                expression: node.expression(ast),
                arguments: node.type_arguments(ast),
            });
        self.format_heritage_clause(
            list.prefix,
            "implements",
            layout,
            writer,
            |formatter, writer| {
                formatter.format_heritage_items(items, list.first_mode, list.end, writer)
            },
        )
    }

    pub(in crate::formatter) fn class_body_first_member(
        &self,
        body: ClassBody,
    ) -> Option<ClassElement> {
        body.body(self.ast)
            .first()
            .map(|id| self.ast.get_node_in_sub_range(id))
    }

    // Members sharing the opener's line can otherwise displace the covered line
    // after a directive in the header.
    fn class_opening_source_end(&self, body: ClassBody) -> Option<u32> {
        if !self.has_lint_line_directives() {
            return None;
        }
        let line = self.lint_marker_suffix_at(body.span(self.ast).start)?;
        let first = self.class_body_first_member(body)?.span(self.ast);
        (first.start < line.end).then_some(line.end)
    }

    fn format_class_body(
        &mut self,
        body: ClassBody,
        mode: ContentMode,
        incoming: Option<IncomingClassMember>,
        opening_source_end: Option<u32>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = body.span(ast);
        if mode == ContentMode::Verbatim {
            return self.format_remaining_verbatim(span, writer);
        }
        let content = Span::new(span.start + 1, span.end - 1);
        let quoting = self.property_group_quoting(|| {
            body.body(ast).iter().any(|id| {
                let member = ast.get_node_in_sub_range(id);
                self.class_member_key(member)
                    .is_some_and(|(key, computed, context)| {
                        self.property_key_requires_quotes(key, computed, context)
                    })
            })
        });
        let mut members = body
            .body(ast)
            .iter()
            .skip(1)
            .map(|id| ast.get_node_in_sub_range(id))
            .peekable();
        let Some(first) = self.class_body_first_member(body) else {
            let comments = self.source_comments_in_range(content);
            if self.content_mode(comments) == ContentMode::Verbatim {
                return self.format_verbatim_with_comments(span, comments, writer);
            }
            let comments = self.comments.pending_suffix(comments);
            writer.text("{");
            if !comments.is_empty() {
                writer.indent(|writer| {
                    let layout = if let Some(opening) =
                        self.lint_opening_constraint(content.start, content.end)
                    {
                        opening.write(writer, FlatSeparator::Space, Writer::hard_line);
                        CommentRunLayout::Source
                    } else {
                        writer.hard_line();
                        CommentRunLayout::Lines
                    };
                    self.comments.claim(comments)?;
                    self.format_comment_run(comments, layout, writer)
                })?;
                writer.hard_line();
            }
            writer.text("}");
            return Ok(());
        };
        let first_span = first.span(ast);
        let leading = self.source_comments_in_range(Span::new(content.start, first_span.start));
        let leading_start = leading
            .first()
            .map_or(content.start, |comment| comment.span.start);
        let binding = self.comment_binding(
            leading,
            Span::new(leading_start, first_span.start),
            Some(first_span),
        );
        let source_adjacent = leading.last().is_some_and(|comment| {
            comment.span.end <= first_span.start
                && self
                    .source(Span::new(comment.span.end, first_span.start))
                    .chars()
                    .all(is_source_whitespace)
        });
        let gap = if source_adjacent {
            PreparedHeadGap::source_adjacent(leading, HeadGapPlacement::OwnLine, first_span.start)
        } else {
            PreparedHeadGap::new(leading, HeadGapPlacement::OwnLine)
        };
        let source_bound = opening_source_end.is_some()
            || self.lint_line_intersects(Span::new(content.start, first_span.start));
        let head = NodeHead {
            comments: leading,
            content_start: first_span.start,
            layout: if source_bound {
                CommentRunLayout::Source
            } else {
                CommentRunLayout::Leading(first_span.start)
            },
            gap_end: (source_adjacent || source_bound).then_some(first_span.start),
        };
        let head = if !source_bound && let Some(gaps) = PreparedHeadGaps::new(None, gap, false) {
            gaps.apply(head, binding, source_adjacent)
        } else {
            head
        };
        let first_mode = if opening_source_end.is_some()
            || incoming
                .is_some_and(|target| target.node == first && target.mode == ContentMode::Verbatim)
            || self.content_mode(leading) == ContentMode::Verbatim
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        };
        let mut current = self.prepare_class_member(
            first,
            members.peek().copied(),
            content.end,
            first_mode,
            quoting,
        )?;
        writer.text("{");
        let opening = if opening_source_end.is_some() {
            LineConstraint::SameLine
        } else if source_bound
            && let Some(opening) = self.lint_opening_constraint(content.start, first_span.start)
        {
            opening
        } else {
            self.opening_line_constraint(content)
        };
        let end = writer.indent(|writer| {
            opening.write(writer, FlatSeparator::Space, Writer::hard_line);
            self.format_class_member_head(head, writer)?;
            loop {
                let next = members
                    .next()
                    .map(|node| {
                        let mode =
                            if opening_source_end.is_some_and(|end| node.span(ast).start < end) {
                                ContentMode::Verbatim
                            } else {
                                current
                                    .sibling
                                    .as_ref()
                                    .map_or(ContentMode::Formatted, |source| source.following)
                            };
                        self.prepare_class_member(
                            node,
                            members.peek().copied(),
                            content.end,
                            mode,
                            self.class_member_quoting_after(&current, node, quoting),
                        )
                    })
                    .transpose()?;
                let node_span = current.span;
                let next_span = next.as_ref().map(|next| next.span);
                let gap = Span::new(
                    node_span.end,
                    next_span.map_or(content.end, |span| span.start),
                );
                // The class closer owns the whitespace after the last trailing comment.
                let lint_gap = if next.is_none() && self.has_lint_line_directives() {
                    let source = self.source(gap).trim_end_matches(is_source_whitespace);
                    Span::new(gap.start, gap.start + source.len() as u32)
                } else {
                    gap
                };
                let covered = self.lint_line_intersects(lint_gap)
                    || next.is_some()
                        && (opening_source_end.is_some_and(|end| gap.start <= end)
                            || gap.start == gap.end
                                && gap.start > 0
                                && (gap.end as usize) < ast.source().len()
                                && self
                                    .lint_line_intersects(Span::new(gap.start - 1, gap.end + 1)));
                let layout = if current.sibling.is_none() && !covered {
                    ClassMemberBoundaryLayout::Formatted(
                        self.prepare_class_member_gap(gap, next_span),
                    )
                } else {
                    let mut source = self.prepare_delimited_source_gap(
                        gap,
                        if next.is_some() {
                            DelimitedFollowing::Node
                        } else {
                            DelimitedFollowing::End
                        },
                    );
                    if covered && next.is_some() {
                        source.following = self.source_line_constraint(source.end, gap.end);
                    }
                    ClassMemberBoundaryLayout::Source(source)
                };
                let boundary = ClassMemberBoundary {
                    following: next.is_some(),
                    layout,
                };
                if !matches!(current.content, ClassMemberContent::Verbatim(_)) {
                    if let Some(head) = current.removed {
                        self.format_removed_decorator_head(head, writer)?;
                    }
                    if let Some(prefix) = current.decorators {
                        self.format_decorators(
                            prefix,
                            DecoratorLayout::Member,
                            current.core_start,
                            writer,
                        )?;
                    }
                }
                let terminal = self.format_class_member(
                    current.content,
                    node_span,
                    next.as_ref(),
                    &boundary,
                    writer,
                )?;
                let end = self.format_class_member_boundary(boundary, terminal, writer)?;
                let Some(next) = next else {
                    return Ok::<_, FormatError>(end);
                };
                current = next;
            }
        })?;
        if end.1 == ClassMemberEnd::LineComment {
            writer.hard_line();
        } else {
            let closing = self.line_constraint(end.0, content.end);
            let closing =
                if opening_source_end.is_some() && closing == LineConstraint::Unconstrained {
                    self.lint_closing_constraint(end.0, content.end)
                        .unwrap_or(closing)
                } else {
                    closing
                };
            closing.write(writer, FlatSeparator::Space, Writer::hard_line);
        }
        writer.text("}");
        Ok(())
    }

    fn format_class_member_head(
        &mut self,
        mut head: NodeHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        head.comments = self.comments.pending_suffix(head.comments);
        self.comments.claim(head.comments)?;
        self.format_node_head(head, ExpressionStart::None, writer)?;
        Ok(())
    }

    fn prepare_class_member_gap(&self, gap: Span, next: Option<Span>) -> ClassMemberGap<'ast> {
        let comments = self.source_comments_in_range(gap);
        let (trailing, leading) = if next.is_some() {
            self.split_separator_comments(comments, 0, gap.start, Some(gap.end))
        } else {
            (comments, &[][..])
        };
        let leading_start = leading
            .first()
            .map_or(gap.end, |comment| comment.span.start);
        let trailing = self.prepare_comment_boundary(trailing, gap.start, leading_start);
        let blank_before = next.is_some()
            && self.line_constraint(trailing.end(), leading_start) == LineConstraint::Unconstrained
            && self.next_line_is_empty(trailing.end(), leading_start);
        let leading = next.map(|target| {
            let source_bound = !matches!(
                self.comment_binding(leading, Span::new(trailing.end(), gap.end), Some(target)),
                CommentBinding::Unbound
            );
            let own_line = leading
                .first()
                .is_some_and(|comment| self.layout_position_starts_line(comment.span.start))
                && leading
                    .last()
                    .is_some_and(|comment| self.line_breaks(comment.span.end, target.start) != 0);
            let source_layout = source_bound || own_line;
            NodeHead {
                comments: leading,
                content_start: target.start,
                layout: if source_layout {
                    CommentRunLayout::Source
                } else {
                    CommentRunLayout::Leading(target.start)
                },
                gap_end: source_layout.then_some(target.start),
            }
        });
        ClassMemberGap {
            trailing,
            leading,
            blank_before,
        }
    }

    fn format_class_member_boundary(
        &mut self,
        boundary: ClassMemberBoundary<'ast>,
        output: ClassMemberOutput<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(u32, ClassMemberEnd), FormatError> {
        let following = boundary.following;
        let ClassMemberOutput {
            end: terminal,
            pending,
            punctuation_tail,
        } = output;
        match boundary.layout {
            ClassMemberBoundaryLayout::Formatted(gap) => {
                if let Some(operator) = punctuation_tail {
                    let pending = self.capture_expression_tail(
                        Span::new(operator.source_end, gap.trailing.end()),
                        pending,
                    )?;
                    let adjacency = self.format_punctuation_tail_with_pending(
                        operator.packet,
                        pending,
                        writer,
                    )?;
                    let terminal = if adjacency.ends_in_line_comment() {
                        ClassMemberEnd::LineComment
                    } else {
                        ClassMemberEnd::Token
                    };
                    let Some(head) = gap.leading else {
                        return Ok((gap.trailing.end(), terminal));
                    };
                    let separation = gap.trailing.gap();
                    if adjacency.ends_in_line_comment() && !separation.requires_line() {
                        writer.hard_line();
                    } else {
                        separation.constraint().write(
                            writer,
                            FlatSeparator::Space,
                            Writer::hard_line,
                        );
                    }
                    if gap.blank_before {
                        writer.hard_line();
                    }
                    let end = head
                        .comments
                        .last()
                        .map_or(gap.trailing.end(), |comment| comment.span.end);
                    self.format_class_member_head(head, writer)?;
                    return Ok((end, ClassMemberEnd::Token));
                }
                debug_assert!(pending.is_none());
                let trailing = gap.trailing.pending(&self.comments);
                if terminal == ClassMemberEnd::LineComment && (following || !trailing.is_empty()) {
                    writer.hard_line();
                    self.format_comment_boundary_after_separator(&trailing, writer)?;
                } else {
                    self.format_comment_boundary(&trailing, writer)?;
                }
                let Some(head) = gap.leading else {
                    let end = match gap.trailing.comments().last() {
                        Some(comment) if comment.kind == CommentKind::Line => {
                            ClassMemberEnd::LineComment
                        }
                        Some(_) => ClassMemberEnd::Token,
                        None => terminal,
                    };
                    return Ok((gap.trailing.end(), end));
                };
                if terminal != ClassMemberEnd::LineComment || !gap.trailing.is_empty() {
                    gap.trailing.line_constraint().write(
                        writer,
                        FlatSeparator::Space,
                        Writer::hard_line,
                    );
                }
                if gap.blank_before {
                    writer.hard_line();
                }
                let end = head
                    .comments
                    .last()
                    .map_or(gap.trailing.end(), |comment| comment.span.end);
                self.format_class_member_head(head, writer)?;
                Ok((end, ClassMemberEnd::Token))
            }
            ClassMemberBoundaryLayout::Source(mut gap) => {
                debug_assert!(pending.is_none() && punctuation_tail.is_none());
                let has_content = gap.source.start != gap.source.end;
                let supplied = terminal == ClassMemberEnd::LineComment
                    && (following || has_content)
                    && !gap.leading_line;
                if supplied {
                    self.start_source_gap_on_new_line(&mut gap, writer);
                }
                let gap = self.format_prepared_delimited_source_gap(gap, writer)?;
                if following && (!supplied || has_content) {
                    gap.following
                        .write(writer, FlatSeparator::Space, Writer::hard_line);
                }
                let end = if gap.ends_in_line_comment {
                    ClassMemberEnd::LineComment
                } else if has_content {
                    ClassMemberEnd::Token
                } else {
                    terminal
                };
                Ok((gap.end, end))
            }
        }
    }

    fn prepare_class_member(
        &self,
        node: ClassElement,
        following: Option<ClassElement>,
        end: u32,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
    ) -> Result<PreparedClassMember<'ast>, FormatError> {
        let ast = self.ast;
        let native = node.span(ast);
        let decorators = self.member_decorators(node);
        let span = decorators.map_or(native, |prefix| prefix.envelope);
        let sibling = self.delimited_suppression(
            span,
            following.map_or(end, |node| node.span(ast).start),
            if following.is_some() {
                DelimitedFollowing::Node
            } else {
                DelimitedFollowing::End
            },
        );
        let member = ast.class_element_data(node);
        // Real bodies and signatures handle their coverage independently.
        let lint_mode = match member {
            ClassElementData::MethodDefinition(_) | ClassElementData::StaticBlock(_) => false,
            ClassElementData::PropertyDefinition(_) => self.lint_line_intersects(span),
            _ => self.lint_line_at(span.start).is_some(),
        };
        let mode = if mode == ContentMode::Verbatim
            || lint_mode
            || sibling
                .as_ref()
                .and_then(|source| source.preceding)
                .is_some()
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        };
        if mode == ContentMode::Verbatim {
            let terminal = match member {
                ClassElementData::PropertyDefinition(field) if !lint_mode => {
                    self.verbatim_field_terminal(field, span, following, quoting)?
                }
                _ => ClassMemberTerminal::Source(span),
            };
            return Ok(PreparedClassMember {
                node,
                span,
                decorators,
                removed: None,
                core_start: native.start,
                content: ClassMemberContent::Verbatim(terminal),
                sibling,
            });
        }
        let displaced = decorators.is_none() && self.source_starts_decorator(native);
        let core_start = if decorators.is_some() || displaced {
            let owner = ClassMemberPrefixOwner::from_element(member);
            let limit = owner.map_or(native.end, |owner| {
                let (key, _) = owner.property_key(ast);
                key.span(ast).start
            });
            let start = match decorators {
                Some(prefix) => self.decorator_core_start(prefix, native, limit)?,
                None => self.removed_member_core_start(native, limit),
            };
            owner
                .and_then(|owner| owner.plain_key_start(ast))
                .unwrap_or(start)
        } else {
            native.start
        };
        let removed = if displaced {
            self.removed_decorator_head(native, core_start)?
        } else {
            None
        };
        let content = match member {
            ClassElementData::MethodDefinition(method) => ClassMemberContent::Method(
                self.source_method_header_at(MethodOwner::Class(method), core_start, quoting)?,
            ),
            ClassElementData::TsMethodDefinition(method) => {
                self.source_bodyless_class_method(method, sibling, core_start, quoting)?
            }
            ClassElementData::PropertyDefinition(field) => {
                match self.source_class_field(field, sibling, core_start, quoting, following)? {
                    Some(field) => ClassMemberContent::Field(field),
                    None => ClassMemberContent::Verbatim(ClassMemberTerminal::Source(span)),
                }
            }
            ClassElementData::StaticBlock(block) => {
                ClassMemberContent::Static(self.source_static_block(block)?)
            }
            ClassElementData::TsIndexSignature(index) => {
                ClassMemberContent::Index(self.source_class_index_signature(index, sibling)?)
            }
        };
        Ok(PreparedClassMember {
            node,
            span,
            decorators,
            removed,
            core_start,
            content,
            sibling,
        })
    }

    fn format_class_member(
        &mut self,
        content: ClassMemberContent<'ast>,
        span: Span,
        following: Option<&PreparedClassMember<'ast>>,
        boundary: &ClassMemberBoundary<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<ClassMemberOutput<'ast>, FormatError> {
        match content {
            ClassMemberContent::Verbatim(terminal) => {
                if let ClassMemberTerminal::Canonical { span: tail, .. } = terminal {
                    self.format_remaining_verbatim(Span::new(span.start, tail.start), writer)?;
                }
                return self.format_class_member_terminal(
                    terminal, None, None, following, boundary, writer,
                );
            }
            ClassMemberContent::Method(header) => self.format_method_header(header, writer)?,
            ClassMemberContent::Bodyless(method) => {
                return self.format_bodyless_class_method(method, boundary, writer);
            }
            ClassMemberContent::BodylessValue { prefix, value } => {
                let end = prefix.end(self.ast);
                self.format_method_key_prefix(prefix, writer)?;
                self.format_source_token_gap(end, value.span(self.ast).start, false, writer)?;
                return self
                    .format_class_member_source(value.span(self.ast), writer)
                    .map(Into::into);
            }
            ClassMemberContent::Field(field) => {
                return self.format_class_field(field, following, boundary, writer);
            }
            ClassMemberContent::Static(block) => self.format_static_block(block, writer)?,
            ClassMemberContent::Index(index) => {
                let tail = self.format_index_signature(index.signature, writer)?;
                return self.format_class_member_terminal(
                    index.terminal,
                    tail,
                    None,
                    None,
                    boundary,
                    writer,
                );
            }
        }
        Ok(ClassMemberEnd::Token.into())
    }

    fn source_bodyless_class_method(
        &self,
        node: TsMethodDefinition,
        sibling: Option<DelimitedSuppression>,
        core_start: u32,
        quoting: PropertyKeyQuoting,
    ) -> Result<ClassMemberContent<'ast>, FormatError> {
        let ast = self.ast;
        let function = node.value(ast);
        let kind = node.kind(ast);
        if (node.optional(ast) || function.r#async(ast)) && kind != MethodDefinitionKind::Method
            || function.generator(ast)
        {
            return Err(self.unsupported("typed or decorated bodyless class method", node));
        }
        if kind != MethodDefinitionKind::Method {
            if function.type_parameters(ast).is_some()
                || (kind != MethodDefinitionKind::Get && function.return_type(ast).is_some())
            {
                return Err(self.unsupported("typed accessor or constructor header", function));
            }
            if function.this_param(ast).is_some() {
                return Err(self.unsupported("typed function", function));
            }
        }
        let mut source = self.source_bodyless_signature(function);
        let mut prefix = self.source_bodyless_method_prefix(
            node,
            source.header_start(ast),
            source.generic.is_some(),
            core_start,
            quoting,
        )?;
        source.set_leading_mode(prefix.following_mode);
        if self.bodyless_empty_parameters_are_verbatim(&source) {
            return Ok(ClassMemberContent::BodylessValue {
                prefix,
                value: source.node,
            });
        }
        let signature = self.prepare_bodyless_signature_suffix(
            source,
            prefix.end(ast),
            Some(SignaturePreceding::Key(prefix.key)),
            prefix.key_mode,
        )?;
        prefix.key_mode = self.method_key_mode(&prefix, signature.preceding_mode);
        let internal = Span::new(signature.content_end, node.span(ast).end);
        let result = function
            .return_type(ast)
            .map(|annotation| annotation.type_annotation(ast));
        let (terminal, _) = self.prepare_typed_class_member_terminal(internal, sibling, result);
        Ok(ClassMemberContent::Bodyless(SourceBodylessClassMethod {
            prefix,
            signature,
            terminal,
        }))
    }

    fn format_bodyless_class_method(
        &mut self,
        method: SourceBodylessClassMethod<'ast>,
        boundary: &ClassMemberBoundary<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<ClassMemberOutput<'ast>, FormatError> {
        let tail = writer.group(false, |writer| {
            self.format_method_key_prefix(method.prefix, writer)?;
            self.format_bodyless_signature_suffix(method.signature, writer)
        })?;
        self.format_class_member_terminal(method.terminal, tail, None, None, boundary, writer)
    }

    fn source_class_index_signature(
        &self,
        node: TsIndexSignature,
        sibling: Option<DelimitedSuppression>,
    ) -> Result<SourceClassIndexSignature<'ast>, FormatError> {
        let mut signature = self.prepare_index_signature(node)?;
        let internal = Span::new(signature.content_end(), node.span(self.ast).end);
        let result = node.type_annotation(self.ast).type_annotation(self.ast);
        let (terminal, mode) =
            self.prepare_typed_class_member_terminal(internal, sibling, Some(result));
        if mode == ContentMode::Verbatim {
            signature.protect_result_type();
        }
        Ok(SourceClassIndexSignature {
            signature,
            terminal,
        })
    }

    fn prepare_typed_class_member_terminal(
        &self,
        internal: Span,
        sibling: Option<DelimitedSuppression>,
        result: Option<TsType>,
    ) -> (ClassMemberTerminal, ContentMode) {
        let comments = self.source_comments_in_range(internal);
        let mode = if self.has_suppression {
            self.content_mode(comments)
        } else {
            ContentMode::Formatted
        };
        let source_terminal = mode == ContentMode::Verbatim
            || sibling.is_some() && self.find_token(internal, comments, ";").is_some();
        let terminal = if source_terminal {
            ClassMemberTerminal::Source(internal)
        } else {
            ClassMemberTerminal::Canonical {
                span: internal,
                separator: MemberSeparator::select(
                    MemberBody::Class,
                    self.options.semicolons,
                    false,
                    MemberSeparator::needs_requirement(self.options.semicolons)
                        && result.is_some_and(|node| type_requires_terminator(node, self.ast)),
                ),
            }
        };
        (terminal, mode)
    }

    fn format_class_member_terminal(
        &mut self,
        terminal: ClassMemberTerminal,
        tail: Option<ExpressionTail<'ast>>,
        punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
        following: Option<&PreparedClassMember<'ast>>,
        boundary: &ClassMemberBoundary<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<ClassMemberOutput<'ast>, FormatError> {
        match terminal {
            ClassMemberTerminal::Canonical { span, separator } => {
                let (tail, end) = if punctuation_tail.is_some() {
                    (tail, ClassMemberEnd::LineComment)
                } else {
                    let tail = self.capture_expression_tail(span, tail)?;
                    let end = if tail.as_ref().is_some_and(|tail| {
                        tail.comments
                            .last()
                            .is_some_and(|comment| comment.kind == CommentKind::Line)
                    }) {
                        ClassMemberEnd::LineComment
                    } else {
                        ClassMemberEnd::Token
                    };
                    (tail, end)
                };
                let separator = if matches!(separator, MemberSeparator::Semicolon) {
                    separator
                } else {
                    separator.require_if(
                        following
                            .is_some_and(|member| self.class_member_needs_field_separator(member))
                            || boundary.requires_terminator(end),
                    )
                };
                separator.write(writer);
                if let Some(operator) = punctuation_tail {
                    return Ok(ClassMemberOutput {
                        end,
                        pending: tail,
                        punctuation_tail: Some(ClassOperatorTail {
                            source_end: span.start,
                            packet: operator,
                        }),
                    });
                }
                self.format_expression_tail(tail, writer)?;
                Ok(end.into())
            }
            ClassMemberTerminal::Source(span) => {
                debug_assert!(punctuation_tail.is_none());
                self.format_source_class_member_terminal(span, tail, writer)
                    .map(Into::into)
            }
        }
    }

    fn format_source_class_member_terminal(
        &mut self,
        span: Span,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ClassMemberEnd, FormatError> {
        // A child can leave pending trivia before this actual terminal.
        // Comments inside the terminal stay with its source punctuation.
        let before = tail.and_then(|tail| {
            let count = tail
                .comments
                .partition_point(|comment| comment.span.end <= span.start);
            (!tail.comments[..count].is_empty()).then_some(ExpressionTail {
                source_end: tail.source_end,
                comments: &tail.comments[..count],
            })
        });
        let own_line = before
            .as_ref()
            .is_some_and(|tail| self.comment_run_has_own_line_tail(tail.comments, tail.source_end));
        let pending_line = before.as_ref().is_some_and(|tail| {
            tail.comments
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
        }) && !own_line
            && self.source_line_breaks(span.start, span.end) == 0;
        self.format_expression_tail(before, writer)?;
        if own_line {
            let source = self.source(span);
            let whitespace_end =
                span.end - source.trim_start_matches(is_source_whitespace).len() as u32;
            if self.line_breaks(span.start, whitespace_end) == 0 {
                writer.hard_line();
            }
        }
        let end = self.format_class_member_source(span, writer)?;
        Ok(if pending_line {
            ClassMemberEnd::LineComment
        } else {
            end
        })
    }

    fn format_class_member_source(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<ClassMemberEnd, FormatError> {
        let comments = self.source_comments_in_range(span);
        let end = if comments.last().is_some_and(|comment| {
            comment.kind == CommentKind::Line
                && self
                    .source(Span::new(comment.span.end, span.end))
                    .chars()
                    .all(super::source::is_source_horizontal_whitespace)
        }) {
            ClassMemberEnd::LineComment
        } else {
            ClassMemberEnd::Token
        };
        let (start, _) = self.claim_source_gap(span, writer)?;
        writer.literal_text(self.source(Span::new(start, span.end)));
        Ok(end)
    }

    /// Ignoring the field preserves its body. The class still owns the separator,
    /// unless the separator itself falls under a directive.
    fn verbatim_field_terminal(
        &self,
        field: PropertyDefinition,
        span: Span,
        following: Option<ClassElement>,
        quoting: PropertyKeyQuoting,
    ) -> Result<ClassMemberTerminal, FormatError> {
        let ast = self.ast;
        let end = if let Some(value) = field.value(ast) {
            value.span(ast).end
        } else if let Some(annotation) = field.type_annotation(ast) {
            annotation.span(ast).end
        } else {
            let key_end = field.key(ast).span(ast).end;
            if let Some(suffix) = self.source_field_suffix(field, key_end, span.end)? {
                suffix.end
            } else if field.computed(ast) {
                self.find_source_token(Span::new(key_end, span.end), "]")
                    .ok_or_else(|| self.unsupported("computed field closing boundary", field))?
                    + 1
            } else {
                key_end
            }
        };
        let tail = Span::new(end, span.end);
        if self.has_suppression_in(tail) || self.diagnostic_range_is_sensitive(tail) {
            return Ok(ClassMemberTerminal::Source(span));
        }
        let separator =
            self.class_field_separator(field, ContentMode::Verbatim, following, quoting);
        let requires_fence = following.is_some()
            && matches!(separator, MemberSeparator::Omit)
            && field
                .value(ast)
                .is_some_and(|value| raw_expression_has_open_type_end(value, ast));
        Ok(ClassMemberTerminal::Canonical {
            span: tail,
            separator: separator.require_if(requires_fence),
        })
    }

    fn class_field_separator(
        &self,
        field: PropertyDefinition,
        key_mode: ContentMode,
        following: Option<ClassElement>,
        quoting: PropertyKeyQuoting,
    ) -> MemberSeparator {
        let ast = self.ast;
        let required = MemberSeparator::needs_requirement(self.options.semicolons)
            && field.value(ast).is_none()
            && match field.type_annotation(ast) {
                Some(annotation) => type_requires_terminator(annotation.type_annotation(ast), ast),
                None => {
                    !field.optional(ast)
                        && !field.definite(ast)
                        && !field.computed(ast)
                        && self.class_field_name_needs_separator(
                            self.property_key_identifier(
                                field.key(ast),
                                ClassMemberPrefixOwner::Field(field).key_context(ast),
                                key_mode,
                                quoting,
                            ),
                            following,
                            quoting,
                        )
                }
            };
        MemberSeparator::select(
            MemberBody::Class,
            self.options.semicolons,
            following.is_some(),
            required,
        )
    }

    fn source_class_field(
        &self,
        node: PropertyDefinition,
        source_sibling: Option<DelimitedSuppression>,
        core_start: u32,
        quoting: PropertyKeyQuoting,
        following: Option<ClassElement>,
    ) -> Result<Option<SourceClassField<'ast>>, FormatError> {
        let ast = self.ast;
        // TypeScript checks initialization of identifier fields and accessors, but
        // skips quoted declarations. Keep the original key kind in both directions.
        let quoting = if ast.lang().is_typescript()
            && self.options.quote_properties == QuoteProperties::Consistent
        {
            PropertyKeyQuoting::Preserve
        } else {
            quoting
        };
        let span = node.span(ast);
        let key = node.key(ast);
        let key_span = key.span(ast);
        let parts =
            self.source_class_member_prefix_at(ClassMemberPrefixOwner::Field(node), core_start)?;
        let opening = parts.as_ref().and_then(|parts| parts.opening);
        let accessor = parts.as_ref().and_then(|parts| {
            parts.keyword.map(|(_, span)| {
                if parts.member.is_source() && parts.member.end() > span.start {
                    ClassFieldAccessor::SourcePrefix
                } else {
                    ClassFieldAccessor::Token(span)
                }
            })
        });
        let key_context = ClassMemberPrefixOwner::Field(node).key_context(ast);
        let prefix = parts.map_or_else(
            || ClassMemberPrefix::ordinary(core_start, node.r#static(ast)),
            |parts| parts.member,
        );
        let prefix_end = match accessor {
            Some(ClassFieldAccessor::Token(span)) => span.end,
            _ => prefix.end(),
        };
        let value = node.value(ast);
        let annotation = node.type_annotation(ast);
        let end = value.map_or_else(
            || annotation.map_or(key_span.end, |annotation| annotation.span(ast).end),
            |value| value.span(ast).end,
        );
        let internal = Span::new(end, span.end);
        let semicolon = self.find_source_token(internal, ";");
        let tail_end = semicolon.unwrap_or(span.end);
        let mut key_mode = ContentMode::Formatted;
        let mut right_mode = ContentMode::Formatted;
        let mut annotation_mode = ContentMode::Formatted;
        let mut tail_source = false;
        let mut tail_requires_source_terminal = false;
        let computed = if node.computed(ast) {
            let before = Span::new(prefix_end, key_span.start);
            let opening = match opening {
                Some(opening) => opening,
                None => self
                    .find_source_token(before, "[")
                    .ok_or_else(|| self.unsupported("computed field opening boundary", node))?,
            };
            let after = Span::new(
                key_span.end,
                annotation.map_or_else(
                    || value.map_or(tail_end, |value| value.span(ast).start),
                    |annotation| annotation.span(ast).start,
                ),
            );
            let closing = self
                .find_source_token(after, "]")
                .ok_or_else(|| self.unsupported("computed field closing boundary", node))?;
            Some(Span::new(opening, closing + 1))
        } else {
            None
        };
        let key_start = computed.map_or(key_span.start, |span| span.start);
        let key_end = computed.map_or(key_span.end, |span| span.end);
        let suffix = self.source_field_suffix(node, key_end, tail_end)?;
        if self.has_suppression
            && let Some((marker, _)) = suffix.as_ref().and_then(|suffix| suffix.marker)
        {
            let before = self.source_comments_in_range(Span::new(key_end, marker.start));
            for position in self.suppression_positions(before, marker.start) {
                match position {
                    SuppressionPosition::OwnLine if annotation.is_some() => {
                        annotation_mode = ContentMode::Verbatim;
                    }
                    SuppressionPosition::OwnLine if value.is_some() => {
                        right_mode = ContentMode::Verbatim;
                    }
                    _ => key_mode = ContentMode::Verbatim,
                }
            }
        }
        if self.has_suppression
            && suffix
                .as_ref()
                .is_some_and(|suffix| suffix.marker.is_none())
            && let Some(annotation) = annotation
        {
            let colon = annotation.span(ast).start;
            let before = self.source_comments_in_range(Span::new(key_end, colon));
            if self
                .suppression_positions(before, colon)
                .any(|position| matches!(position, SuppressionPosition::EndOfLine))
            {
                key_mode = ContentMode::Verbatim;
            }
        }
        let left_end = suffix.as_ref().map_or(key_end, |suffix| suffix.end);
        let end = value.map_or(left_end, |value| value.span(ast).end);
        let internal = Span::new(end, span.end);
        if self.has_suppression {
            let tail = self.source_comments_in_range(Span::new(end, tail_end));
            // There is no following child after the value. Blocks and Lines
            // therefore do not share the forward EOL relation used by siblings.
            for (run, placement) in self.suppressed_comment_runs(tail, tail_end) {
                for &comment in run {
                    if !self.has_suppression_in(comment.span) {
                        continue;
                    }
                    let position = if matches!(placement, SuppressionPosition::OwnLine) {
                        SuppressionPosition::OwnLine
                    } else {
                        self.suppression_position(std::slice::from_ref(&comment), tail_end)
                            .unwrap_or(placement)
                    };
                    if matches!(position, SuppressionPosition::Inline) {
                        return Ok(None);
                    }
                    tail_requires_source_terminal |=
                        matches!(position, SuppressionPosition::OwnLine);
                    if value.is_some() {
                        right_mode = ContentMode::Verbatim;
                    } else {
                        key_mode = ContentMode::Verbatim;
                    }
                    tail_source = true;
                }
            }
        }
        if self.has_suppression {
            if self.source_content_mode(Span::new(span.start, key_span.start))
                == ContentMode::Verbatim
            {
                key_mode = ContentMode::Verbatim;
            }
            if let Some(computed) = computed {
                let trailing =
                    self.source_comments_in_range(Span::new(key_span.end, computed.end - 1));
                for position in self.suppression_positions(trailing, computed.end - 1) {
                    match position {
                        SuppressionPosition::OwnLine if annotation.is_some() => {
                            annotation_mode = ContentMode::Verbatim
                        }
                        SuppressionPosition::OwnLine if value.is_some() => {
                            right_mode = ContentMode::Verbatim
                        }
                        _ => key_mode = ContentMode::Verbatim,
                    }
                }
            }
        }
        let mut value_tail_operator_prefix = false;
        let initializer = if let Some(right) = value {
            let right_start = right.span(ast).start;
            let gap = Span::new(left_end, right_start);
            let comments = self.source_comments_in_range(gap);
            let operator = self
                .find_token(gap, comments, "=")
                .ok_or_else(|| self.unsupported("class field initializer boundary", node))?;
            let mut bound_gap = None;
            if self.has_suppression {
                let split = comments.partition_point(|comment| comment.span.end <= operator);
                for position in self.suppression_positions(&comments[..split], operator) {
                    match position {
                        SuppressionPosition::OwnLine => right_mode = ContentMode::Verbatim,
                        _ if annotation.is_some() => annotation_mode = ContentMode::Verbatim,
                        _ => key_mode = ContentMode::Verbatim,
                    }
                    bound_gap = Some(gap);
                }
                for position in self.suppression_positions(&comments[split..], right_start) {
                    match position {
                        SuppressionPosition::EndOfLine => {
                            key_mode = ContentMode::Verbatim;
                            bound_gap = Some(gap);
                        }
                        _ => right_mode = ContentMode::Verbatim,
                    }
                }
            }
            let (layout, literal_continuation) = if let Some(gap) = bound_gap {
                (InitializerLayout::Bound { gap, right_mode }, false)
            } else {
                let content = self.expression_content(right);
                let rhs = self.assignment_rhs(right, &content);
                let source = if tail_source && semicolon.is_some() {
                    InitializerSource::BOUND_VALUE
                } else {
                    InitializerSource::VALUE
                };
                let initializer_context = ExpressionContext::class_field_initializer()
                    .with_tail_owner(TailOwner::ParentOperation)
                    .with_content_mode(right_mode);
                let boundary = self.prepare_initializer_boundary(
                    Span::new(key_start, left_end),
                    &rhs,
                    Span::new(operator, operator + 1),
                    source,
                    initializer_context,
                )?;
                value_tail_operator_prefix = boundary.has_value_tail_operator_prefix();
                let rhs_layout = self.ordinary_rhs_layout(
                    &rhs,
                    ExpressionContext::class_field_initializer()
                        .with_tail_owner(TailOwner::ParentOperation),
                    &boundary,
                );
                let literal_continuation = boundary.mode == ContentMode::Formatted
                    && matches!(rhs_layout, RhsLayout::NeverBreakAfterOperator)
                    && matches!(
                        content.data,
                        ExprData::BooleanLiteral(_) | ExprData::NumericLiteral(_)
                    );
                (
                    InitializerLayout::Formatted {
                        boundary,
                        rhs_layout,
                    },
                    literal_continuation,
                )
            };
            Some(FieldInitializer {
                right,
                layout,
                literal_continuation,
                decorated: !node.decorators(ast).is_empty(),
            })
        } else {
            None
        };
        let suffix = suffix
            .map(|suffix| self.prepare_field_suffix(suffix, annotation_mode))
            .transpose()?;
        if accessor.is_some() {
            key_mode = self.unquoted_key_mode(key, computed, key_context, key_mode, quoting);
        }
        let canonical_value_terminal = value_tail_operator_prefix && !tail_requires_source_terminal;
        // A marker on the next field owns the gap after this separator.
        // Preserve a comment packet that straddles both sides of the separator.
        let terminal = if tail_source && !canonical_value_terminal
            || source_sibling.is_some()
                && semicolon.is_some()
                && self.source_has_comment_in_range(internal)
        {
            ClassMemberTerminal::Source(internal)
        } else {
            ClassMemberTerminal::Canonical {
                span: Span::new(end, tail_end),
                separator: self.class_field_separator(node, key_mode, following, quoting),
            }
        };
        Ok(Some(SourceClassField {
            key,
            computed,
            key_start,
            key_mode,
            prefix,
            accessor,
            key_context,
            quoting,
            suffix,
            initializer,
            terminal,
            source_terminal: semicolon.map(|_| internal),
        }))
    }

    fn source_field_suffix(
        &self,
        node: PropertyDefinition,
        key_end: u32,
        terminal_start: u32,
    ) -> Result<Option<SourceFieldSuffix>, FormatError> {
        let ast = self.ast;
        let annotation = node.type_annotation(ast);
        if !node.optional(ast) && !node.definite(ast) && annotation.is_none() {
            return Ok(None);
        }
        let marker = if node.optional(ast) || node.definite(ast) {
            let gap_end = annotation.map_or_else(
                || {
                    node.value(ast)
                        .map_or(terminal_start, |value| value.span(ast).start)
                },
                |annotation| annotation.span(ast).start,
            );
            let gap = Span::new(key_end, gap_end);
            let token = if node.optional(ast) { "?" } else { "!" };
            let start = self
                .find_source_token(gap, token)
                .ok_or_else(|| self.unsupported("class field suffix marker", node))?;
            Some((Span::new(start, start + 1), token))
        } else {
            None
        };
        let preceding_end = marker.map_or(key_end, |(span, _)| span.end);
        let end = annotation.map_or(preceding_end, |annotation| annotation.span(ast).end);
        Ok(Some(SourceFieldSuffix {
            key_end,
            marker,
            annotation,
            end,
        }))
    }

    fn prepare_field_suffix(
        &self,
        suffix: SourceFieldSuffix,
        annotation_mode: ContentMode,
    ) -> Result<FieldSuffix<'ast>, FormatError> {
        let preceding_end = suffix.marker.map_or(suffix.key_end, |(span, _)| span.end);
        let annotation = suffix
            .annotation
            .map(|annotation| {
                self.prepare_annotation_content_mode(preceding_end, annotation, annotation_mode)
            })
            .transpose()?;
        Ok(FieldSuffix {
            key_end: suffix.key_end,
            marker: suffix.marker,
            annotation,
        })
    }

    fn format_field_suffix(
        &mut self,
        suffix: FieldSuffix<'ast>,
        continuation: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if let Some((marker, token)) = suffix.marker {
            self.format_source_token_gap(suffix.key_end, marker.start, false, writer)?;
            writer.text(token);
        }
        if let Some(annotation) = suffix.annotation {
            if continuation {
                self.format_annotation_content_before_continuation(annotation, writer)
            } else {
                self.format_annotation_content(annotation, writer)
            }
        } else {
            Ok(None)
        }
    }

    fn format_class_field(
        &mut self,
        field: SourceClassField<'ast>,
        following: Option<&PreparedClassMember<'ast>>,
        boundary: &ClassMemberBoundary<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<ClassMemberOutput<'ast>, FormatError> {
        let SourceClassField {
            key,
            computed,
            key_start,
            key_mode,
            prefix,
            accessor,
            key_context,
            quoting,
            suffix,
            initializer,
            mut terminal,
            source_terminal,
        } = field;
        let mut tail = None;
        let mut punctuation_tail = None;
        let write_left = |writer: &mut Writer<'ast>| {
            self.format_class_member_prefix(&prefix, writer)?;
            let prefix_end = if let Some(ClassFieldAccessor::Token(accessor)) = accessor {
                if !prefix.is_formatted() && (prefix.has_modifiers() || prefix.is_source()) {
                    self.format_source_token_gap(
                        prefix.end(),
                        accessor.start,
                        prefix.has_modifiers() || prefix.source_span().is_some(),
                        writer,
                    )?;
                }
                writer.text("accessor");
                accessor.end
            } else {
                prefix.end()
            };
            let leading = self.format_class_member_key_gap(
                &prefix,
                prefix_end,
                key_start,
                computed.is_some(),
                accessor.is_some() || prefix.has_modifiers() && !prefix.is_formatted(),
                writer,
            )?;
            if let Some(span) = computed {
                self.format_computed_property_key(
                    key,
                    span,
                    leading,
                    key_mode,
                    key_context,
                    writer,
                )?;
            } else {
                self.format_static_property_key(key, key_mode, key_context, quoting, writer)?;
            }
            tail = if let Some(suffix) = suffix {
                self.format_field_suffix(suffix, initializer.is_some(), writer)?
            } else {
                None
            };
            Ok::<_, FormatError>(())
        };
        let fixed_left = if initializer.is_none() {
            write_left(writer)?;
            false
        } else if computed.is_some() && key_mode == ContentMode::Formatted {
            !writer.write_with_line_breaks(write_left)?
        } else {
            writer.write_with_clean_text_width(write_left)?.is_some()
        };

        let tail = if let Some(FieldInitializer {
            right,
            mut layout,
            literal_continuation,
            decorated,
        }) = initializer
        {
            // A breakable or decorated field head leaves room for a separate
            // initializer continuation.
            if (!fixed_left || decorated)
                && literal_continuation
                && let InitializerLayout::Formatted { rhs_layout, .. } = &mut layout
            {
                *rhs_layout = RhsLayout::Fluid;
            }
            if fixed_left
                && key_mode == ContentMode::Formatted
                && (computed.is_some() && !decorated
                    || computed.is_none()
                        && matches!(
                            self.ast.property_key_data(key),
                            PropertyKeyData::IdentifierName(_)
                        ))
                && let InitializerLayout::Formatted {
                    boundary,
                    rhs_layout,
                } = &mut layout
            {
                *rhs_layout = self
                    .fixed_left_rhs_layout(
                        self.expression_content(right).data,
                        boundary,
                        *rhs_layout,
                    )
                    .unwrap_or(*rhs_layout);
            }
            self.format_expression_tail(tail, writer)?;
            let left_end = match &layout {
                InitializerLayout::Bound { gap, .. } => gap.start,
                InitializerLayout::Formatted { boundary, .. } => boundary.left_end,
            };
            let output = self.format_initializer_right_with_raw_end(
                left_end,
                right,
                layout,
                ExpressionContext::class_field_initializer()
                    .with_tail_owner(TailOwner::ParentOperation)
                    .with_punctuation_destination(
                        if matches!(terminal, ClassMemberTerminal::Canonical { .. })
                            && boundary.has_formatted_tail_owner()
                        {
                            PunctuationDestination::Terminator
                        } else {
                            PunctuationDestination::Local
                        },
                    )
                    .with_operand_indent(if accessor.is_some() {
                        OperandIndent::Expression
                    } else {
                        OperandIndent::Auto
                    }),
                writer,
            )?;
            punctuation_tail = output.punctuation_tail;
            if boundary.following
                && let (
                    ClassMemberTerminal::Canonical {
                        span,
                        separator: MemberSeparator::Omit,
                    },
                    ExpressionRightEdge::SourceFenceCandidate(raw),
                ) = (&terminal, output.right_edge)
                && right.span(self.ast).start <= raw.span(self.ast).start
                && raw.span(self.ast).end <= right.span(self.ast).end
                && raw.has_open_type_end(self.ast)
            {
                terminal = if let Some(source) =
                    source_terminal.filter(|source| raw.span(self.ast).end <= source.start)
                {
                    ClassMemberTerminal::Source(source)
                } else {
                    ClassMemberTerminal::Canonical {
                        span: *span,
                        separator: MemberSeparator::Semicolon,
                    }
                };
            }
            output.pending
        } else {
            tail
        };
        self.format_class_member_terminal(
            terminal,
            tail,
            punctuation_tail,
            following,
            boundary,
            writer,
        )
    }

    fn class_field_name_needs_separator(
        &self,
        name: Option<&str>,
        following: Option<ClassElement>,
        quoting: PropertyKeyQuoting,
    ) -> bool {
        let ast = self.ast;
        if MemberBody::Class.bare_name_requires_separator(name, following.is_some(), ast.is_ts()) {
            return true;
        }
        if !ast.is_ts() || !matches!(name, Some("default" | "const")) {
            return false;
        }
        let Some(following) = following else {
            return false;
        };
        let decorated = self.member_decorators(following).is_some();
        let next_name = self
            .class_member_key(following)
            .and_then(|(key, computed, context)| {
                (!computed)
                    .then(|| {
                        self.property_key_identifier(key, context, ContentMode::Formatted, quoting)
                    })
                    .flatten()
            });
        ts_member_modifier_needs_separator(name, next_name, decorated)
    }

    fn class_member_quoting_after(
        &self,
        previous: &PreparedClassMember<'ast>,
        next: ClassElement,
        quoting: PropertyKeyQuoting,
    ) -> PropertyKeyQuoting {
        let ast = self.ast;
        if quoting != PropertyKeyQuoting::AsNeeded
            || !matches!(
                previous.content,
                ClassMemberContent::Verbatim(ClassMemberTerminal::Source(_))
            )
            || !matches!(ast.class_element_data(previous.node),
                ClassElementData::PropertyDefinition(field) if field.value(ast).is_some())
            || self.source(previous.span).ends_with(';')
            || self.member_decorators(next).is_some()
        {
            return quoting;
        }
        if let Some((key, false, context)) = self.class_member_key(next)
            && key.span(ast).start == next.span(ast).start
            && let PropertyKeyData::Expr(expression) = ast.property_key_data(key)
            && matches!(ast.expr_data(expression), ExprData::StringLiteral(_))
            && matches!(
                self.property_key_identifier(key, context, ContentMode::Formatted, quoting),
                Some("in" | "instanceof")
            )
        {
            // The quoted key is the grammar boundary for the ignored initializer.
            return PropertyKeyQuoting::Preserve;
        }
        quoting
    }

    fn class_member_key(
        &self,
        member: ClassElement,
    ) -> Option<(PropertyKey, bool, PropertyKeyContext)> {
        let ast = self.ast;
        let owner = ClassMemberPrefixOwner::from_element(ast.class_element_data(member))?;
        let (key, computed) = owner.property_key(ast);
        Some((key, computed, owner.key_context(ast)))
    }

    fn class_member_needs_field_separator(&self, member: &PreparedClassMember<'ast>) -> bool {
        if member.decorators.is_some() {
            return matches!(member.content, ClassMemberContent::Verbatim(_))
                && self.source(member.span).starts_with('[');
        }
        match &member.content {
            ClassMemberContent::Method(header) => header.needs_field_separator(self),
            ClassMemberContent::Bodyless(method) => method.prefix.needs_field_separator(self),
            ClassMemberContent::BodylessValue { prefix, .. } => prefix.needs_field_separator(self),
            ClassMemberContent::Field(field) => {
                if let Some(span) = field.prefix.source_span() {
                    return self.source_class_member_needs_field_separator(span, field.key);
                }
                !field.prefix.has_modifiers()
                    && (field.accessor.is_none() && field.computed.is_some()
                        || matches!(
                            self.property_key_identifier(
                                field.key,
                                field.key_context,
                                field.key_mode,
                                field.quoting
                            ),
                            Some("in" | "instanceof")
                        ))
            }
            ClassMemberContent::Static(_) => false,
            ClassMemberContent::Index(index) => index.signature.starts_with_bracket(),
            ClassMemberContent::Verbatim(_) => {
                let ast = self.ast;
                match ast.class_element_data(member.node) {
                    ClassElementData::TsIndexSignature(index) => {
                        self.source(index.span(ast)).starts_with('[')
                    }
                    element => ClassMemberPrefixOwner::from_element(element).is_some_and(|owner| {
                        let (key, _) = owner.property_key(ast);
                        self.source_class_member_needs_field_separator(member.node.span(ast), key)
                    }),
                }
            }
        }
    }

    fn source_static_block(
        &self,
        node: StaticBlock,
    ) -> Result<SourceStaticBlock<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let first = node
            .body(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .find(|&statement| !matches!(ast.stmt_data(statement), StmtData::EmptyStatement(_)));
        let header = Span::new(
            span.start + 6,
            first.map_or(span.end - 1, |statement| statement.span(ast).start),
        );
        let opening = self
            .find_source_token(header, "{")
            .ok_or_else(|| self.unsupported("static block opening boundary", node))?;
        let braces = Span::new(opening, span.end);
        let mut whole = false;
        let mut incoming = None;
        let comments = self.source_comments_in_range(Span::new(span.start + 6, opening));
        if self.has_suppression {
            if self.content_mode(comments) == ContentMode::Verbatim {
                if let Some(first) = first {
                    incoming = Some(IncomingStatement {
                        span: first.span(ast),
                        mode: ContentMode::Verbatim,
                    });
                } else {
                    whole = true;
                }
            }
            if first.is_none()
                && self.source_content_mode(Span::new(opening + 1, span.end - 1))
                    == ContentMode::Verbatim
            {
                whole = true;
            }
        }
        let boundary = self.prepare_comment_boundary(comments, span.start + 6, opening);
        let gap = if let Some(constraint) =
            self.lint_gap_constraint(boundary.end().saturating_sub(1), opening)
        {
            CommentGap::Source(constraint)
        } else if incoming.is_some() && !matches!(boundary.gap(), CommentGap::LineComment) {
            CommentGap::Source(self.source_line_constraint(boundary.end(), opening))
        } else if let Some(&last) = comments.last()
            && last.kind == CommentKind::Block
        {
            CommentGap::Source(self.comment_gap_after_constraint(last, opening))
        } else {
            boundary.gap()
        };
        Ok(SourceStaticBlock {
            node,
            braces,
            incoming,
            whole,
            boundary,
            gap,
        })
    }

    fn format_static_block(
        &mut self,
        block: SourceStaticBlock<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let SourceStaticBlock {
            node,
            braces,
            incoming,
            whole,
            boundary,
            gap,
        } = block;
        if whole {
            return self.format_remaining_verbatim(node.span(self.ast), writer);
        }
        writer.text("static");
        self.format_comment_boundary(&boundary.pending(&self.comments), writer)?;
        gap.constraint()
            .write(writer, FlatSeparator::Space, Writer::space);
        self.format_static_block_body(node, braces, incoming, writer)
    }
}
