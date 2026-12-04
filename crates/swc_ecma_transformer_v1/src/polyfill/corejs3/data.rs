//! Generated `core-js@3` compatibility, entry, version, and builtin lookup tables.
//!
//! Data is extracted from `core-js-compat` and `swc_ecma_preset_env` at commit
//! `3ad7952d41f6ee568ce1e7084a44e2b6aafa3752` (MIT-licensed `core-js` data).
//!
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L1>.
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L1>.
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/compat.rs#L1>.

use std::collections::BTreeMap;

use crate::{
    env::{Engine, Version},
    polyfill::PolyfillTargets,
};

include!(concat!(env!("OUT_DIR"), "/corejs3_data.rs"));

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L5>.
pub(super) const POSSIBLE_GLOBAL_OBJECTS: &[&str] = &["global", "globalThis", "self", "window"];

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/build.rs#L459>.
const COMMON_ITERATORS: &[&str] = &[
    "es.array.iterator",
    "web.dom-collections.iterator",
    "es.string.iterator",
];

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/build.rs#L464>.
const PROMISE_DEPENDENCIES: &[&str] = &["es.promise", "es.object.to-string"];

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L21>.
pub(super) fn entries_get(name: &str) -> Option<impl ExactSizeIterator<Item = &'static str>> {
    let idx = ENTRIES
        .binary_search_by_key(&name, |(k, _, _)| k.as_str())
        .ok()?;
    let &(_, start, len) = &ENTRIES[idx];
    let slice = &ENTRY_MODULES[start as usize..start as usize + len as usize];
    Some(slice.iter().map(|id| id.as_str()))
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L9>.
pub(super) fn modules_by_version(query: &str) -> Option<Version> {
    let idx = MODULES_BY_VERSION
        .binary_search_by_key(&query, |(k, _)| k.as_str())
        .ok()?;
    Some(MODULES_BY_VERSION[idx].1)
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L14>.
pub(super) fn esnext_fallback(module: &str) -> Option<&'static str> {
    let base_name = module.strip_prefix("es.")?;
    let esnext_name = format!("esnext.{base_name}");
    let idx = ESNEXT_MODULES
        .binary_search_by_key(&esnext_name.as_str(), |id| id.as_str())
        .ok()?;
    Some(ESNEXT_MODULES[idx].as_str())
}

pub(super) fn compat_get(module: &str) -> Option<&'static [(Engine, Version)]> {
    let idx = COMPAT_MODULES
        .binary_search_by_key(&module, |(k, _, _)| k.as_str())
        .ok()?;
    let &(_, start, len) = &COMPAT_MODULES[idx];
    Some(&COMPAT_ENTRIES[start as usize..start as usize + len as usize])
}

pub(crate) fn is_known_module(module: &str) -> bool {
    compat_get(module).is_some() || modules_by_version(module).is_some()
}

/// Filter a candidate `core-js@3` module against target engines, `core-js` version,
/// and proposal settings, returning the module name to inject (or `esnext.*` fallback).
///
/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L62>.
pub(super) fn resolve_module(
    module: &'static str,
    targets: &PolyfillTargets,
    corejs_version: Version,
    proposals: bool,
) -> Option<&'static str> {
    if !proposals && module.starts_with("esnext.") {
        return None;
    }

    match targets {
        PolyfillTargets::EsNext | PolyfillTargets::EmptyQuery => return None,
        PolyfillTargets::Engines(engines) if !engines.is_empty() => {
            if let Some(feature) = compat_get(module)
                && !should_enable(engines, feature, true)
            {
                return None;
            }
        }
        PolyfillTargets::Any | PolyfillTargets::Engines(_) => {}
    }

    if let Some(version) = modules_by_version(module)
        && version > corejs_version
    {
        if proposals
            && let Some(esnext_module) = esnext_fallback(module)
            && let Some(esnext_version) = modules_by_version(esnext_module)
            && esnext_version <= corejs_version
        {
            return Some(esnext_module);
        }
        return None;
    }

    Some(module)
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/preset_env_base/src/version.rs#L168>.
pub(super) fn should_enable(
    target: &BTreeMap<Engine, Version>,
    feature: &[(Engine, Version)],
    default: bool,
) -> bool {
    if target.is_empty() && feature.is_empty() {
        return default;
    }

    target.iter().any(|(&engine, &target_version)| {
        let feature_version = feature
            .iter()
            .find(|(e, _)| *e == engine)
            .map(|(_, v)| *v)
            .or_else(|| {
                // Fall back to Chrome versions when Android data is missing,
                // matching SWC's `preset_env_base::version::should_enable`.
                if engine == Engine::Android {
                    feature
                        .iter()
                        .find(|(e, _)| *e == Engine::Chrome)
                        .map(|(_, v)| *v)
                } else {
                    None
                }
            });

        feature_version.is_none_or(|v| v > target_version)
    })
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L16>.
pub(super) fn builtin_types_get(
    query: &str,
) -> Option<impl ExactSizeIterator<Item = &'static str>> {
    let idx = BUILTIN_TYPES
        .binary_search_by_key(&query, |(k, _, _)| k.as_str())
        .ok()?;
    let &(_, start, len) = &BUILTIN_TYPES[idx];
    let slice = &BUILTIN_GLOBALS[start as usize..start as usize + len as usize];
    Some(slice.iter().map(|id| id.as_str()))
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L27>.
pub(super) fn instance_properties_get(
    query: &str,
) -> Option<impl ExactSizeIterator<Item = &'static str>> {
    let idx = INSTANCE_PROPS
        .binary_search_by_key(&query, |(k, _, _)| k.as_str())
        .ok()?;
    let &(_, start, len) = &INSTANCE_PROPS[idx];
    let slice = &BUILTIN_GLOBALS[start as usize..start as usize + len as usize];
    Some(slice.iter().map(|id| id.as_str()))
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L38>.
pub(super) fn static_property_get(
    obj: &str,
    prop: &str,
) -> Option<impl ExactSizeIterator<Item = &'static str>> {
    let outer_idx = STATIC_PROPS_OUTER
        .binary_search_by_key(&obj, |(k, _, _)| k.as_str())
        .ok()?;
    let &(_, outer_start, outer_len) = &STATIC_PROPS_OUTER[outer_idx];
    let inner =
        &STATIC_PROPS_INNER[outer_start as usize..outer_start as usize + outer_len as usize];
    let inner_idx = inner
        .binary_search_by_key(&prop, |(k, _, _)| k.as_str())
        .ok()?;
    let &(_, start, len) = &inner[inner_idx];
    let slice = &BUILTIN_GLOBALS[start as usize..start as usize + len as usize];
    Some(slice.iter().map(|id| id.as_str()))
}

pub(super) fn common_iterators() -> impl ExactSizeIterator<Item = &'static str> {
    COMMON_ITERATORS.iter().copied()
}

pub(super) fn promise_dependencies() -> impl ExactSizeIterator<Item = &'static str> {
    PROMISE_DEPENDENCIES.iter().copied()
}
