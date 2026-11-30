//! JavaScript and TypeScript syntax rules meet at [`crate::ast_to_doc`] for both
//! source and AST input. Expressions supply their emitted head to statement
//! boundaries, and comma lists own the punctuation between their items.
//! These rules provide legal layouts to the language-independent Doc printer.
//!
//! A comment claim records printing progress. Advancing the cursor must preserve
//! which source operand a directive protects.

mod array_slots;
mod bindings;
mod candidates;
mod classes;
mod comments;
mod decorators;
mod diagnostics;
mod es5_identifier;
mod expressions;
mod functions;
mod heritage;
mod jsx;
mod line_layout;
mod lint_lines;
mod lists;
mod literals;
mod member_separator;
mod parameters;
mod restricted;
mod source;
mod statements;
mod suppression;
mod templates;
mod types;
mod variables;

use std::cell::Cell;

use swc_next_ecma_ast::{Ast, AwaitExpression, GetSpan, NodeId, Program, Span, StmtData};

use self::candidates::SourceObjectObservation;
use self::comments::{CommentCursor, FileCommentAnalysis};
use self::statements::{StatementItem, StatementSequenceKind};
use crate::{FormatError, FormatOptions, document::Writer};

const MAX_RECURSION_DEPTH: usize = if cfg!(debug_assertions) { 32 } else { 128 };

pub(crate) struct Formatter<'ast, 'source> {
    ast: &'ast Ast<'source>,
    allocator: &'ast swc_next_allocator::Allocator,
    options: FormatOptions,
    comments: CommentCursor<'ast>,
    diagnostic_lines: diagnostics::DiagnosticLines,
    lint_lines: lint_lines::LintLineCoverage,
    external_opening_owners: Vec<Option<expressions::parentheses::PreparedSourceOpening>>,
    jsx_verbatim_attributes: std::cell::OnceCell<Vec<Span>>,
    has_suppression: bool,
    has_target_annotations: bool,
    has_type_casts: bool,
    has_jsdoc_enclosures: std::cell::OnceCell<bool>,
    has_file_directives: bool,
    enclosing_await: Option<AwaitExpression>,
    for_initializer_span: Option<Span>,
    comparison_lists: Vec<expressions::comparisons::ComparisonList>,
    label_chain_head: Option<LabelChainHead>,
    /// Actual final delimiter in the current diagnostic formatting scope.
    terminal_close: Option<u32>,
    source_object_observation: SourceObjectObservation,
    signature_return_body: types::callable::SignatureReturnBody<'ast>,
    tuple_check_opening: Option<types::TupleCheckOpening>,
    recursion: &'ast RecursionState,
}

#[derive(Clone, Copy)]
struct LabelChainHead {
    span: Span,
    retain_headers: bool,
}

impl LabelChainHead {
    fn contains(self, start: u32) -> bool {
        self.span.start <= start && start < self.span.end
    }
}

#[derive(Clone, Copy)]
struct RecursionFrame {
    depth: usize,
    // Recorded when another entry for this node may reuse the scope.
    node: Option<NodeId>,
}

/// Document-arena ownership lets scopes restore state without borrowing the formatter.
struct RecursionState {
    current: Cell<RecursionFrame>,
}

struct RecursionScope<'state> {
    state: &'state RecursionState,
    previous: RecursionFrame,
}

struct RecursionLimit;

impl RecursionState {
    fn enter_node(
        &self,
        node: NodeId,
        remember_node: bool,
    ) -> Result<Option<RecursionScope<'_>>, RecursionLimit> {
        let previous = self.current.get();
        if previous.node == Some(node) {
            return Ok(None);
        }
        self.push(previous, remember_node.then_some(node)).map(Some)
    }

    fn enter_anonymous(&self) -> Result<RecursionScope<'_>, RecursionLimit> {
        self.push(self.current.get(), None)
    }

    /// A generated frame adds depth while keeping the active node.
    fn enter_frame(&self) -> Result<RecursionScope<'_>, RecursionLimit> {
        let previous = self.current.get();
        self.push(previous, previous.node)
    }

    fn push(
        &self,
        previous: RecursionFrame,
        node: Option<NodeId>,
    ) -> Result<RecursionScope<'_>, RecursionLimit> {
        if previous.depth == MAX_RECURSION_DEPTH {
            return Err(RecursionLimit);
        }
        self.current.set(RecursionFrame {
            depth: previous.depth + 1,
            node,
        });
        Ok(RecursionScope {
            state: self,
            previous,
        })
    }
}

impl Drop for RecursionScope<'_> {
    fn drop(&mut self) {
        self.state.current.set(self.previous);
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(crate) fn new(
        ast: &'ast Ast<'source>,
        options: FormatOptions,
        allocator: &'ast swc_next_allocator::Allocator,
    ) -> Self {
        let FileCommentAnalysis {
            lint_lines,
            diagnostic_lines,
            has_type_casts,
            has_target_annotations,
            has_file_directives,
        } = FileCommentAnalysis::new(ast);
        let has_suppression = lint_lines.has_suppressions();
        let terminal_close = diagnostic_lines.document_close(ast.source());
        let mut formatter = Self {
            ast,
            allocator,
            options,
            comments: CommentCursor::new(ast.comments()),
            diagnostic_lines,
            lint_lines,
            external_opening_owners: Vec::new(),
            jsx_verbatim_attributes: std::cell::OnceCell::new(),
            has_suppression,
            has_target_annotations,
            has_type_casts,
            has_jsdoc_enclosures: std::cell::OnceCell::new(),
            has_file_directives,
            enclosing_await: None,
            for_initializer_span: None,
            comparison_lists: Vec::new(),
            label_chain_head: None,
            terminal_close,
            source_object_observation: SourceObjectObservation::Inactive,
            signature_return_body: types::callable::SignatureReturnBody::Off,
            tuple_check_opening: None,
            recursion: allocator.alloc(RecursionState {
                current: Cell::new(RecursionFrame {
                    depth: 0,
                    node: None,
                }),
            }),
        };
        formatter.external_opening_owners = formatter.prepare_external_opening_owners();
        formatter
    }

    fn program_header_barrier(&self, program: Program) -> Option<Span> {
        let ast = self.ast;
        if !self.has_file_directives || !program.directives(ast).is_empty() {
            return None;
        }
        let mut statements = program.body(ast).iter();
        let first = ast.get_node_in_sub_range(statements.next()?);
        let StmtData::EmptyStatement(empty) = ast.stmt_data(first) else {
            return None;
        };
        let barrier = empty.span(ast);
        let end = statements
            .map(|id| ast.get_node_in_sub_range(id))
            .find(|&statement| !matches!(ast.stmt_data(statement), StmtData::EmptyStatement(_)))
            .map_or(ast.source().len() as u32, |statement| {
                statement.span(ast).start
            });
        let comments = self
            .comments
            .in_range(Span::new(program.span(ast).start, end));
        let before = comments.partition_point(|comment| comment.span.end <= barrier.start);
        let original = comments[..before]
            .iter()
            .rev()
            .find_map(|&comment| self.comment_checking_mode(comment))?;
        let formatted = comments[before..]
            .iter()
            .rev()
            .find_map(|&comment| self.comment_checking_mode(comment))
            .unwrap_or(original);
        // Newly active annotations may not override an existing header binding.
        (formatted != original).then_some(barrier)
    }

    pub(crate) fn format_program(mut self, writer: &mut Writer<'ast>) -> Result<(), FormatError> {
        let program = self.ast.root_program();
        // With no comment-owning child, an ignore directive belongs to the program.
        if self.has_suppression
            && program.directives(self.ast).is_empty()
            && program.body(self.ast).iter().all(|id| {
                matches!(
                    self.ast.stmt_data(self.ast.get_node_in_sub_range(id)),
                    StmtData::EmptyStatement(_)
                )
            })
        {
            let start = if self.ast.source().starts_with('\u{feff}') {
                3
            } else {
                0
            };
            return self.format_verbatim(Span::new(start, self.ast.source().len() as u32), writer);
        }
        let hashbang = program.hashbang(self.ast);
        if let Some(hashbang) = hashbang {
            writer.text("#!");
            writer.text(self.ast.get_utf8(hashbang.value(self.ast)));
            // The complete payload, including trailing whitespace, is significant.
            writer.literal_line();
        }
        let ast = self.ast;
        let statements = program
            .body(ast)
            .iter()
            .map(|id| StatementItem::Statement(ast.get_node_in_sub_range(id)));
        let directives = program
            .directives(ast)
            .iter()
            .map(|id| StatementItem::Directive(ast.get_node_in_sub_range(id)));
        let has_content = self.format_statement_sequence(
            directives.chain(statements).peekable(),
            program.span(ast),
            StatementSequenceKind::Program {
                hashbang_end: hashbang.map(|node| node.span(ast).end),
                header_barrier: self.program_header_barrier(program),
                has_source_items: !program.body(ast).is_empty()
                    || !program.directives(ast).is_empty(),
            },
            writer,
        )?;
        if let Some(comment) = self.comments.first() {
            return Err(FormatError::unsupported(
                "comment placement",
                None,
                comment.span,
            ));
        }
        if has_content.has_content {
            writer.hard_line();
        }
        Ok(())
    }

    fn unsupported<N: swc_next_ecma_ast::AstNode + GetSpan>(
        &self,
        construct: &'static str,
        node: N,
    ) -> FormatError {
        FormatError::unsupported(
            construct,
            Some(self.ast.node_kind(node.node_id())),
            node.span(self.ast),
        )
    }

    fn with_recursion<N: swc_next_ecma_ast::AstNode + GetSpan, R>(
        &mut self,
        node: N,
        format: impl FnOnce(&mut Self) -> Result<R, FormatError>,
    ) -> Result<R, FormatError> {
        let _scope = self.shared_recursion_scope(node)?;
        format(self)
    }

    #[inline(always)]
    fn recursion_scope<N: swc_next_ecma_ast::AstNode + GetSpan>(
        &self,
        node: N,
    ) -> Result<Option<RecursionScope<'ast>>, FormatError> {
        let recursion = self.recursion;
        recursion
            .enter_node(node.node_id(), false)
            .map_err(|_| self.recursion_limit_error(node))
    }

    /// Record the node so another entry for it can reuse this scope.
    fn shared_recursion_scope<N: swc_next_ecma_ast::AstNode + GetSpan>(
        &self,
        node: N,
    ) -> Result<Option<RecursionScope<'ast>>, FormatError> {
        self.recursion
            .enter_node(node.node_id(), true)
            .map_err(|_| self.recursion_limit_error(node))
    }

    #[cold]
    #[inline(never)]
    fn recursion_limit_error<N: swc_next_ecma_ast::AstNode + GetSpan>(
        &self,
        node: N,
    ) -> FormatError {
        self.unsupported("nesting depth", node)
    }

    fn generated_frame_scope<N: swc_next_ecma_ast::AstNode + GetSpan>(
        &self,
        owner: N,
    ) -> Result<RecursionScope<'ast>, FormatError> {
        self.recursion
            .enter_frame()
            .map_err(|_| self.unsupported("nesting depth", owner))
    }

    fn with_recursion_scope<R>(
        &mut self,
        format: impl FnOnce(&mut Self) -> Result<R, FormatError>,
    ) -> Result<R, FormatError> {
        let _scope = self.anonymous_recursion_scope()?;
        format(self)
    }

    fn anonymous_recursion_scope(&self) -> Result<RecursionScope<'ast>, FormatError> {
        let recursion = self.recursion;
        recursion.enter_anonymous().map_err(|_| {
            FormatError::unsupported(
                "nesting depth",
                None,
                self.ast.root_program().span(self.ast),
            )
        })
    }
}

#[cfg(test)]
fn with_first_statement<T>(
    source: &str,
    check: impl FnOnce(&mut Formatter<'_, '_>, swc_next_ecma_ast::Stmt) -> T,
) -> T {
    with_first_statement_in(source, swc_next_ecma_ast::Lang::Ts, check)
}

#[cfg(test)]
fn with_first_statement_in<T>(
    source: &str,
    lang: swc_next_ecma_ast::Lang,
    check: impl FnOnce(&mut Formatter<'_, '_>, swc_next_ecma_ast::Stmt) -> T,
) -> T {
    let allocator = swc_next_allocator::Allocator::new();
    let parser = swc_next_ecma_parser::Options {
        lang,
        ..Default::default()
    };
    let parsed = crate::EcmaDocumentProducer::new(parser)
        .parse(&allocator, source)
        .unwrap();
    // SAFETY: The formatter only reads handles from this unmodified AST.
    let ast = unsafe { parsed.ast() };
    let first = ast.root_program().body(ast).iter().next().unwrap();
    let mut formatter = Formatter::new(ast, FormatOptions::prettier(), &allocator);
    check(&mut formatter, ast.get_node_in_sub_range(first))
}

#[cfg(test)]
fn with_statement_claims(
    source: &str,
    check: impl Fn(&Formatter<'_, '_>, swc_next_ecma_ast::Stmt),
) {
    with_first_statement(source, |f, statement| {
        check(f, statement);
        for _ in f.ast.comments() {
            f.comments.take(1);
            check(f, statement);
        }
    });
}

#[cfg(test)]
fn assert_output_after_claims(source: &str, expected: &str) {
    assert_output_after_claims_in(source, swc_next_ecma_ast::Lang::Ts, expected)
}

#[cfg(test)]
fn assert_output_after_claims_in(source: &str, lang: swc_next_ecma_ast::Lang, expected: &str) {
    with_first_statement_in(source, lang, |base, _| {
        let comments = base.ast.comments();
        for claimed in 0..=comments.len() {
            let mut formatter = Formatter::new(base.ast, base.options, base.allocator);
            formatter.comments.claim(&comments[..claimed]).unwrap();
            let mut writer = Writer::new(base.allocator);
            formatter.format_program(&mut writer).unwrap();
            let output = writer.finish().print(base.options.into());
            assert!(output.contains(expected), "{output}");
            for comment in comments {
                let text = base.source(comment.span);
                let remaining = comments[claimed..]
                    .iter()
                    .filter(|other| base.source(other.span) == text)
                    .count();
                assert_eq!(output.matches(text).count(), remaining);
            }
        }
    });
}

#[cfg(test)]
fn with_first_expression<T>(
    source: &str,
    check: impl FnOnce(&mut Formatter<'_, '_>, swc_next_ecma_ast::Expr) -> T,
) -> T {
    with_first_statement(source, |formatter, statement| {
        let StmtData::ExpressionStatement(statement) = formatter.ast.stmt_data(statement) else {
            panic!("expected an expression statement")
        };
        check(formatter, statement.expression(formatter.ast))
    })
}

#[cfg(test)]
fn with_call_claims(
    source: &str,
    check: impl Fn(&mut Formatter<'_, '_>, swc_next_ecma_ast::CallExpression),
) {
    use swc_next_ecma_ast::ExprData;

    with_first_expression(source, |base, expression| {
        let ast = base.ast;
        let expression = match ast.expr_data(expression) {
            ExprData::ChainExpression(chain) => chain.expression(ast),
            _ => expression,
        };
        let ExprData::CallExpression(call) = ast.expr_data(expression) else {
            panic!("expected a call")
        };
        for count in 0..=ast.comments().len() {
            let mut formatter = Formatter::new(ast, base.options, base.allocator);
            formatter.comments.claim(&ast.comments()[..count]).unwrap();
            check(&mut formatter, call);
        }
    });
}
