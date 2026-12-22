//! ES2019 transform options.

pub(crate) use self::optional_catch_binding::enter_catch_clause as optional_catch_binding;

mod optional_catch_binding;

/// Selects ES2019 transforms. All transforms are disabled by default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ES2019Options {
    /// Add a binding to catch clauses that omit one.
    pub optional_catch_binding: bool,
}
