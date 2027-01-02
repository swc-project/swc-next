//! Each feature owns its rewrite and, where possible, a check for residual
//! syntax. The driver fixes the order in which rewrites see each node.

pub(crate) mod async_functions;
pub(crate) mod bigint;
pub(crate) mod class;
pub(crate) mod define;
pub(crate) mod explicit_resource_management;
pub(crate) mod exponentiation;
pub(crate) mod export_namespace_from;
pub(crate) mod json_strings;
pub(crate) mod logical_assignment;
pub(crate) mod loop_head;
pub(crate) mod nested_rest_binding;
pub(crate) mod nullish_coalescing;
pub(crate) mod numeric_separator;
pub(crate) mod object_rest_spread;
pub(crate) mod optional_catch_binding;
pub(crate) mod optional_chaining;
pub(crate) mod polyfill;
pub(crate) mod react;
pub(crate) mod regexp;
pub(crate) mod template_literal_revision;
pub(crate) mod typescript;
