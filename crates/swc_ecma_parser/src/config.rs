use std::ops::Range;

use swc_next_ecma_ast::{AstCtx, Diagnostic};

use crate::{
    ModuleStatus,
    parser::{FragmentContext, ParseReturn, Parser},
};

/// Compile-time configuration for [`Parser`] (for example, whether tokens are collected).
///
/// # Monomorphization sharing
///
/// Because [`Parser`] is generic over `C: ParserConfig`, calling a generic parsing entry point
/// directly from downstream crates causes rustc to monomorphize a separate copy of the parser
/// inside each calling crate. Even with fat LTO, distinct per-crate instantiations are not
/// always merged, which significantly bloats binaries that link multiple parser callers (such
/// as `swc_next`, `swc_next_ecma_minifier`, `swc_next_formatter_js`, and
/// `swc_next_markdown_parser`).
///
/// To keep a single shared instantiation per built-in config inside `swc_next_ecma_parser`,
/// every public parsing entry point on [`Parser`] dispatches through a `#[doc(hidden)]` method
/// on this trait that has concrete overrides on [`TokenParserConfig`] and
/// [`NoTokenParserConfig`]. New public parsing entry points on [`Parser`] must follow the same
/// pattern; leaving an entry point generic causes its downstream callers to emit an extra copy
/// of the parser alongside the shared one.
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

    #[doc(hidden)]
    fn module_needs_more_input<'a>(parser: Parser<'a, Self>) -> bool {
        parser.module_needs_more_input_impl()
    }

    #[doc(hidden)]
    fn module_prefixes<'a>(
        parser: Parser<'a, Self>,
        prefixes: &mut [Range<u32>],
        is_bound: &mut dyn FnMut(&str) -> bool,
    ) -> ModuleStatus {
        parser.module_prefixes_impl(prefixes, is_bound)
    }

    #[doc(hidden)]
    fn expression_container_end<'a>(parser: Parser<'a, Self>) -> Option<u32> {
        parser.expression_container_end_impl()
    }

    #[doc(hidden)]
    fn expression_container<'a>(parser: Parser<'a, Self>) -> Option<(u32, Option<&'a str>)> {
        parser.expression_container_impl()
    }

    #[doc(hidden)]
    fn parse_parameters<'a>(parser: Parser<'a, Self>) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_parameters_impl()
    }

    #[doc(hidden)]
    fn parse_type_parameters<'a>(parser: Parser<'a, Self>) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_type_parameters_impl()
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

    fn module_needs_more_input<'a>(parser: Parser<'a, Self>) -> bool {
        parser.module_needs_more_input_impl()
    }

    fn module_prefixes<'a>(
        parser: Parser<'a, Self>,
        prefixes: &mut [Range<u32>],
        is_bound: &mut dyn FnMut(&str) -> bool,
    ) -> ModuleStatus {
        parser.module_prefixes_impl(prefixes, is_bound)
    }

    fn expression_container_end<'a>(parser: Parser<'a, Self>) -> Option<u32> {
        parser.expression_container_end_impl()
    }

    fn expression_container<'a>(parser: Parser<'a, Self>) -> Option<(u32, Option<&'a str>)> {
        parser.expression_container_impl()
    }

    fn parse_parameters<'a>(parser: Parser<'a, Self>) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_parameters_impl()
    }

    fn parse_type_parameters<'a>(parser: Parser<'a, Self>) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_type_parameters_impl()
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

    fn module_needs_more_input<'a>(parser: Parser<'a, Self>) -> bool {
        parser.module_needs_more_input_impl()
    }

    fn module_prefixes<'a>(
        parser: Parser<'a, Self>,
        prefixes: &mut [Range<u32>],
        is_bound: &mut dyn FnMut(&str) -> bool,
    ) -> ModuleStatus {
        parser.module_prefixes_impl(prefixes, is_bound)
    }

    fn expression_container_end<'a>(parser: Parser<'a, Self>) -> Option<u32> {
        parser.expression_container_end_impl()
    }

    fn expression_container<'a>(parser: Parser<'a, Self>) -> Option<(u32, Option<&'a str>)> {
        parser.expression_container_impl()
    }

    fn parse_parameters<'a>(parser: Parser<'a, Self>) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_parameters_impl()
    }

    fn parse_type_parameters<'a>(parser: Parser<'a, Self>) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
        parser.parse_type_parameters_impl()
    }
}
