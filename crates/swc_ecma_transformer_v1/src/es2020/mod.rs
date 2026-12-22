//! ES2020 transform options.

pub use self::nullish_coalescing::Config as NullishCoalescingOptions;
pub(crate) use self::{
    export_namespace_from::pass as export_namespace_from, nullish_coalescing::NullishCoalescingPass,
};
pub use crate::es2022::optional_chaining_impl::Config as OptionalChainingOptions;
pub(crate) use crate::es2022::optional_chaining_impl::optional_chaining_impl;

mod export_namespace_from;
mod nullish_coalescing;

/// Selects ES2020 transforms. All transforms are disabled by default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ES2020Options {
    /// Lower `export * as namespace from "module"`.
    pub export_namespace_from: bool,
    /// Lower `??`. `None` disables the pass.
    pub nullish_coalescing: Option<NullishCoalescingOptions>,
    /// Lower optional chaining. `None` disables the pass.
    pub optional_chaining: Option<OptionalChainingOptions>,
}
