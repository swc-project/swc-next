//! ES2016 transform options.

pub(crate) use self::exponentiation_operator::ExponentiationOperatorPass;

mod exponentiation_operator;

/// Selects ES2016 transforms. All transforms are disabled by default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ES2016Options {
    /// Lower `**` and `**=` using SWC's `exponentiation` pass.
    pub exponentiation: bool,
}
