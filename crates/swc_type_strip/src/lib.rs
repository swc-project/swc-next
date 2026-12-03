//! Fixed-width type stripping for the TypeScript `erasableSyntaxOnly` subset.

#![deny(clippy::all)]
#![deny(unused)]

use std::borrow::Cow;

use edit::{EditPlan, FixedSubstitution};
use swc_next_allocator::{Allocator, vec::ArenaVec};
use swc_next_ecma_ast::{
    Accessibility, ArrowFunctionExpression, Ast, AstCtx, BinaryExpression, CallExpression,
    ChainExpression, Class, ClassElement, Decl, DeclData, Decorator, Directive, DoWhileStatement,
    ExportAllDeclaration, ExportDefaultDeclaration, ExportNamedDeclaration, Expr, ExprData,
    ForInStatement, ForOfStatement, ForStatement, FormalParameter, FunctionBody, GetSpan,
    IfStatement, ImportDeclaration, ImportOrExportKind, JsxAttribute, JsxChild, JsxClosingElement,
    JsxOpeningElement, LabeledStatement, LogicalExpression, MemberExpression, MethodDefinition,
    NodeId, Program, PropertyDefinition, PropertyKey, PropertyKeyData, ReturnStatement, Stmt,
    SubRange, TaggedTemplateExpression, ThrowStatement, TsAsExpression, TsClassImplements,
    TsEnumDeclaration, TsExportAssignment, TsFunction, TsGlobalDeclaration,
    TsImportEqualsDeclaration, TsIndexSignature, TsInstantiationExpression, TsInterfaceDeclaration,
    TsMethodDefinition, TsModuleDeclaration, TsNamespaceExportDeclaration, TsNonNullExpression,
    TsParameterProperty, TsSatisfiesExpression, TsThisParameter, TsTypeAliasDeclaration,
    TsTypeAnnotation, TsTypeAssertion, TsTypeParameterDeclaration, TsTypeParameterInstantiation,
    VariableDeclaration, VariableDeclarator, Visit, VisitWith, WhileStatement, WithStatement,
    YieldExpression,
};
pub use swc_next_ecma_ast::{Diagnostic, Label, Lang, Severity, SourceType, Span};
use swc_next_ecma_parser::{
    CommentMode, NoTokenParserConfig, Options as ParserOptions, ParseReturn, Parser, Token,
    TokenTag,
};

use crate::token_cursor::TokenCursor;

mod edit;
mod module;
mod token_cursor;

const UNSUPPORTED_LANG_MESSAGE: &str = "TypeError: Unsupported lang variant";
const TYPE_ASSERTION_HELP: &str = "Use `expr as T` instead.";

/// Kind of TypeScript syntax that [`strip_types`] cannot erase, because it has
/// runtime semantics.
///
/// These are the constructs that TypeScript's `erasableSyntaxOnly` option
/// rejects.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum UnsupportedSyntaxKind {
    /// A non-ambient `enum` or `const enum` declaration.
    Enum,
    /// An instantiated `namespace`, `module`, or `global` declaration.
    Namespace,
    /// An `import =` declaration, including `import type X = ...`.
    ImportEquals,
    /// An `export =` assignment.
    ExportAssignment,
    /// A constructor parameter with an accessibility or `readonly` modifier.
    ParameterProperty,
    /// An angle-bracket type assertion, `<T>expr`.
    TypeAssertion,
}

impl UnsupportedSyntaxKind {
    /// Returns the message of the diagnostic for this kind.
    pub fn message(self) -> &'static str {
        match self {
            Self::Enum => {
                "SyntaxError: TypeScript enum declarations are not supported in type stripping"
            }
            Self::Namespace => {
                "SyntaxError: TypeScript namespace declarations with runtime code are not \
                 supported in type stripping"
            }
            Self::ImportEquals => {
                "SyntaxError: TypeScript `import =` declarations are not supported in type \
                 stripping"
            }
            Self::ExportAssignment => {
                "SyntaxError: TypeScript `export =` assignments are not supported in type stripping"
            }
            Self::ParameterProperty => {
                "SyntaxError: TypeScript parameter properties are not supported in type stripping"
            }
            Self::TypeAssertion => {
                "SyntaxError: TypeScript angle-bracket type assertions are not supported in type \
                 stripping"
            }
        }
    }
}

/// Non-erasable TypeScript syntax that [`strip_types`] reported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnsupportedSyntax {
    /// Kind of the syntax.
    pub kind: UnsupportedSyntaxKind,
    /// Span of the reported diagnostic.
    pub span: Span,
}

/// Options for [`strip_types`].
///
/// Converting from [`ParserOptions`] retains only [`Self::source_type`] and
/// [`Self::lang`]. Converting back enables parenthesized nodes and disables
/// comment collection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Options {
    /// How the source is parsed and evaluated. Defaults to [`SourceType::Module`].
    pub source_type: SourceType,
    /// Language variant of the source.
    ///
    /// Must be [`Lang::Ts`] or [`Lang::Tsx`] (defaults to [`Lang::Js`]).
    /// [`Lang::Tsx`] preserves JSX syntax in the output without lowering it.
    pub lang: Lang,
}

impl From<ParserOptions> for Options {
    fn from(options: ParserOptions) -> Self {
        Self {
            source_type: options.source_type,
            lang: options.lang,
        }
    }
}

impl From<Options> for ParserOptions {
    fn from(options: Options) -> Self {
        Self {
            source_type: options.source_type,
            lang: options.lang,
            preserve_parens: true,
            comments: CommentMode::None,
            ..Self::default()
        }
    }
}

/// Stripped output and diagnostics returned by [`strip_types`].
#[derive(Debug, Eq, PartialEq)]
pub struct StripResult<'source> {
    /// Stripped source with the same UTF-16 length and line layout as the input.
    ///
    /// Borrows the input when no edits are made, including on unsupported [`Lang`]
    /// variants or unrecoverable parse errors.
    pub code: Cow<'source, str>,
    /// Diagnostics in source order.
    ///
    /// Contains parser diagnostics and at most one error for syntax that cannot be
    /// safely erased. When non-empty, [`Self::code`] is recovery output and may not
    /// preserve program semantics.
    pub diagnostics: Vec<Diagnostic>,
    /// Non-erasable syntax reported in [`Self::diagnostics`], if any.
    ///
    /// Its diagnostic has the same span and the message from
    /// [`UnsupportedSyntaxKind::message`].
    pub unsupported_syntax: Option<UnsupportedSyntax>,
}

/// Strips erasable TypeScript syntax from `source` while preserving UTF-16 offsets
/// and line layout.
///
/// Erased spans are replaced with spaces, with minimal `;`, `(`, and `)` adjustments
/// where required to keep the remaining JavaScript syntax valid.
///
/// Only the TypeScript `erasableSyntaxOnly` subset is supported:
/// - Non-erasable constructs (`enum`, instantiated `namespace`/`module`/`global`,
///   parameter properties, `import =`, `export =`, and `<T>` type assertions) are
///   not lowered. Declarations are erased as whole statements, parameter property
///   modifiers and `<T>` prefixes are blanked in place, and a diagnostic is
///   reported.
/// - Stripping is purely syntactic: names are not resolved and `const enum` values
///   are not inlined, so type-only imports and exports must use explicit `type`
///   modifiers.
///
/// [`Options::lang`] must be [`Lang::Ts`] or [`Lang::Tsx`]; [`Lang::Tsx`] preserves
/// JSX syntax without lowering it, and other [`Lang`] variants return `source`
/// unchanged with an error diagnostic.
#[cfg_attr(feature = "benchmarking", inline(never))]
pub fn strip_types(source: &str, options: Options) -> StripResult<'_> {
    let allocator = Allocator::default();
    strip(&allocator, source, options).result
}

/// Output of [`strip_types_in`]: the [`StripResult`] and the parsed AST.
pub struct StripOutput<'source, 'alloc> {
    /// Same result as [`strip_types`] returns for the input.
    pub result: StripResult<'source>,
    /// AST of the input that was stripped.
    ///
    /// The AST is not changed by stripping, so it is the AST of the input, not of
    /// [`StripResult::code`]. It is `None` on unsupported [`Lang`] variants, which
    /// are not parsed. If [`Self::has_parse_errors`] is `true`, it is recovery
    /// output.
    pub ast: Option<AstCtx<'alloc>>,
    /// Whether the parser reported diagnostics.
    ///
    /// These diagnostics are in [`StripResult::diagnostics`] together with the
    /// diagnostic for syntax that cannot be erased.
    pub has_parse_errors: bool,
}

/// Same as [`strip_types`], but allocates the AST in `allocator` and returns it.
///
/// Use this function to inspect the AST of `source` after stripping, without a
/// second parse.
pub fn strip_types_in<'source: 'alloc, 'alloc>(
    allocator: &'alloc Allocator,
    source: &'source str,
    options: Options,
) -> StripOutput<'source, 'alloc> {
    strip(allocator, source, options)
}

#[inline(always)]
fn strip<'source: 'alloc, 'alloc>(
    allocator: &'alloc Allocator,
    source: &'source str,
    options: Options,
) -> StripOutput<'source, 'alloc> {
    if !matches!(options.lang, Lang::Ts | Lang::Tsx) {
        return StripOutput {
            result: StripResult {
                code: Cow::Borrowed(source),
                diagnostics: vec![Diagnostic::error(UNSUPPORTED_LANG_MESSAGE, Span::new(0, 0))],
                unsupported_syntax: None,
            },
            ast: None,
            has_parse_errors: false,
        };
    }

    let parse = Parser::init(allocator, source, options.into(), NoTokenParserConfig).parse();
    #[cfg(feature = "benchmarking")]
    let parse = benchmark_parse_boundary(parse);
    let ParseReturn {
        ast: ast_ctx,
        mut diagnostics,
        ..
    } = parse;
    let has_parse_errors = !diagnostics.is_empty();

    let (edits, diagnostic, unsupported_syntax) = {
        // SAFETY: The eraser only reads handles obtained from this AST.
        let ast = unsafe { ast_ctx.ast() };

        let program = ast.root_program();
        let mut eraser = TypeEraser {
            ast,
            tokens: TokenCursor::new(allocator, source, options.into()),
            restricted_argument: None,
            edits: EditPlan::default(),
            diagnostic: None,
            unsupported_syntax: None,
            item_context: ItemContext::default(),
            expr_frames: ArenaVec::new_in(allocator),
        };
        program.visit_with(&mut eraser);
        let TypeEraser {
            edits,
            diagnostic,
            unsupported_syntax,
            ..
        } = eraser;
        (edits, diagnostic, unsupported_syntax)
    };
    diagnostics.extend(diagnostic);
    diagnostics.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));

    StripOutput {
        result: StripResult {
            code: edits.render(source),
            diagnostics,
            unsupported_syntax,
        },
        ast: Some(ast_ctx),
        has_parse_errors,
    }
}

#[cfg(feature = "benchmarking")]
#[inline(never)]
fn benchmark_parse_boundary(parse: ParseReturn<'_>) -> ParseReturn<'_> {
    std::hint::black_box(parse)
}

#[derive(Clone, Copy, Default)]
struct ItemContext {
    /// The previous retained statement or class element.
    previous_retained: Option<NodeId>,
    terminates_directive_prologue: bool,
    required_statement: bool,
    erased: bool,
}

struct TypeEraser<'ast, 'tokens> {
    ast: &'ast Ast<'ast>,
    tokens: TokenCursor<'tokens>,
    /// The `return`, `throw`, or `yield` keyword start and the start of its
    /// argument, for the most recently visited keyword with an argument.
    restricted_argument: Option<Span>,
    edits: EditPlan,
    diagnostic: Option<Diagnostic>,
    /// Set when [`Self::diagnostic`] reports non-erasable syntax.
    unsupported_syntax: Option<UnsupportedSyntax>,
    item_context: ItemContext,
    expr_frames: ArenaVec<'ast, ExprFrame>,
}

enum ExprFrame {
    Expression(Expr),
    Property(PropertyKey),
    Call(CallExpression),
    TaggedTemplate(TaggedTemplateExpression),
    TypeArguments(TsTypeParameterInstantiation),
    As(TsAsExpression),
    Satisfies(TsSatisfiesExpression),
    NonNull(TsNonNullExpression),
}

impl ExprFrame {
    fn visit_remaining(self, eraser: &mut TypeEraser<'_, '_>) {
        let ast = eraser.ast;
        match self {
            Self::Expression(expression) => expression.visit_with(eraser),
            Self::Property(property) => property.visit_with(eraser),
            Self::Call(call) => {
                call.type_arguments(ast).visit_with(eraser);
                call.arguments(ast).visit_with(eraser);
            }
            Self::TaggedTemplate(tagged) => {
                tagged.type_arguments(ast).visit_with(eraser);
                tagged.quasi(ast).visit_with(eraser);
            }
            Self::TypeArguments(arguments) => arguments.visit_with(eraser),
            Self::As(assertion) => {
                eraser.erase_postfix_type_assertion(assertion.expression(ast), assertion.span(ast));
            }
            Self::Satisfies(assertion) => {
                eraser.erase_postfix_type_assertion(assertion.expression(ast), assertion.span(ast));
            }
            Self::NonNull(assertion) => {
                eraser.erase_suffix_expression(assertion.expression(ast), assertion.span(ast));
            }
        }
    }
}

impl TypeEraser<'_, '_> {
    #[inline]
    fn visit_chain_operand(&mut self, node: Expr) {
        if !node.is_identifier_reference(self.ast) {
            self.visit_non_identifier_chain_operand(node);
        }
    }

    // Kept out of line so that the identifier check inlines into callers.
    #[inline(never)]
    fn visit_non_identifier_chain_operand(&mut self, mut node: Expr) {
        loop {
            match self.ast.expr_data(node) {
                ExprData::IdentifierReference(_) => return,
                // Static property names cannot contain types or side expressions.
                ExprData::MemberExpression(member) if !member.computed(self.ast) => {
                    node = member.object(self.ast);
                }
                ExprData::ChainExpression(chain) => node = chain.expression(self.ast),
                ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::MemberExpression(_)
                | ExprData::CallExpression(_)
                | ExprData::TaggedTemplateExpression(_)
                | ExprData::TsAsExpression(_)
                | ExprData::TsSatisfiesExpression(_)
                | ExprData::TsNonNullExpression(_)
                | ExprData::TsInstantiationExpression(_) => {
                    self.visit_expr_chain(node);
                    return;
                }
                _ => {
                    node.visit_with(self);
                    return;
                }
            }
        }
    }

    fn visit_expr_chain(&mut self, mut node: Expr) {
        // The parser builds long left-associative and postfix chains iteratively.
        // Only nested chain operands need an explicit stack; ordinary expressions
        // retain the generated visitor's direct dispatch.
        let stack_bottom = self.expr_frames.len();
        let mut outer_frame = None;
        loop {
            let (next, frame) = match self.ast.expr_data(node) {
                ExprData::IdentifierReference(_) => break,
                ExprData::BinaryExpression(binary) => (
                    binary.left(self.ast),
                    ExprFrame::Expression(binary.right(self.ast)),
                ),
                ExprData::LogicalExpression(logical) => (
                    logical.left(self.ast),
                    ExprFrame::Expression(logical.right(self.ast)),
                ),
                ExprData::MemberExpression(member) => {
                    if !member.computed(self.ast) {
                        node = member.object(self.ast);
                        continue;
                    }
                    (
                        member.object(self.ast),
                        ExprFrame::Property(member.property(self.ast)),
                    )
                }
                ExprData::CallExpression(call) => (call.callee(self.ast), ExprFrame::Call(call)),
                ExprData::TaggedTemplateExpression(tagged) => {
                    (tagged.tag(self.ast), ExprFrame::TaggedTemplate(tagged))
                }
                ExprData::ChainExpression(chain) => {
                    node = chain.expression(self.ast);
                    continue;
                }
                ExprData::TsAsExpression(assertion) => {
                    (assertion.expression(self.ast), ExprFrame::As(assertion))
                }
                ExprData::TsSatisfiesExpression(assertion) => (
                    assertion.expression(self.ast),
                    ExprFrame::Satisfies(assertion),
                ),
                ExprData::TsNonNullExpression(assertion) => (
                    assertion.expression(self.ast),
                    ExprFrame::NonNull(assertion),
                ),
                ExprData::TsInstantiationExpression(instantiation) => (
                    instantiation.expression(self.ast),
                    ExprFrame::TypeArguments(instantiation.type_arguments(self.ast)),
                ),
                _ => {
                    node.visit_with(self);
                    break;
                }
            };
            // A single link needs no heap allocation.
            if outer_frame.is_none() {
                outer_frame = Some(frame);
            } else {
                self.expr_frames.push(frame);
            }
            node = next;
        }

        // Side expressions may start another chain with outer frames pending.
        while self.expr_frames.len() > stack_bottom
            && let Some(frame) = self.expr_frames.pop()
        {
            frame.visit_remaining(self);
        }
        if let Some(frame) = outer_frame {
            frame.visit_remaining(self);
        }
    }

    /// Dispatches an expression once instead of through `visit_children_with`.
    fn visit_non_identifier_expr(&mut self, node: Expr) {
        match self.ast.expr_data(node) {
            // Leaves have no children.
            ExprData::IdentifierReference(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::MetaProperty(_)
            | ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::PrivateIdentifier(_) => {}
            ExprData::TemplateLiteral(node) => self.visit_template_literal(node),
            ExprData::BinaryExpression(node) => self.visit_binary_expression(node),
            ExprData::LogicalExpression(node) => self.visit_logical_expression(node),
            ExprData::UnaryExpression(node) => self.visit_unary_expression(node),
            ExprData::UpdateExpression(node) => self.visit_update_expression(node),
            ExprData::AssignmentExpression(node) => self.visit_assignment_expression(node),
            ExprData::ConditionalExpression(node) => self.visit_conditional_expression(node),
            ExprData::SequenceExpression(node) => self.visit_sequence_expression(node),
            ExprData::MemberExpression(node) => self.visit_member_expression(node),
            ExprData::CallExpression(node) => self.visit_call_expression(node),
            ExprData::ChainExpression(node) => self.visit_chain_expression(node),
            ExprData::NewExpression(node) => self.visit_new_expression(node),
            ExprData::TaggedTemplateExpression(node) => {
                self.visit_tagged_template_expression(node);
            }
            ExprData::ArrowFunctionExpression(node) => {
                self.visit_arrow_function_expression(node);
            }
            ExprData::ArrayExpression(node) => self.visit_array_expression(node),
            ExprData::ObjectExpression(node) => self.visit_object_expression(node),
            ExprData::ParenthesizedExpression(node) => self.visit_parenthesized_expression(node),
            ExprData::Function(node) => self.visit_function(node),
            ExprData::Class(node) => self.visit_class(node),
            ExprData::ImportExpression(node) => self.visit_import_expression(node),
            ExprData::AwaitExpression(node) => self.visit_await_expression(node),
            ExprData::YieldExpression(node) => self.visit_yield_expression(node),
            ExprData::TsAsExpression(node) => self.visit_ts_as_expression(node),
            ExprData::TsSatisfiesExpression(node) => self.visit_ts_satisfies_expression(node),
            ExprData::TsTypeAssertion(node) => self.visit_ts_type_assertion(node),
            ExprData::TsNonNullExpression(node) => self.visit_ts_non_null_expression(node),
            ExprData::TsInstantiationExpression(node) => {
                self.visit_ts_instantiation_expression(node);
            }
            ExprData::JsxElement(node) => self.visit_jsx_element(node),
            ExprData::JsxFragment(node) => self.visit_jsx_fragment(node),
        }
    }

    fn report_unsupported_syntax(&mut self, kind: UnsupportedSyntaxKind, span: Span) {
        if self.diagnostic.is_none() {
            let mut diagnostic = Diagnostic::error(kind.message(), span);
            if kind == UnsupportedSyntaxKind::TypeAssertion {
                diagnostic.help = Some(Cow::Borrowed(TYPE_ASSERTION_HELP));
            }
            self.diagnostic = Some(diagnostic);
            self.unsupported_syntax = Some(UnsupportedSyntax { kind, span });
        }
    }

    fn report_strip_error(&mut self, message: &'static str, span: Span) {
        if self.diagnostic.is_none() {
            self.diagnostic = Some(Diagnostic::error(message, span));
        }
    }

    fn erase_token(&mut self, start: u32, end: u32, tag: TokenTag) -> Option<u32> {
        let token = self.tokens.find_forward(start, end, tag)?;
        self.edits.blank(token.span());
        Some(token.start())
    }

    fn erase_optional_parameter(&mut self, node: FormalParameter) {
        let pattern_end = node.pattern(self.ast).span(self.ast).end;
        let mut marker_end = node.span(self.ast).end;
        if let Some(annotation) = node.type_annotation(self.ast) {
            marker_end = marker_end.min(annotation.span(self.ast).start);
        }
        if let Some(initializer) = node.initializer(self.ast) {
            marker_end = marker_end.min(initializer.span(self.ast).start);
        }
        self.erase_token(pattern_end, marker_end, TokenTag::Question);
    }

    fn erase_list_item(&mut self, item: Span, next: Option<Span>, container: Span) {
        let gap_end = next.map_or_else(
            || {
                self.tokens
                    .find_forward(item.end, container.end, TokenTag::RightBrace)
                    .map_or(container.end, |closing| closing.start())
            },
            |next| next.start,
        );
        if let Some(comma) = self.tokens.find_forward(item.end, gap_end, TokenTag::Comma) {
            self.edits.blank(Span::new(item.start, comma.end()));
        } else {
            self.edits.blank(item);
        }
    }

    fn erase_statement(&mut self, span: Span) {
        self.edits.blank(span);
        self.item_context.erased = true;

        let terminates_directive_prologue = self.item_context.terminates_directive_prologue;
        let prevents_asi = self.needs_semicolon_before_erasure();
        if !terminates_directive_prologue && !prevents_asi {
            return;
        }
        let Some(first) = self.tokens.first_in_range(span.start, span.end) else {
            return;
        };
        let Some(replacement_span) = self.tokens.leading_character_span(first.start()) else {
            return;
        };
        self.edits
            .substitute(replacement_span, FixedSubstitution::Semicolon);
    }

    fn needs_semicolon_before_erasure(&self) -> bool {
        if self.item_context.required_statement {
            return true;
        }

        let Some(previous) = self.item_context.previous_retained else {
            return false;
        };
        !self
            .tokens
            .ends_with_punctuator(self.ast.span(previous), b';')
    }

    fn erase_suffix_expression(&mut self, expression: Expr, wrapper_span: Span) {
        let expression_span = expression.span(self.ast);
        self.edits
            .blank(Span::new(expression_span.end, wrapper_span.end));
    }

    fn erase_postfix_type_assertion(&mut self, expression: Expr, wrapper_span: Span) {
        let expression_span = expression.span(self.ast);
        self.erase_suffix_expression(expression, wrapper_span);

        let Some(next) = self.tokens.at_or_after(wrapper_span.end) else {
            return;
        };
        if !next.has_line_terminator_before()
            || !matches!(
                next.tag(),
                TokenTag::LeftParen
                    | TokenTag::LeftBracket
                    | TokenTag::NoSubstitutionTemplate
                    | TokenTag::TemplateHead
            )
        {
            return;
        }
        let Some(replacement_span) = self.tokens.leading_character_span(expression_span.end) else {
            return;
        };
        self.edits
            .substitute(replacement_span, FixedSubstitution::Semicolon);
    }

    fn move_opening_parenthesis_across_multiline_type_parameters(
        &mut self,
        arrow: ArrowFunctionExpression,
    ) {
        let Some(type_parameters) = arrow.type_parameters(self.ast) else {
            return;
        };
        if !self.has_line_sensitive_arrow_prefix(arrow) {
            return;
        }

        let type_parameters = type_parameters.span(self.ast);
        let parameters = arrow.params(self.ast).span(self.ast);
        if !self
            .tokens
            .has_line_terminator(type_parameters.start, parameters.start)
        {
            return;
        }
        let Some(opening) = self
            .tokens
            .first_in_range(parameters.start, parameters.end)
            .filter(|token| token.tag() == TokenTag::LeftParen)
        else {
            return;
        };
        let Some(replacement_span) = self.tokens.leading_character_span(type_parameters.start)
        else {
            return;
        };

        self.edits
            .substitute(replacement_span, FixedSubstitution::LeftParenthesis);
        self.edits.blank(opening.span());
    }

    fn move_closing_parenthesis_across_multiline_return_type(
        &mut self,
        arrow: ArrowFunctionExpression,
    ) {
        let Some(return_type) = arrow.return_type(self.ast) else {
            return;
        };
        let return_span = return_type.span(self.ast);
        let Some(arrow_token) =
            self.tokens
                .find_forward(return_span.end, arrow.span(self.ast).end, TokenTag::Arrow)
        else {
            return;
        };
        let parameters = arrow.params(self.ast).span(self.ast);
        if !self
            .tokens
            .has_line_terminator(parameters.end, arrow_token.start())
        {
            return;
        }
        if !self.tokens.ends_with_punctuator(parameters, b')') {
            return;
        }
        let Some(replacement_span) = self.tokens.trailing_character_span(return_span.end) else {
            return;
        };

        self.edits
            .blank(Span::new(parameters.end - 1, return_span.end));
        self.edits
            .substitute(replacement_span, FixedSubstitution::RightParenthesis);
    }

    fn record_restricted_argument(&mut self, keyword_span: Span, argument: Expr) {
        let argument_start = argument.span(self.ast).start;
        self.restricted_argument = Some(Span::new(keyword_span.start, argument_start));
    }

    fn has_line_sensitive_arrow_prefix(&self, arrow: ArrowFunctionExpression) -> bool {
        if arrow.r#async(self.ast) {
            return true;
        }

        let Some(type_parameters) = arrow.type_parameters(self.ast) else {
            return false;
        };
        // The `<` directly follows the keyword on the same line.
        let type_parameters_start = type_parameters.span(self.ast).start;
        self.restricted_argument.is_some_and(|keyword_gap| {
            keyword_gap.end == type_parameters_start
                && !self
                    .tokens
                    .has_line_terminator(keyword_gap.start, keyword_gap.end)
        })
    }

    fn separate_hazardous_class_element(
        &mut self,
        member_span: Span,
        first_erased_modifier: Option<u32>,
        hazardous_key: bool,
        protected_by_javascript_syntax: bool,
    ) {
        if !hazardous_key || protected_by_javascript_syntax {
            return;
        }
        if first_erased_modifier != Some(member_span.start) {
            return;
        }
        if !self.needs_semicolon_before_erasure() {
            return;
        }
        let Some(replacement_span) = self.tokens.leading_character_span(member_span.start) else {
            return;
        };
        self.edits
            .substitute(replacement_span, FixedSubstitution::Semicolon);
    }

    fn preserve_keyword_named_class_field(
        &mut self,
        key_token: Option<Token>,
        separator_start: Option<u32>,
        has_value: bool,
    ) {
        if has_value {
            return;
        }
        let Some(separator_start) = separator_start else {
            return;
        };
        let Some(key) = key_token else {
            return;
        };
        if !matches!(key.tag(), TokenTag::Get | TokenTag::Set | TokenTag::Static) {
            return;
        }
        let Some(replacement_span) = self.tokens.leading_character_span(separator_start) else {
            return;
        };
        self.edits
            .substitute(replacement_span, FixedSubstitution::Semicolon);
    }

    fn unwrap_type_suffixes(&self, mut expression: Expr) -> Expr {
        loop {
            expression = match self.ast.expr_data(expression) {
                ExprData::TsAsExpression(assertion) => assertion.expression(self.ast),
                ExprData::TsSatisfiesExpression(assertion) => assertion.expression(self.ast),
                ExprData::TsNonNullExpression(assertion) => assertion.expression(self.ast),
                ExprData::TsInstantiationExpression(instantiation) => {
                    instantiation.expression(self.ast)
                }
                _ => return expression,
            };
        }
    }

    fn check_directive_promotion(&mut self, statement: Stmt) {
        let Some(statement) = statement.as_expression_statement(self.ast) else {
            return;
        };
        let expression = statement.expression(self.ast);
        if self
            .unwrap_type_suffixes(expression)
            .is_string_literal(self.ast)
        {
            self.report_strip_error(
                "SyntaxError: Type stripping would turn this string expression into a directive",
                expression.span(self.ast),
            );
        }
    }

    fn visit_statement_list(
        &mut self,
        statements: SubRange<Stmt>,
        directives: Option<SubRange<Directive>>,
    ) {
        let saved_context = self.item_context;
        let mut previous_retained = None;
        let mut output_prologue_open = directives.is_some();
        for (position, statement) in statements.iter().enumerate() {
            let statement = self.ast.get_node_in_sub_range(statement);
            self.item_context = ItemContext {
                previous_retained,
                terminates_directive_prologue: directives.is_some() && position == 0,
                required_statement: false,
                erased: false,
            };
            if output_prologue_open && self.diagnostic.is_none() {
                self.check_directive_promotion(statement);
            }
            statement.visit_with(self);
            if !self.item_context.erased {
                previous_retained = Some(statement.node_id());
                output_prologue_open = false;
            } else if self.item_context.terminates_directive_prologue {
                // The inserted semicolon can terminate the previous directive
                // instead of creating an empty statement that ends the prologue.
                output_prologue_open = directives
                    .and_then(|directives| directives.last())
                    .map(|last| self.ast.get_node_in_sub_range(last))
                    .is_some_and(|directive| {
                        directive.span(self.ast).end
                            == directive.expression(self.ast).span(self.ast).end
                    });
            }
        }
        self.item_context = saved_context;
    }

    fn visit_class_element_list(&mut self, elements: SubRange<ClassElement>) {
        let saved_context = self.item_context;
        let mut previous_retained = None;
        for element in elements.iter() {
            let element = self.ast.get_node_in_sub_range(element);
            self.item_context = ItemContext {
                previous_retained,
                ..ItemContext::default()
            };
            element.visit_with(self);
            if !self.item_context.erased {
                previous_retained = Some(element.node_id());
            }
        }
        self.item_context = saved_context;
    }

    fn visit_required_statement(&mut self, statement: Stmt) {
        // A block is never erased and visits its statements in their own context.
        if let Some(block) = statement.as_block_statement(self.ast) {
            self.visit_statement_list(block.body(self.ast), None);
            return;
        }
        let saved_context = self.item_context;
        self.item_context = ItemContext {
            required_statement: true,
            ..ItemContext::default()
        };
        statement.visit_with(self);
        self.item_context = saved_context;
    }

    fn erase_enum(&mut self, node: TsEnumDeclaration, statement_span: Span) {
        self.erase_statement(statement_span);
        if !node.declare(self.ast) {
            self.report_unsupported_syntax(UnsupportedSyntaxKind::Enum, node.span(self.ast));
        }
    }

    fn erase_module(&mut self, node: TsModuleDeclaration, statement_span: Span) {
        self.erase_statement(statement_span);
        if self.diagnostic.is_none()
            && let Some(unsupported) = module::check(node, self.ast)
        {
            self.report_unsupported_syntax(unsupported.kind, unsupported.span);
        }
    }

    fn erase_global(&mut self, node: TsGlobalDeclaration, statement_span: Span) {
        self.erase_statement(statement_span);
        if self.diagnostic.is_none()
            && let Some(unsupported) = module::check_global(node, self.ast)
        {
            self.report_unsupported_syntax(unsupported.kind, unsupported.span);
        }
    }

    fn erase_import_equals(&mut self, node: TsImportEqualsDeclaration, statement_span: Span) {
        self.erase_statement(statement_span);
        self.report_unsupported_syntax(UnsupportedSyntaxKind::ImportEquals, node.span(self.ast));
    }
}

impl<'ast> Visit<'ast> for TypeEraser<'ast, '_> {
    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !node.is_identifier_reference(self.ast) {
            self.visit_non_identifier_expr(node);
        }
    }

    fn visit_decl(&mut self, node: Decl) {
        // Variable declarations are the most common declarations.
        if let Some(declaration) = node.as_variable_declaration(self.ast) {
            self.visit_variable_declaration(declaration);
        } else {
            node.visit_children_with(self);
        }
    }

    fn visit_binary_expression(&mut self, node: BinaryExpression) {
        self.visit_chain_operand(node.left(self.ast));
        node.right(self.ast).visit_with(self);
    }

    fn visit_logical_expression(&mut self, node: LogicalExpression) {
        self.visit_chain_operand(node.left(self.ast));
        node.right(self.ast).visit_with(self);
    }

    fn visit_member_expression(&mut self, node: MemberExpression) {
        self.visit_chain_operand(node.object(self.ast));
        // Static property names cannot contain types.
        if node.computed(self.ast) {
            node.property(self.ast).visit_with(self);
        }
    }

    fn visit_call_expression(&mut self, node: CallExpression) {
        self.visit_chain_operand(node.callee(self.ast));
        node.type_arguments(self.ast).visit_with(self);
        node.arguments(self.ast).visit_with(self);
    }

    fn visit_chain_expression(&mut self, node: ChainExpression) {
        self.visit_chain_operand(node.expression(self.ast));
    }

    fn visit_tagged_template_expression(&mut self, node: TaggedTemplateExpression) {
        self.visit_chain_operand(node.tag(self.ast));
        node.type_arguments(self.ast).visit_with(self);
        node.quasi(self.ast).visit_with(self);
    }

    fn visit_property_key(&mut self, node: PropertyKey) {
        // Identifier names have no children.
        if let PropertyKeyData::Expr(expression) = self.ast.property_key_data(node) {
            self.visit_expr(expression);
        }
    }

    fn visit_jsx_opening_element(&mut self, node: JsxOpeningElement) {
        // Element names consist of JSX identifiers only.
        node.type_arguments(self.ast).visit_with(self);
        node.attributes(self.ast).visit_with(self);
    }

    // Element names consist of JSX identifiers only.
    fn visit_jsx_closing_element(&mut self, _node: JsxClosingElement) {}

    fn visit_jsx_attribute(&mut self, node: JsxAttribute) {
        // Attribute names consist of JSX identifiers only.
        node.value(self.ast).visit_with(self);
    }

    fn visit_jsx_childs(&mut self, node: SubRange<JsxChild>) {
        for child in node.iter() {
            let child = self.ast.get_node_in_sub_range(child);
            // Text has no children.
            if !child.is_jsx_text(self.ast) {
                child.visit_with(self);
            }
        }
    }

    fn visit_program(&mut self, node: Program) {
        self.visit_statement_list(node.body(self.ast), Some(node.directives(self.ast)));
    }

    fn visit_function_body(&mut self, node: FunctionBody) {
        self.visit_statement_list(node.body(self.ast), Some(node.directives(self.ast)));
    }

    fn visit_stmts(&mut self, node: SubRange<Stmt>) {
        self.visit_statement_list(node, None);
    }

    fn visit_class_elements(&mut self, node: SubRange<ClassElement>) {
        self.visit_class_element_list(node);
    }

    fn visit_if_statement(&mut self, node: IfStatement) {
        node.test(self.ast).visit_with(self);
        self.visit_required_statement(node.consequent(self.ast));
        if let Some(alternate) = node.alternate(self.ast) {
            self.visit_required_statement(alternate);
        }
    }

    fn visit_labeled_statement(&mut self, node: LabeledStatement) {
        self.visit_required_statement(node.body(self.ast));
    }

    fn visit_while_statement(&mut self, node: WhileStatement) {
        node.test(self.ast).visit_with(self);
        self.visit_required_statement(node.body(self.ast));
    }

    fn visit_do_while_statement(&mut self, node: DoWhileStatement) {
        self.visit_required_statement(node.body(self.ast));
        node.test(self.ast).visit_with(self);
    }

    fn visit_for_statement(&mut self, node: ForStatement) {
        node.init(self.ast).visit_with(self);
        node.test(self.ast).visit_with(self);
        node.update(self.ast).visit_with(self);
        self.visit_required_statement(node.body(self.ast));
    }

    fn visit_for_in_statement(&mut self, node: ForInStatement) {
        node.left(self.ast).visit_with(self);
        node.right(self.ast).visit_with(self);
        self.visit_required_statement(node.body(self.ast));
    }

    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        node.left(self.ast).visit_with(self);
        node.right(self.ast).visit_with(self);
        self.visit_required_statement(node.body(self.ast));
    }

    fn visit_with_statement(&mut self, node: WithStatement) {
        node.object(self.ast).visit_with(self);
        self.visit_required_statement(node.body(self.ast));
    }

    fn visit_return_statement(&mut self, node: ReturnStatement) {
        if let Some(argument) = node.argument(self.ast) {
            self.record_restricted_argument(node.span(self.ast), argument);
        }
        node.visit_children_with(self);
    }

    fn visit_throw_statement(&mut self, node: ThrowStatement) {
        self.record_restricted_argument(node.span(self.ast), node.argument(self.ast));
        node.visit_children_with(self);
    }

    fn visit_yield_expression(&mut self, node: YieldExpression) {
        if !node.delegate(self.ast)
            && let Some(argument) = node.argument(self.ast)
        {
            self.record_restricted_argument(node.span(self.ast), argument);
        }
        node.visit_children_with(self);
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        self.move_opening_parenthesis_across_multiline_type_parameters(node);
        self.move_closing_parenthesis_across_multiline_return_type(node);
        node.visit_children_with(self);
    }

    fn visit_ts_this_parameter(&mut self, node: TsThisParameter) {
        let span = node.span(self.ast);
        let next = self.tokens.at_or_after(span.end);
        let end = next
            .filter(|token| token.tag() == TokenTag::Comma)
            .map_or(span.end, |token| token.end());
        self.edits.blank(Span::new(span.start, end));
    }

    fn visit_variable_declaration(&mut self, node: VariableDeclaration) {
        if node.declare(self.ast) {
            self.erase_statement(node.span(self.ast));
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_class(&mut self, node: Class) {
        let span = node.span(self.ast);
        if node.declare(self.ast) {
            self.erase_statement(span);
            return;
        }

        let identifier_start = node.id(self.ast).map_or_else(
            || node.body(self.ast).span(self.ast).start,
            |id| id.span(self.ast).start,
        );
        let modifiers_start = modifiers_start(span.start, node.decorators(self.ast), self.ast);
        if node.r#abstract(self.ast) {
            self.erase_token(modifiers_start, identifier_start, TokenTag::Abstract);
        }

        let implements = node.implements(self.ast);
        if let (Some(first), Some(last)) = (implements.first(), implements.last()) {
            let first = self.ast.get_node_in_sub_range(first);
            let last = self.ast.get_node_in_sub_range(last);
            let first_span = first.span(self.ast);
            let last_span = last.span(self.ast);
            // Only keywords separate the last preceding header part from `implements`.
            let header_end = [
                node.id(self.ast).map(|id| id.span(self.ast).end),
                node.type_parameters(self.ast)
                    .map(|parameters| parameters.span(self.ast).end),
                node.super_class(self.ast)
                    .map(|super_class| super_class.span(self.ast).end),
                node.super_type_arguments(self.ast)
                    .map(|arguments| arguments.span(self.ast).end),
            ]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or(modifiers_start);
            if let Some(keyword) =
                self.tokens
                    .find_forward(header_end, first_span.start, TokenTag::Implements)
            {
                self.edits.blank(Span::new(keyword.start(), last_span.end));
            }
        }

        node.visit_children_with(self);
    }

    fn visit_property_definition(&mut self, node: PropertyDefinition) {
        let span = node.span(self.ast);
        if node.declare(self.ast) || node.r#abstract(self.ast) {
            self.erase_statement(span);
            return;
        }

        let key_span = node.key(self.ast).span(self.ast);
        // A computed key starts an expression, where a context-free read is unreliable.
        let key_token = if node.computed(self.ast) {
            None
        } else {
            self.tokens.first_in_range(key_span.start, key_span.end)
        };
        let modifiers_start = modifiers_start(span.start, node.decorators(self.ast), self.ast);
        let mut first_erased_modifier = None;
        if node.readonly(self.ast) {
            let start = self.erase_token(modifiers_start, key_span.start, TokenTag::Readonly);
            first_erased_modifier = earliest_position(first_erased_modifier, start);
        }
        if node.r#override(self.ast) {
            let start = self.erase_token(modifiers_start, key_span.start, TokenTag::Override);
            first_erased_modifier = earliest_position(first_erased_modifier, start);
        }
        if let Some(tag) = accessibility_token(node.accessibility(self.ast)) {
            let start = self.erase_token(modifiers_start, key_span.start, tag);
            first_erased_modifier = earliest_position(first_erased_modifier, start);
        }
        let hazardous_key = node.computed(self.ast)
            || key_token
                .is_some_and(|token| matches!(token.tag(), TokenTag::In | TokenTag::Instanceof));
        let protected_by_javascript_syntax = node.r#static(self.ast)
            || node.accessor(self.ast)
            || !node.decorators(self.ast).is_empty();
        self.separate_hazardous_class_element(
            span,
            first_erased_modifier,
            hazardous_key,
            protected_by_javascript_syntax,
        );

        let mut marker_end = span.end;
        if let Some(annotation) = node.type_annotation(self.ast) {
            marker_end = marker_end.min(annotation.span(self.ast).start);
        }
        if let Some(value) = node.value(self.ast) {
            marker_end = marker_end.min(value.span(self.ast).start);
        }
        let optional_start = if node.optional(self.ast) {
            self.erase_token(key_span.end, marker_end, TokenTag::Question)
        } else {
            None
        };
        let definite_start = if node.definite(self.ast) {
            self.erase_token(key_span.end, marker_end, TokenTag::LogicalNot)
        } else {
            None
        };
        let separator_start = node
            .type_annotation(self.ast)
            .map(|annotation| annotation.span(self.ast).start)
            .or(optional_start)
            .or(definite_start);
        self.preserve_keyword_named_class_field(
            key_token,
            separator_start,
            node.value(self.ast).is_some(),
        );

        node.visit_children_with(self);
    }

    fn visit_method_definition(&mut self, node: MethodDefinition) {
        let span = node.span(self.ast);
        let key_span = node.key(self.ast).span(self.ast);
        // A computed key starts an expression, where a context-free read is unreliable.
        let key_token = if node.computed(self.ast) {
            None
        } else {
            self.tokens.first_in_range(key_span.start, key_span.end)
        };
        let modifiers_start = modifiers_start(span.start, node.decorators(self.ast), self.ast);
        let mut first_erased_modifier = None;
        if node.r#abstract(self.ast) {
            let start = self.erase_token(modifiers_start, key_span.start, TokenTag::Abstract);
            first_erased_modifier = earliest_position(first_erased_modifier, start);
        }
        if node.r#override(self.ast) {
            let start = self.erase_token(modifiers_start, key_span.start, TokenTag::Override);
            first_erased_modifier = earliest_position(first_erased_modifier, start);
        }
        if let Some(tag) = accessibility_token(node.accessibility(self.ast)) {
            let start = self.erase_token(modifiers_start, key_span.start, tag);
            first_erased_modifier = earliest_position(first_erased_modifier, start);
        }
        let hazardous_key = node.computed(self.ast)
            || node.value(self.ast).generator(self.ast)
            || key_token
                .is_some_and(|token| matches!(token.tag(), TokenTag::In | TokenTag::Instanceof));
        let protected_by_javascript_syntax =
            node.r#static(self.ast) || !node.decorators(self.ast).is_empty();
        self.separate_hazardous_class_element(
            span,
            first_erased_modifier,
            hazardous_key,
            protected_by_javascript_syntax,
        );
        if node.optional(self.ast) {
            let function_start = node.value(self.ast).span(self.ast).start;
            self.erase_token(key_span.end, function_start, TokenTag::Question);
        }
        node.visit_children_with(self);
    }

    fn visit_ts_function(&mut self, node: TsFunction) {
        self.erase_statement(node.span(self.ast));
    }

    fn visit_ts_method_definition(&mut self, node: TsMethodDefinition) {
        self.erase_statement(node.span(self.ast));
    }

    fn visit_ts_index_signature(&mut self, node: TsIndexSignature) {
        self.erase_statement(node.span(self.ast));
    }

    fn visit_ts_enum_declaration(&mut self, node: TsEnumDeclaration) {
        self.erase_enum(node, node.span(self.ast));
    }

    fn visit_ts_module_declaration(&mut self, node: TsModuleDeclaration) {
        self.erase_module(node, node.span(self.ast));
    }

    fn visit_ts_global_declaration(&mut self, node: TsGlobalDeclaration) {
        self.erase_global(node, node.span(self.ast));
    }

    fn visit_ts_parameter_property(&mut self, node: TsParameterProperty) {
        let span = node.span(self.ast);
        let decorators = node.decorators(self.ast);
        let modifiers_start = modifiers_start(span.start, decorators, self.ast);
        let parameter_start = node.parameter(self.ast).span(self.ast).start;
        if self.diagnostic.is_none() {
            let diagnostic_span = self
                .tokens
                .first_in_range(modifiers_start, parameter_start)
                .map_or(span, |modifier| modifier.span());
            self.report_unsupported_syntax(
                UnsupportedSyntaxKind::ParameterProperty,
                diagnostic_span,
            );
        }
        self.edits
            .blank(Span::new(modifiers_start, parameter_start));
        node.visit_children_with(self);
    }

    fn visit_ts_export_assignment(&mut self, node: TsExportAssignment) {
        self.erase_statement(node.span(self.ast));
        self.report_unsupported_syntax(
            UnsupportedSyntaxKind::ExportAssignment,
            node.span(self.ast),
        );
    }

    fn visit_ts_import_equals_declaration(&mut self, node: TsImportEqualsDeclaration) {
        self.erase_import_equals(node, node.span(self.ast));
    }

    fn visit_import_declaration(&mut self, node: ImportDeclaration) {
        let container = node.span(self.ast);
        if node.import_kind(self.ast) == ImportOrExportKind::Type {
            self.erase_statement(container);
            return;
        }

        let specifiers = node.specifiers(self.ast);
        let mut specifier_ids = specifiers.iter().peekable();
        while let Some(specifier) = specifier_ids.next() {
            let specifier = self.ast.get_node_in_sub_range(specifier);
            let Some(specifier) = specifier.as_import_specifier(self.ast) else {
                continue;
            };
            if specifier.import_kind(self.ast) != ImportOrExportKind::Type {
                continue;
            }

            let item = specifier.span(self.ast);
            let next = specifier_ids
                .peek()
                .copied()
                .map(|specifier| self.ast.get_node_in_sub_range(specifier).span(self.ast));
            self.erase_list_item(item, next, container);
        }
    }

    fn visit_export_named_declaration(&mut self, node: ExportNamedDeclaration) {
        let container = node.span(self.ast);
        let declaration = node.declaration(self.ast);
        if let Some(declaration) = declaration {
            match self.ast.decl_data(declaration) {
                DeclData::TsEnumDeclaration(enumeration) => {
                    self.erase_enum(enumeration, container);
                    return;
                }
                DeclData::TsModuleDeclaration(module) => {
                    self.erase_module(module, container);
                    return;
                }
                DeclData::TsGlobalDeclaration(global) => {
                    self.erase_global(global, container);
                    return;
                }
                DeclData::TsImportEqualsDeclaration(import) => {
                    self.erase_import_equals(import, container);
                    return;
                }
                _ => {}
            }
        }
        if node.export_kind(self.ast) == ImportOrExportKind::Type {
            self.erase_statement(container);
            return;
        }

        if let Some(declaration) = declaration
            && is_whole_type_declaration(declaration, self.ast)
        {
            // Decorators before `export` (`@dec export declare class C {}`) precede
            // the statement span and must be erased with it.
            let start = declaration
                .as_class(self.ast)
                .and_then(|class| class.decorators(self.ast).first())
                .map_or(container.start, |decorator| {
                    let start = self
                        .ast
                        .get_node_in_sub_range(decorator)
                        .span(self.ast)
                        .start;
                    start.min(container.start)
                });
            self.erase_statement(Span::new(start, container.end));
            return;
        }

        let specifiers = node.specifiers(self.ast);
        let mut specifier_ids = specifiers.iter().peekable();
        while let Some(specifier) = specifier_ids.next() {
            let specifier = self.ast.get_node_in_sub_range(specifier);
            if specifier.export_kind(self.ast) != ImportOrExportKind::Type {
                continue;
            }

            let item = specifier.span(self.ast);
            let next = specifier_ids
                .peek()
                .copied()
                .map(|specifier| self.ast.get_node_in_sub_range(specifier).span(self.ast));
            self.erase_list_item(item, next, container);
        }
        declaration.visit_with(self);
    }

    fn visit_export_all_declaration(&mut self, node: ExportAllDeclaration) {
        if node.export_kind(self.ast) == ImportOrExportKind::Type {
            self.erase_statement(node.span(self.ast));
        }
    }

    fn visit_export_default_declaration(&mut self, node: ExportDefaultDeclaration) {
        let declaration = node.declaration(self.ast);
        if declaration.is_ts_function(self.ast) || declaration.is_ts_interface_declaration(self.ast)
        {
            self.erase_statement(node.span(self.ast));
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_ts_type_parameter_declaration(&mut self, node: TsTypeParameterDeclaration) {
        self.edits.blank(node.span(self.ast));
    }

    fn visit_ts_type_parameter_instantiation(&mut self, node: TsTypeParameterInstantiation) {
        self.edits.blank(node.span(self.ast));
    }

    fn visit_ts_class_implements(&mut self, _node: TsClassImplements) {}

    fn visit_ts_type_annotation(&mut self, node: TsTypeAnnotation) {
        self.edits.blank(node.span(self.ast));
    }

    fn visit_ts_type_alias_declaration(&mut self, node: TsTypeAliasDeclaration) {
        self.erase_statement(node.span(self.ast));
    }

    fn visit_ts_interface_declaration(&mut self, node: TsInterfaceDeclaration) {
        self.erase_statement(node.span(self.ast));
    }

    fn visit_ts_namespace_export_declaration(&mut self, node: TsNamespaceExportDeclaration) {
        self.erase_statement(node.span(self.ast));
    }

    fn visit_ts_as_expression(&mut self, node: TsAsExpression) {
        let expression = node.expression(self.ast);
        self.visit_chain_operand(expression);
        self.erase_postfix_type_assertion(expression, node.span(self.ast));
    }

    fn visit_ts_satisfies_expression(&mut self, node: TsSatisfiesExpression) {
        let expression = node.expression(self.ast);
        self.visit_chain_operand(expression);
        self.erase_postfix_type_assertion(expression, node.span(self.ast));
    }

    fn visit_ts_non_null_expression(&mut self, node: TsNonNullExpression) {
        self.visit_chain_operand(node.expression(self.ast));
        self.erase_suffix_expression(node.expression(self.ast), node.span(self.ast));
    }

    fn visit_ts_instantiation_expression(&mut self, node: TsInstantiationExpression) {
        self.visit_chain_operand(node.expression(self.ast));
        node.type_arguments(self.ast).visit_with(self);
    }

    fn visit_ts_type_assertion(&mut self, node: TsTypeAssertion) {
        let wrapper_start = node.span(self.ast).start;
        let expression_start = node.expression(self.ast).span(self.ast).start;
        self.report_unsupported_syntax(
            UnsupportedSyntaxKind::TypeAssertion,
            Span::new(wrapper_start, expression_start),
        );
        self.edits.blank(Span::new(wrapper_start, expression_start));
        node.expression(self.ast).visit_with(self);
    }

    fn visit_variable_declarator(&mut self, node: VariableDeclarator) {
        let pattern = node.id(self.ast);
        let type_annotation = node.type_annotation(self.ast);
        let init = node.init(self.ast);
        if node.definite(self.ast) {
            let pattern_end = pattern.span(self.ast).end;
            let marker_end = if let Some(annotation) = type_annotation {
                annotation.span(self.ast).start
            } else if let Some(initializer) = init {
                initializer.span(self.ast).start
            } else {
                node.span(self.ast).end
            };
            self.erase_token(pattern_end, marker_end, TokenTag::LogicalNot);
        }
        // Visits the children in field order; a binding identifier has none.
        if !pattern.is_binding_identifier(self.ast) {
            pattern.visit_with(self);
        }
        type_annotation.visit_with(self);
        init.visit_with(self);
    }

    fn visit_formal_parameter(&mut self, node: FormalParameter) {
        if node.optional(self.ast) {
            self.erase_optional_parameter(node);
        }
        // Visits the children in field order; a binding identifier has none.
        node.decorators(self.ast).visit_with(self);
        let pattern = node.pattern(self.ast);
        if !pattern.is_binding_identifier(self.ast) {
            pattern.visit_with(self);
        }
        node.type_annotation(self.ast).visit_with(self);
        node.initializer(self.ast).visit_with(self);
    }
}

fn earliest_position(current: Option<u32>, candidate: Option<u32>) -> Option<u32> {
    match (current, candidate) {
        (Some(current), Some(candidate)) => Some(current.min(candidate)),
        (Some(current), None) => Some(current),
        (None, candidate) => candidate,
    }
}

fn modifiers_start(member_start: u32, decorators: SubRange<Decorator>, ast: &Ast<'_>) -> u32 {
    let Some(decorator) = decorators.last() else {
        return member_start;
    };
    ast.get_node_in_sub_range(decorator).span(ast).end
}

fn accessibility_token(accessibility: Accessibility) -> Option<TokenTag> {
    match accessibility {
        Accessibility::None => None,
        Accessibility::Public => Some(TokenTag::Public),
        Accessibility::Private => Some(TokenTag::Private),
        Accessibility::Protected => Some(TokenTag::Protected),
    }
}

fn is_whole_type_declaration(declaration: Decl, ast: &Ast<'_>) -> bool {
    if declaration.is_ts_function(ast)
        || declaration.is_ts_type_alias_declaration(ast)
        || declaration.is_ts_interface_declaration(ast)
    {
        return true;
    }
    if let Some(class) = declaration.as_class(ast) {
        return class.declare(ast);
    }
    if let Some(variable) = declaration.as_variable_declaration(ast) {
        return variable.declare(ast);
    }
    false
}
