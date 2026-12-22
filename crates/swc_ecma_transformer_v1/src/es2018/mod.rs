//! ES2018 transform options. RegExp features are configured separately.

pub use self::object_rest_spread::Config as ObjectRestSpreadOptions;
pub(crate) use self::object_rest_spread::ObjectRestSpreadPass;

mod object_rest_spread;

/// Selects ES2018 transforms. All transforms are disabled by default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ES2018Options {
    /// Lower object rest/spread. `None` disables the pass.
    pub object_rest_spread: Option<ObjectRestSpreadOptions>,
}
