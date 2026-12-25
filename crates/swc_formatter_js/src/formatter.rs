//! JavaScript and TypeScript syntax rules meet at [`crate::ast_to_writer`] for both
//! source and AST input. [`expressions`] reports its emitted head to [`statements`]
//! for ASI. Call argument layouts live in `expressions/arguments/layout.rs`,
//! their separators in [`lists`], and sparse array commas in [`array_slots`].
//!
//! For a typed initializer, start in [`variables`]. It owns the declaration
//! around `=`. [`types`] owns the annotation, including the argument lists in
//! [`types::generics`]. These rules supply legal layouts to the Doc printer.
//!
//! A comment claim records printing progress. Advancing the cursor must preserve
//! which source operand a directive protects.

mod array_slots;
mod bindings;
mod candidates;
mod classes;
mod comments;

mod decorators;
mod embedded_templates;
mod es5_identifier;
mod expressions;
mod fragments;
mod functions;
mod heritage;
mod jsx;
mod line_layout;
mod lists;
mod literals;
mod member_separator;
mod parameters;
mod property_keys;
mod range;
mod restricted;
mod source;
mod statements;
mod suppression;
mod templates;
mod ternary;
#[cfg(test)]
mod test_support;
mod types;
mod variables;

use std::cell::Cell;

use swc_next_ecma_ast::{Ast, AwaitExpression, GetSpan, NodeId, Span, StmtData};
use swc_next_formatter_host::InputOrigin;

use self::candidates::SourceObjectObservation;
use self::comments::{CommentCursor, FileCommentAnalysis};
use self::range::RangeFormatting;
use self::statements::{StatementItems, StatementSequenceKind};
use crate::{FormatError, FormatOptions, document::Writer};
pub(crate) use embedded_templates::EmbeddedTemplates;

const MAX_RECURSION_DEPTH: usize = if cfg!(debug_assertions) { 32 } else { 128 };

pub(crate) struct Formatter<'ast, 'host> {
    ast: &'ast Ast<'ast>,
    pub(crate) template_host: Option<&'host swc_next_formatter_host::FormatContext<'ast, 'host>>,
    pub(crate) allocator: &'ast swc_next_allocator::Allocator,
    options: FormatOptions,
    input_origin: InputOrigin,
    embedded: bool,
    fragment_boundary: fragments::Boundary,
    range: Option<Box<RangeFormatting<'ast>>>,
    pub(crate) embedded_templates: Option<Box<EmbeddedTemplates<'ast>>>,
    annotated_templates: Box<[(u32, embedded_templates::TemplateLanguage)]>,
    comments: CommentCursor<'ast>,
    suppressions: &'ast [Span],

    jsx_verbatim_attributes: std::cell::OnceCell<Vec<Span>>,
    has_jsdoc: bool,
    has_suppression: bool,

    enclosing_await: Option<AwaitExpression>,
    for_initializer_span: Option<Span>,
    comparison_lists: Vec<expressions::comparisons::ComparisonList>,

    source_object_observation: SourceObjectObservation,
    signature_return_body: types::callable::SignatureReturnBody<'ast>,
    recursion: &'ast RecursionState,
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
    #[cfg(test)]
    pub(crate) fn new(
        ast: &'ast Ast<'ast>,
        options: FormatOptions,
        allocator: &'ast swc_next_allocator::Allocator,
    ) -> Self {
        Self::for_program(
            ast,
            options,
            allocator,
            InputOrigin::Unspecified,
            false,
            None,
        )
    }

    pub(crate) fn for_program(
        ast: &'ast Ast<'ast>,
        options: FormatOptions,
        allocator: &'ast swc_next_allocator::Allocator,
        input_origin: InputOrigin,
        embedded: bool,
        embedded_templates: Option<Box<EmbeddedTemplates<'ast>>>,
    ) -> Self {
        let FileCommentAnalysis {
            annotated_templates,
            suppressions,
            has_jsdoc,
        } = FileCommentAnalysis::new(ast, allocator, embedded_templates.is_some());
        let has_suppression = !suppressions.is_empty();

        Self {
            ast,
            allocator,
            options,
            input_origin,
            embedded,
            fragment_boundary: fragments::Boundary::Ordinary,
            range: None,
            embedded_templates,
            annotated_templates,
            template_host: None,
            comments: CommentCursor::new(ast.comments()),
            suppressions,
            has_jsdoc,

            jsx_verbatim_attributes: std::cell::OnceCell::new(),
            has_suppression,

            enclosing_await: None,
            for_initializer_span: None,
            comparison_lists: Vec::new(),

            source_object_observation: SourceObjectObservation::Inactive,
            signature_return_body: types::callable::SignatureReturnBody::Off,
            recursion: allocator.alloc(RecursionState {
                current: Cell::new(RecursionFrame {
                    depth: 0,
                    node: None,
                }),
            }),
        }
    }

    // A host can place a guest at any column and reprint its Doc. Keep
    // optional groups intact when the surrounding layout is unknown.
    fn standalone_layout(&self) -> Option<swc_next_formatter_core::PrintOptions> {
        (!self.embedded).then(|| self.options.into())
    }

    pub(crate) fn format_program(&mut self, writer: &mut Writer<'ast>) -> Result<(), FormatError> {
        let program = self.ast.root_program();
        let has_statements = || {
            !program.directives(self.ast).is_empty()
                || program.body(self.ast).iter().any(|id| {
                    !matches!(
                        self.ast.stmt_data(self.ast.get_node_in_sub_range(id)),
                        StmtData::EmptyStatement(_)
                    )
                })
        };
        // With no comment-owning child, an ignore directive belongs to the program.
        if self.has_suppression && !has_statements() {
            let source = self.ast.source();
            let start = if source.starts_with('\u{feff}') { 3 } else { 0 };
            let body = if self.embedded {
                source.trim_end_matches(['\r', '\n'])
            } else {
                source
            };
            return self.format_verbatim(Span::new(start, body.len() as u32), writer);
        }
        let hashbang = program.hashbang(self.ast);
        if let Some(hashbang) = hashbang {
            writer.text("#!");
            writer.text(self.ast.get_utf8(hashbang.value(self.ast)));
            // The complete payload, including trailing whitespace, is significant.
            if !self.embedded || self.comments.first().is_some() || has_statements() {
                writer.literal_line();
            }
        }
        let ast = self.ast;
        let has_content = self.format_statement_sequence(
            StatementItems::new(Some(program.directives(ast)), program.body(ast)),
            program.span(ast),
            StatementSequenceKind::Program {
                hashbang_end: hashbang.map(|node| node.span(ast).end),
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
        if has_content.has_content && !self.embedded {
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
                Span::new(0, self.ast.source().len() as u32),
            )
        })
    }
}
