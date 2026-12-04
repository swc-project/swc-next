//! Generated `core-js@3` compatibility, entry, version, and builtin lookup tables.
//!
//! Data is extracted from `core-js-compat` and `swc_ecma_preset_env` at commit
//! `3ad7952d41f6ee568ce1e7084a44e2b6aafa3752` (MIT-licensed `core-js` data).
//!
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L1>.
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L1>.
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/compat.rs#L1>.

use std::{cmp::Ordering, collections::BTreeMap};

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

#[inline]
fn binary_search_str(offs: &[u16], lens: &[u8], query: &str) -> Option<usize> {
    let mut lo = 0;
    let mut hi = offs.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        match pool_str(offs[mid], lens[mid]).cmp(query) {
            Ordering::Less => lo = mid + 1,
            Ordering::Greater => hi = mid,
            Ordering::Equal => return Some(mid),
        }
    }
    None
}

#[inline]
pub(crate) fn module_name(id: u16) -> &'static str {
    let idx = id as usize;
    pool_str(MODULE_NAME_OFFS[idx], MODULE_NAME_LENS[idx])
}

#[inline]
pub(crate) fn module_id_by_name(name: &str) -> Option<u16> {
    binary_search_str(MODULE_NAME_OFFS, MODULE_NAME_LENS, name).map(|idx| idx as u16)
}

#[inline]
pub(crate) fn is_known_module(module: &str) -> bool {
    module_id_by_name(module).is_some()
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/entry.rs#L21>.
pub(super) fn entries_get(name: &str) -> Option<&'static [u16]> {
    let mut ns = 0usize;
    let mut suffix = name;
    for (idx, &prefix) in ENTRY_PREFIXES.iter().enumerate().skip(1) {
        if let Some(rest) = name.strip_prefix(prefix) {
            ns = idx;
            suffix = rest;
            break;
        }
    }
    let start = ENTRY_NS_OFFSETS[ns] as usize;
    let end = ENTRY_NS_OFFSETS[ns + 1] as usize;
    let rel = binary_search_str(
        &ENTRY_SUFFIX_OFFS[start..end],
        &ENTRY_SUFFIX_LENS[start..end],
        suffix,
    )?;
    let list_id = ENTRY_LIST_IDS[start + rel] as usize;
    let m_start = ENTRY_LIST_OFFSETS[list_id] as usize;
    let m_end = ENTRY_LIST_OFFSETS[list_id + 1] as usize;
    Some(&ENTRY_MODULES[m_start..m_end])
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L9>.
#[inline]
pub(super) fn module_version(id: u16) -> Option<Version> {
    let (minor, patch) = MODULE_VERSIONS[id as usize];
    if minor == u8::MAX && patch == u8::MAX {
        None
    } else {
        Some(Version(3, u32::from(minor), u32::from(patch)))
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/data.rs#L14>.
pub(super) fn esnext_fallback(id: u16) -> Option<u16> {
    let base_name = module_name(id).strip_prefix("es.")?;
    let esnext_name = format!("esnext.{base_name}");
    module_id_by_name(&esnext_name)
}

#[inline]
pub(super) fn compat_entries(id: u16) -> &'static [(Engine, u8)] {
    let idx = id as usize;
    let start = COMPAT_OFFSETS[idx] as usize;
    let end = COMPAT_OFFSETS[idx + 1] as usize;
    &COMPAT_ENTRIES[start..end]
}

#[inline]
fn decode_compat_version(ver_idx: u8) -> Version {
    let [maj, min, pat] = COMPAT_VERSIONS[ver_idx as usize];
    Version(u32::from(maj), u32::from(min), u32::from(pat))
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/preset_env_base/src/version.rs#L168>.
pub(super) fn should_enable(
    target: &BTreeMap<Engine, Version>,
    feature: &[(Engine, u8)],
    default: bool,
) -> bool {
    if target.is_empty() && feature.is_empty() {
        return default;
    }

    target.iter().any(|(&engine, &target_version)| {
        let feature_version = feature
            .iter()
            .find(|(e, _)| *e == engine)
            .map(|&(_, idx)| decode_compat_version(idx))
            .or_else(|| {
                // Fall back to Chrome versions when Android data is missing,
                // matching SWC's `preset_env_base::version::should_enable`.
                if engine == Engine::Android {
                    feature
                        .iter()
                        .find(|(e, _)| *e == Engine::Chrome)
                        .map(|&(_, idx)| decode_compat_version(idx))
                } else {
                    None
                }
            });

        feature_version.is_none_or(|v| v > target_version)
    })
}

/// Filter a candidate `core-js@3` module against target engines, `core-js` version,
/// and proposal settings, returning the module ID to inject (or `esnext.*` fallback).
///
/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L62>.
pub(super) fn resolve_module(
    id: u16,
    targets: &PolyfillTargets,
    corejs_version: Version,
    proposals: bool,
) -> Option<u16> {
    if !proposals && module_name(id).starts_with("esnext.") {
        return None;
    }

    match targets {
        PolyfillTargets::EsNext | PolyfillTargets::EmptyQuery => return None,
        PolyfillTargets::Engines(engines) if !engines.is_empty() => {
            let feature = compat_entries(id);
            if !feature.is_empty() && !should_enable(engines, feature, true) {
                return None;
            }
        }
        PolyfillTargets::Any | PolyfillTargets::Engines(_) => {}
    }

    if let Some(version) = module_version(id)
        && version > corejs_version
    {
        if proposals
            && let Some(esnext_id) = esnext_fallback(id)
            && let Some(esnext_version) = module_version(esnext_id)
            && esnext_version <= corejs_version
        {
            return Some(esnext_id);
        }
        return None;
    }

    Some(id)
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L16>.
pub(super) fn builtin_types_get(query: &str) -> Option<&'static [u16]> {
    let idx = binary_search_str(BUILTIN_TYPE_OFFS, BUILTIN_TYPE_LENS, query)?;
    let start = BUILTIN_TYPE_GSTARTS[idx] as usize;
    let len = BUILTIN_TYPE_GLENS[idx] as usize;
    Some(&BUILTIN_GLOBALS[start..start + len])
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L27>.
pub(super) fn instance_properties_get(query: &str) -> Option<&'static [u16]> {
    let idx = binary_search_str(INSTANCE_PROP_OFFS, INSTANCE_PROP_LENS, query)?;
    let start = INSTANCE_PROP_GSTARTS[idx] as usize;
    let len = INSTANCE_PROP_GLENS[idx] as usize;
    Some(&BUILTIN_GLOBALS[start..start + len])
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/builtin.rs#L38>.
pub(super) fn static_property_get(obj: &str, prop: &str) -> Option<&'static [u16]> {
    let outer_idx = binary_search_str(STATIC_OUTER_OFFS, STATIC_OUTER_LENS, obj)?;
    let o_start = STATIC_OUTER_STARTS[outer_idx] as usize;
    let o_end = o_start + STATIC_OUTER_COUNTS[outer_idx] as usize;
    let rel = binary_search_str(
        &STATIC_PROP_OFFS[o_start..o_end],
        &STATIC_PROP_LENS[o_start..o_end],
        prop,
    )?;
    let idx = o_start + rel;
    let g_start = STATIC_PROP_GSTARTS[idx] as usize;
    let g_len = STATIC_PROP_GLENS[idx] as usize;
    Some(&BUILTIN_GLOBALS[g_start..g_start + g_len])
}

pub(super) fn common_iterators() -> impl Iterator<Item = u16> {
    COMMON_ITERATORS
        .iter()
        .filter_map(|name| module_id_by_name(name))
}

pub(super) fn promise_dependencies() -> impl Iterator<Item = u16> {
    PROMISE_DEPENDENCIES
        .iter()
        .filter_map(|name| module_id_by_name(name))
}
