//! `core-js@3` entry-mode polyfill expansion.
//!
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L39>.

use indexmap::IndexSet;
use rustc_hash::FxBuildHasher;
use swc_next_ecma_ast::*;

use super::data;
use crate::{env::Version, polyfill::PolyfillTargets};

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L40>.
pub(crate) struct Entry<'a> {
    targets: &'a PolyfillTargets,
    corejs_version: Version,
    proposals: bool,
    pub(crate) imports: IndexSet<&'static str, FxBuildHasher>,
    pub(crate) removed_imports: Vec<usize>,
}

impl<'a> Entry<'a> {
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L49>.
    pub(crate) fn new(
        targets: &'a PolyfillTargets,
        corejs_version: Version,
        proposals: bool,
    ) -> Self {
        debug_assert_eq!(corejs_version.0, 3);
        Self {
            targets,
            corejs_version,
            proposals,
            imports: Default::default(),
            removed_imports: Vec::new(),
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L63>.
    fn add(&mut self, src: &str) -> bool {
        let Some(features) = data::entries_get(src) else {
            return false;
        };

        self.imports.extend(features.filter_map(|f| {
            data::resolve_module(f, self.targets, self.corejs_version, self.proposals)
        }));

        true
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L103>.
    pub(crate) fn collect(&mut self, ast: &Ast<'_>) {
        let body = ast.root_program().body(ast);
        for (idx, slot) in body.iter().enumerate() {
            let stmt = ast.get_node_in_sub_range(slot);
            let StmtData::ImportDeclaration(import) = ast.stmt_data(stmt) else {
                continue;
            };
            if !import.specifiers(ast).is_empty() {
                continue;
            }
            let src = ast.get_wtf8(import.source(ast).value(ast)).to_string_lossy();
            if self.add(src.as_ref()) {
                self.removed_imports.push(idx);
            }
        }
    }
}
