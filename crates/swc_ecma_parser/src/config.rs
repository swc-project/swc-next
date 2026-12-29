use swc_next_ecma_ast::{AstCtx, Diagnostic};

use crate::parser::{FragmentContext, ParseReturn, Parser};

pub trait ParserConfig: Clone {
    fn tokens(&self) -> bool;

    #[doc(hidden)]
    fn parse_program_fragment<'a>(
        parser: Parser<'a, Self>,
        fragment_context: FragmentContext,
    ) -> ParseReturn<'a> {
        parser.parse_program_fragment_impl(fragment_context)
    }

    #[doc(hidden)]
    fn parse_expression_fragment<'a>(
        parser: Parser<'a, Self>,
        fragment_context: FragmentContext,
    ) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_expression_fragment_impl(fragment_context)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct TokenParserConfig;

impl ParserConfig for TokenParserConfig {
    #[inline]
    fn tokens(&self) -> bool {
        true
    }

    fn parse_program_fragment<'a>(
        parser: Parser<'a, Self>,
        fragment_context: FragmentContext,
    ) -> ParseReturn<'a> {
        parser.parse_program_fragment_impl(fragment_context)
    }

    fn parse_expression_fragment<'a>(
        parser: Parser<'a, Self>,
        fragment_context: FragmentContext,
    ) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_expression_fragment_impl(fragment_context)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct NoTokenParserConfig;

impl ParserConfig for NoTokenParserConfig {
    #[inline]
    fn tokens(&self) -> bool {
        false
    }

    fn parse_program_fragment<'a>(
        parser: Parser<'a, Self>,
        fragment_context: FragmentContext,
    ) -> ParseReturn<'a> {
        parser.parse_program_fragment_impl(fragment_context)
    }

    fn parse_expression_fragment<'a>(
        parser: Parser<'a, Self>,
        fragment_context: FragmentContext,
    ) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_expression_fragment_impl(fragment_context)
    }
}
