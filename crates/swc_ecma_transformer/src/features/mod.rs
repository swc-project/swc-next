//! Resolve native syntax support once and reuse it across files.
//! Keep the [`ResolvedTarget`] when polyfills also need the engine versions.

mod compat;
mod target;

use bitflags::bitflags;

pub(crate) use compat::Version;
pub use target::{ResolvedTarget, TargetError};

macro_rules! features {
    ($(
        $(#[doc = $description:literal])*
        $name:ident => $edition:literal
    ),+ $(,)?) => {
        /// An independently supported piece of JavaScript syntax.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Feature {
            $(
                $(#[doc = $description])*
                $name,
            )+
        }

        impl Feature {
            /// All capabilities, including those without a dedicated configuration key.
            pub const ALL: &[Self] = &[$(Self::$name),+];

            /// Cutoff used by [`FeatureSet::from_edition`]. A cutoff beyond the
            /// supported range requests lowering for every numbered preset.
            pub const fn edition(self) -> u16 {
                match self { $(Self::$name => $edition),+ }
            }

            const fn flag(self) -> FeatureFlags {
                FeatureFlags::from_bits_retain(1 << self as u8)
            }
        }

        bitflags! {
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
            struct FeatureFlags: u32 {
                $(const $name = Feature::$name.flag().bits();)+
            }
        }
    };
}

features! {
    /// `base ** exponent` and `base **= exponent`.
    Exponentiation => 2016,
    /// Async functions, methods and arrows, excluding async generators.
    AsyncFunctions => 2017,
    /// Async generators and `for await…of` loops.
    AsyncGenerators => 2018,
    /// Spread in object literals and rest properties in binding or assignment patterns.
    ObjectRestSpread => 2018,
    /// A `catch` clause without a parameter.
    OptionalCatchBinding => 2019,
    /// Unescaped line and paragraph separators in string literals.
    JsonStrings => 2019,
    /// Namespace re-exports such as `export * as ns from "pkg"`.
    ExportNamespaceFrom => 2020,
    /// The `??` operator, including occurrences introduced by lowering `??=`.
    NullishCoalescing => 2020,
    /// Optional property access, element access and calls.
    OptionalChaining => 2020,
    /// Short-circuiting assignments with `&&=`, `||=` or `??=`.
    LogicalAssignment => 2021,
    /// Public and private field declarations, including static fields.
    ClassFields => 2022,
    /// Private methods, getters and setters.
    PrivateMethods => 2022,
    /// Class initialization blocks written as `static { … }`.
    StaticBlocks => 2022,
    /// Private brand checks such as `#field in obj`.
    PrivateInObject => 2022,
    /// Separators in number and BigInt literals.
    NumericSeparator => 2021,
    /// BigInt literals such as `42n`. Arithmetic still needs runtime support.
    BigInt => 2020,
    /// Patterns in rest bindings such as `const [...[first]] = items`.
    NestedRestBinding => 2016,
    /// Invalid escapes in tagged templates, where the cooked value is `undefined`.
    TemplateLiteralRevision => 2018,
    /// Resource declarations with `using` or `await using`.
    ExplicitResourceManagement => 2027,
    /// The `s` flag, which allows a dot to match line terminators.
    DotAllRegex => 2018,
    /// The `d` flag for match indices.
    HasIndicesRegex => 2022,
    /// Positive and negative lookbehind assertions.
    LookbehindAssertion => 2018,
    /// Named captures and their backreferences.
    NamedCapturingGroupsRegex => 2018,
    /// Braced Unicode escapes and astral characters in group names without `u`.
    UnicodeGroupNamesRegex => 2020,
    /// A group name repeated in separate alternatives.
    DuplicateNamedCapturingGroupsRegex => 2025,
    /// Unicode property escapes such as `\p{Letter}`.
    UnicodePropertyRegex => 2018,
    /// Flags scoped to a group, as in `(?i:word)`.
    RegexpModifiers => 2025,
    /// The `y` flag for matching at the current index.
    StickyRegex => 2015,
    /// The `u` flag for Unicode mode.
    UnicodeRegex => 2015,
    /// The `v` flag for Unicode sets and string properties.
    UnicodeSetsRegex => 2024,
}

/// Syntax a target can keep. This set defaults to empty, while
/// [`TransformerOptions::supported`](crate::TransformerOptions::supported) defaults to all.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FeatureSet(FeatureFlags);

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
    /// A target with no known support for the catalogued features.
    pub const fn empty() -> Self {
        Self(FeatureFlags::empty())
    }

    /// Native support for every feature, equivalent to `esnext`.
    pub const fn all() -> Self {
        Self(FeatureFlags::all())
    }

    /// Whether the target can keep this syntax before applying overrides.
    pub const fn contains(self, feature: Feature) -> bool {
        self.0.contains(feature.flag())
    }

    pub(crate) const fn of(features: &[Feature]) -> Self {
        let mut flags = FeatureFlags::empty();
        let mut index = 0;
        while index < features.len() {
            flags = flags.union(features[index].flag());
            index += 1;
        }
        Self(flags)
    }

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0.union(other.0))
    }

    /// Mark the feature as natively supported.
    pub fn insert(&mut self, feature: Feature) {
        self.0.insert(feature.flag());
    }

    /// Withdraw native support for this feature.
    pub fn remove(&mut self, feature: Feature) {
        self.0.remove(feature.flag());
    }

    /// Syntax that both targets can keep.
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0.intersection(other.0))
    }

    /// Whether the sets have any features in common.
    pub const fn intersects(self, other: Self) -> bool {
        self.0.intersects(other.0)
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

/// Per-file switches. Generating syntax can activate a later hook, but it
/// cannot change what the target and explicit overrides allow us to lower.
#[derive(Clone, Copy)]
pub(crate) struct ActiveFeatures {
    lowering: FeatureSet,
    active: FeatureSet,
}

impl ActiveFeatures {
    pub(crate) fn new(lowering: FeatureSet, present: FeatureSet) -> Self {
        Self {
            lowering,
            active: lowering.intersection(present),
        }
    }

    #[inline]
    pub(crate) fn contains(self, feature: Feature) -> bool {
        self.active.contains(feature)
    }

    #[inline]
    pub(crate) fn intersects(self, features: FeatureSet) -> bool {
        self.active.intersects(features)
    }

    #[inline]
    pub(crate) fn activate(&mut self, feature: Feature) {
        if self.lowering.contains(feature) {
            self.active.insert(feature);
        }
    }
}

/// Explicit lowering decisions. Unset features follow the target.
///
/// ```
/// use swc_next_ecma_transformer::{Feature, TransformerOptions};
///
/// let mut options = TransformerOptions::default();
/// let feature = Feature::OptionalChaining;
/// options.features.set(feature, true);
/// assert!(options.supported.contains(feature));
/// assert!(options.should_lower(feature));
/// options.features.set(feature, false);
/// assert!(!options.should_lower(feature));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeatureOverrides {
    enabled: FeatureFlags,
    disabled: FeatureFlags,
}

impl FeatureOverrides {
    /// Force (`true`) or suppress (`false`) this rewrite. The last call wins.
    pub fn set(&mut self, feature: Feature, lower: bool) {
        self.enabled.set(feature.flag(), lower);
        self.disabled.set(feature.flag(), !lower);
    }

    #[inline]
    pub(crate) fn lowering(self, supported: FeatureSet) -> FeatureSet {
        FeatureSet(self.enabled | !(supported.0 | self.disabled))
    }

    /// Apply the explicit decision, falling back to missing native support.
    #[inline]
    pub fn should_lower(self, supported: FeatureSet, feature: Feature) -> bool {
        self.lowering(supported).contains(feature)
    }
}
