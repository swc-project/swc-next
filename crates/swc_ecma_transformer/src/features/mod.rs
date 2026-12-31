//! Syntax capabilities and explicit lowering overrides.
//!
//! Resolve a target once, then pass the same positive set to each transform.
//! An ES edition is just one way of constructing a set.
mod compat;
mod target;

pub(crate) use compat::Version;
pub use target::{ResolvedTarget, TargetError};

macro_rules! features {
    ($($name:ident => $edition:literal),+ $(,)?) => {
        /// An independently supported piece of JavaScript syntax.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Feature { $($name),+ }

        impl Feature {
            pub const ALL: &[Self] = &[$(Self::$name),+];

            /// First ECMAScript edition containing this feature.
            pub const fn edition(self) -> u16 {
                match self { $(Self::$name => $edition),+ }
            }
        }
    };
}

features! {
    Exponentiation => 2016,
    AsyncFunctions => 2017,
    AsyncGenerators => 2018,
    ObjectRestSpread => 2018,
    OptionalCatchBinding => 2019,
    ExportNamespaceFrom => 2020,
    NullishCoalescing => 2020,
    OptionalChaining => 2020,
    LogicalAssignment => 2021,
    ClassFields => 2022,
    PrivateMethods => 2022,
    StaticBlocks => 2022,
    PrivateInObject => 2022,
    NumericSeparator => 2021,
    BigInt => 2020,
    NestedRestBinding => 2016,
    TemplateLiteralRevision => 2018,
    ExplicitResourceManagement => 2027,
    DotAllRegex => 2018,
    HasIndicesRegex => 2022,
    LookbehindAssertion => 2018,
    NamedCapturingGroupsRegex => 2018,
    UnicodeGroupNamesRegex => 2020,
    DuplicateNamedCapturingGroupsRegex => 2025,
    UnicodePropertyRegex => 2018,
    RegexpModifiers => 2025,
    StickyRegex => 2015,
    UnicodeRegex => 2015,
    UnicodeSetsRegex => 2024,
}

/// A set of syntax features. The default set is empty.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FeatureSet(u32);

impl std::fmt::Debug for FeatureSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set()
            .entries(
                Feature::ALL
                    .iter()
                    .filter(|&&feature| self.contains(feature)),
            )
            .finish()
    }
}

impl FeatureSet {
    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn all() -> Self {
        Self((1 << Feature::ALL.len()) - 1)
    }

    pub const fn contains(self, feature: Feature) -> bool {
        self.0 & (1 << feature as u8) != 0
    }

    pub fn insert(&mut self, feature: Feature) {
        self.0 |= 1 << feature as u8;
    }

    pub fn remove(&mut self, feature: Feature) {
        self.0 &= !(1 << feature as u8);
    }

    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    fn matching(predicate: impl Fn(Feature) -> bool) -> Self {
        let mut set = Self::empty();
        for &feature in Feature::ALL {
            if predicate(feature) {
                set.insert(feature);
            }
        }
        set
    }
}

/// Per-feature decisions that take precedence over native support.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeatureOverrides {
    enabled: FeatureSet,
    disabled: FeatureSet,
}

impl FeatureOverrides {
    /// Force (`true`) or suppress (`false`) a compatibility rewrite.
    pub fn set(&mut self, feature: Feature, lower: bool) {
        if lower {
            self.enabled.insert(feature);
            self.disabled.remove(feature);
        } else {
            self.disabled.insert(feature);
            self.enabled.remove(feature);
        }
    }

    #[inline]
    pub(crate) fn needs_any(self, supported: FeatureSet, present: FeatureSet) -> bool {
        present.0 & (self.enabled.0 | (!supported.0 & !self.disabled.0)) != 0
    }

    #[inline]
    pub fn should_lower(self, supported: FeatureSet, feature: Feature) -> bool {
        self.needs_any(supported, FeatureSet(1 << feature as u8))
    }
}
