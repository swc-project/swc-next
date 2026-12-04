//! `core-js@3` entry-mode polyfill expansion.
//!
//! SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L39>.

use indexmap::IndexSet;
use rustc_hash::FxBuildHasher;
use swc_next_ecma_ast::*;

use super::data;
use crate::{env::Version, polyfill::PolyfillTargets};

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L40>.
pub(crate) struct Entry<'a> {
    targets: &'a PolyfillTargets,
    corejs_version: Version,
    pub(crate) imports: IndexSet<u16, FxBuildHasher>,
    pub(crate) removed_imports: Vec<usize>,
}

impl<'a> Entry<'a> {
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L49>.
    pub(crate) fn new(targets: &'a PolyfillTargets, corejs_version: Version) -> Self {
        debug_assert_eq!(corejs_version.0, 3);
        Self {
            targets,
            corejs_version,
            imports: Default::default(),
            removed_imports: Vec::new(),
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L63>.
    fn add(&mut self, src: &str) -> bool {
        let Some(features) = data::entries_get(src) else {
            return false;
        };

        self.imports.extend(features.iter().copied().filter(|&id| {
            match self.targets {
                PolyfillTargets::EsNext | PolyfillTargets::EmptyQuery => return false,
                PolyfillTargets::Engines(engines) if !engines.is_empty() => {
                    let feature = data::compat_entries(id);
                    if !feature.is_empty() && !data::should_enable(engines, feature, true) {
                        return false;
                    }
                }
                PolyfillTargets::Any | PolyfillTargets::Engines(_) => {}
            }

            if let Some(version) = data::module_version(id) {
                return version <= self.corejs_version;
            }

            true
        }));

        true
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L103>.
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
            let src = ast
                .get_wtf8(import.source(ast).value(ast))
                .to_string_lossy();
            if self.add(src.as_ref()) {
                self.removed_imports.push(idx);
            }
        }
    }
}
