use std::collections::{BTreeMap, BTreeSet};

use super::tables::{ENGINES, MINIMUMS, MODULES, VERSIONS};
use crate::{
    ResolvedTarget,
    features::{TargetError, Version},
};

/// Where to look for the required core-js modules.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PolyfillMode {
    /// Expand side-effect imports of core-js entry points.
    Entry,
    /// Collect built-in references during lowering.
    Usage,
}

/// An index into the sorted module list. The resolved mapping may select a
/// proposal from an older core-js release in place of a stable module.
pub(super) type Id = u16;

/// Runtime dependencies selected for an installed core-js release.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PolyfillOptions {
    pub(super) mode: PolyfillMode,
    pub(super) mapping: Box<[Option<Id>]>,
    pub(super) include: BTreeSet<Id>,
}

pub(super) fn module_id(name: &str) -> Option<Id> {
    MODULES
        .binary_search_by_key(&name, |entry| entry.0)
        .ok()
        .map(|index| index as Id)
}

impl PolyfillOptions {
    /// Select modules for an installed core-js 3 release. A target must
    /// specify engines or a Browserslist query. An ES edition alone
    /// supplies no runtime data and returns an error.
    ///
    /// Set a module to `true` to force inclusion or `false` to exclude it.
    /// With no target only forced modules are selected. In usage mode,
    /// `proposals` enables proposal modules. A query matching no releases
    /// returns `Ok(None)` and leaves the file untouched.
    pub fn resolve(
        mode: PolyfillMode,
        core_js: &str,
        target: Option<&ResolvedTarget>,
        proposals: bool,
        modules: &BTreeMap<String, bool>,
    ) -> Result<Option<Self>, TargetError> {
        let version = core_js
            .parse::<Version>()
            .map_err(|_| TargetError(format!("Invalid core-js version `{core_js}`")))?;
        if version.0 != 3 {
            return Err(TargetError("Only core-js 3.x is supported".into()));
        }
        let mut include = BTreeSet::new();
        let mut exclude = BTreeSet::new();
        for (name, enabled) in modules {
            let id = module_id(name)
                .ok_or_else(|| TargetError(format!("Unknown core-js module `{name}`")))?;
            if *enabled {
                include.insert(id);
            } else {
                exclude.insert(id);
            }
        }
        let mut mapping = Vec::new();
        if let Some(target) = target {
            let engines = target.engines.as_ref().ok_or_else(|| {
                TargetError(
                    "A polyfill target requires engine versions or a Browserslist query".into(),
                )
            })?;
            if engines.is_empty() {
                return Ok(None);
            }
            let engines: Vec<_> = engines
                .iter()
                .map(|(name, &version)| (ENGINES.binary_search(&name.as_str()).ok(), version))
                .collect();
            // Many modules share the same compatibility row.
            let native: Vec<_> = MINIMUMS
                .iter()
                .map(|row| {
                    engines.iter().all(|&(column, version)| {
                        column.is_some_and(|index| {
                            let minimum = row[index];
                            minimum != 0 && VERSIONS[usize::from(minimum - 1)] <= version
                        })
                    })
                })
                .collect();
            for (index, &(name, minor, row)) in MODULES.iter().enumerate() {
                let id = index as Id;
                let resolved = if native[usize::from(row)]
                    || exclude.contains(&id)
                    || (mode == PolyfillMode::Usage && !proposals && name.starts_with("esnext."))
                {
                    None
                } else if u32::from(minor) <= version.1 {
                    Some(id)
                } else if mode == PolyfillMode::Usage && proposals {
                    name.strip_prefix("es.")
                        .and_then(|suffix| module_id(&format!("esnext.{suffix}")))
                        .filter(|&id| {
                            u32::from(MODULES[usize::from(id)].1) <= version.1
                                && !exclude.contains(&id)
                        })
                } else {
                    None
                };
                mapping.push(resolved);
            }
        }
        if mode == PolyfillMode::Usage && include.is_empty() && mapping.iter().all(Option::is_none)
        {
            return Ok(None);
        }
        Ok(Some(Self {
            mode,
            mapping: mapping.into_boxed_slice(),
            include,
        }))
    }
}
