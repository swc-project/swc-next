//! `core-js@3` polyfill injection pass ported from `swc_ecma_preset_env`.
//!
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/lib.rs#L413>.

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexSet;
use rustc_hash::FxBuildHasher;
use swc_next_ecma_ast::*;

use crate::{
    common::{build, resolver::context::Resolver},
    env::{Engine, ResolvedTarget, Target, TargetError, Version},
};

mod corejs3;

/// Polyfill injection mode.
///
/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/lib.rs#L626>.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolyfillMode {
    Entry,
    Usage,
}

/// Resolved target environments for `core-js@3` compatibility filtering.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PolyfillTargets {
    /// Modern default (`esnext`): assumes all standard features are natively
    /// supported so auto-detection injects nothing, while explicit `modules`
    /// overrides still apply.
    #[default]
    EsNext,
    /// No target filter; inject all matching `core-js@3` modules.
    Any,
    /// Minimum supported versions per engine.
    Engines(BTreeMap<Engine, Version>),
    /// Valid browserslist query matched no releases; inject nothing (matches Babel/SWC).
    EmptyQuery,
}

/// High-level `core-js@3` polyfill configuration that resolves targets and validates options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolyfillConfig {
    pub mode: PolyfillMode,
    pub corejs: Version,
    pub target: Option<Target>,
    pub proposals: bool,
    pub modules: BTreeMap<String, bool>,
    pub import_source: Option<String>,
}

impl PolyfillConfig {
    /// Resolve targets and validate `core-js@3` configuration into concrete [`PolyfillOptions`].
    pub fn to_polyfill_options(
        &self,
        default_target: Option<&Target>,
    ) -> Result<PolyfillOptions, TargetError> {
        if self.corejs.0 != 3 {
            return Err(TargetError(format!(
                "Unsupported core-js major version {}; only core-js@3 is supported",
                self.corejs.0
            )));
        }

        let effective_target = self.target.as_ref().or(default_target);
        let targets = match effective_target {
            None => PolyfillTargets::EsNext,
            Some(target) => match target.resolve()? {
                ResolvedTarget::Edition(edition) => {
                    return Err(TargetError(format!(
                        "Polyfill target cannot be an ES edition (`{edition}`); specify a browserslist query or engine versions"
                    )));
                }
                ResolvedTarget::Engines(engines) => PolyfillTargets::Engines(engines),
                ResolvedTarget::EmptyQuery => PolyfillTargets::EmptyQuery,
            },
        };

        let mut include = BTreeSet::new();
        let mut exclude = BTreeSet::new();
        for (module, &enabled) in &self.modules {
            if !corejs3::data::is_known_module(module) {
                return Err(TargetError(format!(
                    "Unknown core-js module: `{module}`"
                )));
            }
            if enabled {
                include.insert(module.clone());
            } else {
                exclude.insert(module.clone());
            }
        }

        Ok(PolyfillOptions {
            mode: self.mode,
            targets,
            corejs: self.corejs,
            proposals: self.proposals,
            include,
            exclude,
            import_source: self
                .import_source
                .clone()
                .unwrap_or_else(|| "core-js".to_owned()),
        })
    }
}

/// Concrete execution options for the `core-js@3` polyfill pass.
///
/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/lib.rs#L413>.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolyfillOptions {
    pub mode: PolyfillMode,
    pub targets: PolyfillTargets,
    pub corejs: Version,
    pub proposals: bool,
    pub include: BTreeSet<String>,
    pub exclude: BTreeSet<String>,
    pub import_source: String,
}

impl Default for PolyfillOptions {
    fn default() -> Self {
        Self {
            mode: PolyfillMode::Usage,
            targets: PolyfillTargets::EsNext,
            corejs: Version(3, 0, 0),
            proposals: false,
            include: BTreeSet::new(),
            exclude: BTreeSet::new(),
            import_source: "core-js".to_owned(),
        }
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/lib.rs#L428>.
pub(crate) fn transform(ast: &mut Ast<'_>, resolver: &mut Resolver, options: &PolyfillOptions) {
    if options.targets == PolyfillTargets::EmptyQuery {
        return;
    }

    let (required, removed_imports): (IndexSet<&'static str, FxBuildHasher>, Vec<usize>) =
        match options.mode {
            PolyfillMode::Usage => {
                if options.targets == PolyfillTargets::EsNext {
                    (IndexSet::default(), Vec::new())
                } else {
                    let mut visitor = corejs3::usage::UsageVisitor::new(
                        ast,
                        &options.targets,
                        options.proposals,
                        options.corejs,
                    );
                    ast.root_program().visit_with(&mut visitor);
                    (visitor.required, Vec::new())
                }
            }
            PolyfillMode::Entry => {
                let mut entry =
                    corejs3::entry::Entry::new(&options.targets, options.corejs, options.proposals);
                entry.collect(ast);
                (entry.imports, entry.removed_imports)
            }
        };

    let prefix = options.import_source.trim_end_matches('/');
    let prefix = if prefix.is_empty() { "core-js" } else { prefix };

    let modules: BTreeSet<String> = required
        .iter()
        .filter(|s| {
            !s.starts_with("esnext") || !required.contains(s.replace("esnext", "es").as_str())
        })
        .filter(|s| !options.exclude.contains(**s))
        .map(|s| format!("{prefix}/modules/{s}.js"))
        .chain(
            options
                .include
                .iter()
                .map(|s| format!("{prefix}/modules/{s}.js")),
        )
        .collect();

    if modules.is_empty() && removed_imports.is_empty() {
        return;
    }

    let program = ast.root_program();
    let span = program.span(ast);
    let is_module = ast.is_module();

    let mut new_body = Vec::with_capacity(modules.len() + program.body(ast).len());
    for specifier in modules {
        let value = ast.add_wtf8(specifier.as_str().into());
        let literal = ast.string_literal(DUMMY_SP, value, AstUtf8::EMPTY);
        if is_module {
            new_body.push(Stmt::ImportDeclaration(ast.import_declaration(
                span,
                SubRange::empty(),
                literal,
                SubRange::empty(),
                None,
                ImportOrExportKind::Value,
            )));
        } else {
            let require = resolver.marked_reference(ast, "require", true);
            let call = build::call(ast, require, [Expr::StringLiteral(literal)], false);
            new_body.push(Stmt::ExpressionStatement(
                ast.expression_statement(DUMMY_SP, call),
            ));
        }
    }

    let mut removed_iter = removed_imports.into_iter().peekable();
    for (idx, slot) in program.body(ast).iter().enumerate() {
        let stmt = ast.get_node_in_sub_range(slot);
        if removed_iter.peek() == Some(&idx) {
            removed_iter.next();
            continue;
        }
        new_body.push(stmt);
    }

    let body = ast.add_sub_range(new_body);
    program.set_body(ast, body);
}
