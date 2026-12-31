//! Test-only postconditions on the emitted program. Choose checks from the
//! resolved options even if the input scan skipped lowering altogether.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, NodeKind, NodeKindData, NodeKindSet, WalkFilter, brand::Brand};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

use crate::{TransformerOptions, module, plugins};

type Predicate =
    for<'id> fn(&Ast<'_, Brand<'id>>, NodeKindData<Brand<'id>>, &TransformerOptions) -> bool;

struct Check {
    name: &'static str,
    kinds: NodeKindSet,
    matches: Predicate,
}

pub(crate) struct Checks<'a> {
    pub options: &'a TransformerOptions,
    rules: Vec<Check>,
    kinds: NodeKindSet,
}

impl Checks<'_> {
    pub fn absent(&mut self, name: &'static str, kinds: &[NodeKind]) {
        self.absent_set(name, NodeKindSet::of(kinds));
    }

    pub fn absent_set(&mut self, name: &'static str, kinds: NodeKindSet) {
        self.add(name, kinds, |_, _, _| true);
    }

    pub fn reject(&mut self, name: &'static str, kinds: &[NodeKind], matches: Predicate) {
        self.add(name, NodeKindSet::of(kinds), matches);
    }

    fn add(&mut self, name: &'static str, kinds: NodeKindSet, matches: Predicate) {
        self.kinds = self.kinds.union(kinds);
        self.rules.push(Check {
            name,
            kinds,
            matches,
        });
    }
}

// Derive the filter and typed match from the same node kind. Expand the
// predicate tokens directly so rust-analyzer can complete unfinished calls.
macro_rules! feature_checks {
    ($feature:ident => $kind:ident;) => {
        pub(crate) fn checks(checks: &mut $crate::checks::Checks<'_>) {
            if checks.options.should_lower($crate::Feature::$feature) {
                checks.absent(stringify!($feature), &[swc_next_ecma_ast::NodeKind::$kind]);
            }
        }
    };
    ($($feature:ident => $kind:ident($ast:ident, $node:ident) { $($test:tt)* })+) => {
        pub(crate) fn checks(checks: &mut $crate::checks::Checks<'_>) {
            $(
                if checks.options.should_lower($crate::Feature::$feature) {
                    checks.reject(
                        stringify!($feature),
                        &[swc_next_ecma_ast::NodeKind::$kind],
                        |$ast, node, _| {
                            let swc_next_ecma_ast::NodeKindData::$kind($node) = node else {
                                return false;
                            };
                            $($test)*
                        },
                    );
                }
            )+
        }
    };
}
pub(crate) use feature_checks;

/// Reparse once so that literal spelling and syntax introduced by another
/// plug-in are checked exactly as they reach the target runtime.
pub fn check_output(
    source: &str,
    parser: Options,
    options: &TransformerOptions,
) -> Result<(), String> {
    let mut checks = Checks {
        options,
        rules: Vec::new(),
        kinds: NodeKindSet::EMPTY,
    };
    plugins::typescript::checks(&mut checks);
    plugins::react::checks(&mut checks);
    plugins::async_functions::checks(&mut checks);
    plugins::bigint::checks(&mut checks);
    plugins::class::checks(&mut checks);
    plugins::explicit_resource_management::checks(&mut checks);
    plugins::exponentiation::checks(&mut checks);
    plugins::export_namespace_from::checks(&mut checks);
    plugins::json_strings::checks(&mut checks);
    plugins::logical_assignment::checks(&mut checks);
    plugins::nested_rest_binding::checks(&mut checks);
    plugins::nullish_coalescing::checks(&mut checks);
    plugins::numeric_separator::checks(&mut checks);
    plugins::object_rest_spread::checks(&mut checks);
    plugins::optional_catch_binding::checks(&mut checks);
    plugins::optional_chaining::checks(&mut checks);
    plugins::regexp::checks(&mut checks);
    plugins::template_literal_revision::checks(&mut checks);
    plugins::polyfill::checks(&mut checks);
    module::checks(&mut checks);

    let allocator = Allocator::default();
    let parsed = Parser::init(&allocator, source, parser, NoTokenParserConfig).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!(
            "invalid {:?} output at {}..{}: {}",
            parser.lang, error.span.start, error.span.end, error.message
        ));
    }
    if checks.kinds.is_empty() {
        return Ok(());
    }
    let mut result = Ok(());
    parsed.ast.with(|ast| {
        ast.any_node(ast.root_program(), &WalkFilter::new(checks.kinds), |node| {
            let Some(check) = checks.rules.iter().find(|rule| {
                rule.kinds.contains(node.kind()) && (rule.matches)(ast, node, options)
            }) else {
                return false;
            };
            let span = ast.span(node.node_id());
            result = Err(format!(
                "{} check failed on {:?} at output bytes {}..{}",
                check.name,
                node.kind(),
                span.start,
                span.end
            ));
            true
        });
    });
    result
}
