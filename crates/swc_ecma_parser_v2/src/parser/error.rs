//! Cold diagnostic reporting helpers.
//!
//! Every function here is `#[cold] #[inline(never)]` so error strings and
//! diagnostic construction never pollute hot parser code or L1i cache.

use std::borrow::Cow;

use swc_next_ecma_ast::{Diagnostic, Severity, Span};

use crate::{config::ParserConfig, lexer::LexicalError, token::TokenKind};

use super::ParserImpl;

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    #[cold]
    #[inline(never)]
    pub(crate) fn error(&mut self, span: Span, message: &'static str) {
        self.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            message: Cow::Borrowed(message),
            span,
            help: None,
            labels: Vec::new(),
        });
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn error_owned(&mut self, span: Span, message: String) {
        self.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            message: Cow::Owned(message),
            span,
            help: None,
            labels: Vec::new(),
        });
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn report_expected(&mut self, expected: TokenKind) {
        let span = self.cur.span();
        let found = self.cur.kind.as_str();
        let exp = expected.as_str();
        self.error_owned(span, format!("Expected '{exp}', found '{found}'"));
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn report_unexpected(&mut self) {
        let span = self.cur.span();
        let found = self.cur.kind.as_str();
        self.error_owned(span, format!("Unexpected token '{found}'"));
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn report_lexical_error(&mut self, err: LexicalError, pos: u32) {
        let end = (pos + 1).min(self.source.len() as u32);
        self.error(Span::new(pos, end), err.message());
    }
}
