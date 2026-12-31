//! Runtime helper names exported by the `@swc-next/helpers` npm package.

/// Package entry point exposing helpers by their function names.
pub const MODULE: &str = "@swc-next/helpers";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    IterableWithGaps,
    ObjectSpread,
    ObjectSpreadProps,
    ObjectWithoutProperties,
    ToPropertyKey,
    SetFunctionName,
}

impl Helper {
    pub const fn name(self) -> &'static str {
        match self {
            Self::IterableWithGaps => "_iterable_with_gaps",
            Self::ObjectSpread => "_object_spread",
            Self::ObjectSpreadProps => "_object_spread_props",
            Self::ObjectWithoutProperties => "_object_without_properties",
            Self::ToPropertyKey => "_to_property_key",
            Self::SetFunctionName => "_set_function_name",
        }
    }
}
