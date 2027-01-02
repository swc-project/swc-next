// Minimum versions use the Babel compat-data plugins table (MIT) bundled
// with swc_ecma_preset_env 68.0.1, supplemented by individual syntax
// support data. Missing data gives no native support.
use super::Feature;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct Version(pub u32, pub u32, pub u32);

impl Feature {
    pub(super) fn minimum(self, engine: &str) -> Option<Version> {
        match engine {
            "chrome" | "android" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(98, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(62, 0, 0)),
                Self::NestedRestBinding => Some(Version(49, 0, 0)),
                Self::BigInt => Some(Version(67, 0, 0)),
                Self::NumericSeparator => Some(Version(75, 0, 0)),
                Self::ExplicitResourceManagement => Some(Version(141, 0, 0)),
                Self::Exponentiation => Some(Version(52, 0, 0)),
                Self::AsyncFunctions => Some(Version(55, 0, 0)),
                Self::AsyncGenerators => Some(Version(63, 0, 0)),
                Self::ObjectRestSpread => Some(Version(60, 0, 0)),
                Self::OptionalCatchBinding | Self::JsonStrings => Some(Version(66, 0, 0)),
                Self::ExportNamespaceFrom => Some(Version(72, 0, 0)),
                Self::NullishCoalescing => Some(Version(80, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(91, 0, 0)),
                Self::LogicalAssignment => Some(Version(85, 0, 0)),
                Self::ClassFields => Some(Version(74, 0, 0)),
                Self::PrivateMethods => Some(Version(84, 0, 0)),
                Self::StaticBlocks => Some(Version(94, 0, 0)),
                Self::DotAllRegex => Some(Version(62, 0, 0)),
                Self::StickyRegex => Some(Version(49, 0, 0)),
                Self::UnicodeRegex => Some(Version(50, 0, 0)),
                Self::HasIndicesRegex => Some(Version(90, 0, 0)),
                Self::LookbehindAssertion => Some(Version(62, 0, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(64, 0, 0))
                }
                Self::DuplicateNamedCapturingGroupsRegex => Some(Version(126, 0, 0)),
                Self::RegexpModifiers => Some(Version(125, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(112, 0, 0)),
            },
            "edge" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(98, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(79, 0, 0)),
                Self::NestedRestBinding => Some(Version(14, 0, 0)),
                Self::BigInt => Some(Version(79, 0, 0)),
                Self::NumericSeparator => Some(Version(79, 0, 0)),
                Self::ExplicitResourceManagement => Some(Version(141, 0, 0)),
                Self::Exponentiation => Some(Version(14, 0, 0)),
                Self::AsyncFunctions => Some(Version(15, 0, 0)),
                Self::AsyncGenerators
                | Self::ObjectRestSpread
                | Self::OptionalCatchBinding
                | Self::JsonStrings
                | Self::ExportNamespaceFrom
                | Self::ClassFields
                | Self::DotAllRegex => Some(Version(79, 0, 0)),
                Self::NullishCoalescing => Some(Version(80, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(91, 0, 0)),
                Self::LogicalAssignment => Some(Version(85, 0, 0)),
                Self::PrivateMethods => Some(Version(84, 0, 0)),
                Self::StaticBlocks => Some(Version(94, 0, 0)),
                Self::StickyRegex | Self::UnicodeRegex => Some(Version(13, 0, 0)),
                Self::HasIndicesRegex => Some(Version(90, 0, 0)),
                Self::LookbehindAssertion
                | Self::NamedCapturingGroupsRegex
                | Self::UnicodePropertyRegex => Some(Version(79, 0, 0)),
                Self::DuplicateNamedCapturingGroupsRegex => Some(Version(126, 0, 0)),
                Self::RegexpModifiers => Some(Version(125, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(112, 0, 0)),
            },
            "firefox" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(105, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(53, 0, 0)),
                Self::NestedRestBinding => Some(Version(47, 0, 0)),
                Self::BigInt => Some(Version(68, 0, 0)),
                Self::NumericSeparator => Some(Version(70, 0, 0)),
                Self::ExplicitResourceManagement => Some(Version(141, 0, 0)),
                Self::Exponentiation | Self::AsyncFunctions => Some(Version(52, 0, 0)),
                Self::AsyncGenerators => Some(Version(57, 0, 0)),
                Self::ObjectRestSpread => Some(Version(55, 0, 0)),
                Self::OptionalCatchBinding => Some(Version(58, 0, 0)),
                Self::JsonStrings => Some(Version(62, 0, 0)),
                Self::ExportNamespaceFrom => Some(Version(80, 0, 0)),
                Self::NullishCoalescing => Some(Version(72, 0, 0)),
                Self::OptionalChaining => Some(Version(74, 0, 0)),
                Self::LogicalAssignment => Some(Version(79, 0, 0)),
                Self::ClassFields | Self::PrivateMethods | Self::PrivateInObject => {
                    Some(Version(90, 0, 0))
                }
                Self::StaticBlocks => Some(Version(93, 0, 0)),
                Self::DotAllRegex => Some(Version(78, 0, 0)),
                Self::StickyRegex => Some(Version(3, 0, 0)),
                Self::UnicodeRegex => Some(Version(46, 0, 0)),
                Self::HasIndicesRegex => Some(Version(88, 0, 0)),
                Self::LookbehindAssertion
                | Self::NamedCapturingGroupsRegex
                | Self::UnicodePropertyRegex => Some(Version(78, 0, 0)),
                Self::DuplicateNamedCapturingGroupsRegex => Some(Version(129, 0, 0)),
                Self::RegexpModifiers => Some(Version(132, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(116, 0, 0)),
            },
            "safari" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(14, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(11, 0, 0)),
                Self::NestedRestBinding => Some(Version(10, 1, 0)),
                Self::BigInt => Some(Version(14, 0, 0)),
                Self::NumericSeparator => Some(Version(13, 0, 0)),
                Self::ExplicitResourceManagement => None,
                Self::Exponentiation => Some(Version(10, 1, 0)),
                Self::AsyncFunctions => Some(Version(11, 0, 0)),
                Self::AsyncGenerators | Self::UnicodeRegex | Self::JsonStrings => {
                    Some(Version(12, 0, 0))
                }
                Self::ObjectRestSpread | Self::OptionalCatchBinding | Self::DotAllRegex => {
                    Some(Version(11, 1, 0))
                }
                Self::ExportNamespaceFrom | Self::ClassFields => Some(Version(14, 1, 0)),
                Self::NullishCoalescing | Self::OptionalChaining => Some(Version(13, 1, 0)),
                Self::LogicalAssignment => Some(Version(14, 0, 0)),
                Self::PrivateMethods | Self::PrivateInObject => Some(Version(15, 0, 0)),
                Self::StaticBlocks => Some(Version(16, 4, 0)),
                Self::StickyRegex => Some(Version(10, 0, 0)),
                Self::HasIndicesRegex => Some(Version(15, 0, 0)),
                Self::LookbehindAssertion => Some(Version(16, 4, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(11, 1, 0))
                }
                Self::DuplicateNamedCapturingGroupsRegex => Some(Version(17, 4, 0)),
                Self::RegexpModifiers => Some(Version(26, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(17, 0, 0)),
            },
            "ios" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(14, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(11, 0, 0)),
                Self::NestedRestBinding => Some(Version(10, 3, 0)),
                Self::BigInt => Some(Version(14, 0, 0)),
                Self::NumericSeparator => Some(Version(13, 0, 0)),
                Self::ExplicitResourceManagement => None,
                Self::Exponentiation => Some(Version(10, 3, 0)),
                Self::AsyncFunctions => Some(Version(11, 0, 0)),
                Self::AsyncGenerators | Self::UnicodeRegex | Self::JsonStrings => {
                    Some(Version(12, 0, 0))
                }
                Self::ObjectRestSpread | Self::OptionalCatchBinding | Self::DotAllRegex => {
                    Some(Version(11, 3, 0))
                }
                Self::ExportNamespaceFrom | Self::ClassFields => Some(Version(14, 5, 0)),
                Self::NullishCoalescing | Self::OptionalChaining => Some(Version(13, 4, 0)),
                Self::LogicalAssignment => Some(Version(14, 0, 0)),
                Self::PrivateMethods | Self::PrivateInObject => Some(Version(15, 0, 0)),
                Self::StaticBlocks => Some(Version(16, 4, 0)),
                Self::StickyRegex => Some(Version(10, 0, 0)),
                Self::HasIndicesRegex => Some(Version(15, 0, 0)),
                Self::LookbehindAssertion => Some(Version(16, 4, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(11, 3, 0))
                }
                Self::DuplicateNamedCapturingGroupsRegex => Some(Version(17, 4, 0)),
                Self::RegexpModifiers => Some(Version(26, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(17, 0, 0)),
            },
            "opera" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(84, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(49, 0, 0)),
                Self::NestedRestBinding => Some(Version(36, 0, 0)),
                Self::BigInt => Some(Version(54, 0, 0)),
                Self::NumericSeparator => Some(Version(62, 0, 0)),
                Self::ExplicitResourceManagement => None,
                Self::Exponentiation => Some(Version(39, 0, 0)),
                Self::AsyncFunctions => Some(Version(42, 0, 0)),
                Self::AsyncGenerators => Some(Version(50, 0, 0)),
                Self::ObjectRestSpread => Some(Version(47, 0, 0)),
                Self::OptionalCatchBinding | Self::JsonStrings => Some(Version(53, 0, 0)),
                Self::ExportNamespaceFrom => Some(Version(60, 0, 0)),
                Self::NullishCoalescing => Some(Version(67, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(77, 0, 0)),
                Self::LogicalAssignment => Some(Version(71, 0, 0)),
                Self::ClassFields => Some(Version(62, 0, 0)),
                Self::PrivateMethods => Some(Version(70, 0, 0)),
                Self::StaticBlocks => Some(Version(80, 0, 0)),
                Self::DotAllRegex => Some(Version(49, 0, 0)),
                Self::StickyRegex => Some(Version(36, 0, 0)),
                Self::UnicodeRegex => Some(Version(37, 0, 0)),
                Self::HasIndicesRegex => Some(Version(76, 0, 0)),
                Self::LookbehindAssertion => Some(Version(49, 0, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(51, 0, 0))
                }
                Self::DuplicateNamedCapturingGroupsRegex => Some(Version(112, 0, 0)),
                Self::RegexpModifiers => Some(Version(111, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(98, 0, 0)),
            },
            "samsung" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(18, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(8, 2, 0)),
                Self::NestedRestBinding => None,
                Self::BigInt => Some(Version(9, 0, 0)),
                Self::NumericSeparator => Some(Version(11, 0, 0)),
                Self::ExplicitResourceManagement => None,
                Self::Exponentiation | Self::AsyncFunctions => Some(Version(6, 0, 0)),
                Self::AsyncGenerators | Self::ObjectRestSpread | Self::DotAllRegex => {
                    Some(Version(8, 0, 0))
                }
                Self::OptionalCatchBinding | Self::JsonStrings => Some(Version(9, 0, 0)),
                Self::ExportNamespaceFrom | Self::ClassFields => Some(Version(11, 0, 0)),
                Self::NullishCoalescing => Some(Version(13, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(16, 0, 0)),
                Self::LogicalAssignment | Self::PrivateMethods => Some(Version(14, 0, 0)),
                Self::StaticBlocks => Some(Version(17, 0, 0)),
                Self::StickyRegex | Self::UnicodeRegex => Some(Version(5, 0, 0)),
                Self::HasIndicesRegex | Self::DuplicateNamedCapturingGroupsRegex => None,
                Self::LookbehindAssertion => Some(Version(8, 0, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(9, 0, 0))
                }
                Self::RegexpModifiers => Some(Version(27, 0, 0)),
                Self::UnicodeSetsRegex => Some(Version(23, 0, 0)),
            },
            "node" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(18, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(8, 10, 0)),
                Self::NestedRestBinding => Some(Version(6, 0, 0)),
                Self::BigInt => Some(Version(10, 4, 0)),
                Self::NumericSeparator => Some(Version(12, 5, 0)),
                Self::ExplicitResourceManagement => Some(Version(25, 0, 0)),
                Self::Exponentiation => Some(Version(7, 0, 0)),
                Self::AsyncFunctions => Some(Version(7, 6, 0)),
                Self::AsyncGenerators | Self::OptionalCatchBinding | Self::JsonStrings => {
                    Some(Version(10, 0, 0))
                }
                Self::ObjectRestSpread => Some(Version(8, 3, 0)),
                Self::ExportNamespaceFrom => Some(Version(13, 2, 0)),
                Self::NullishCoalescing => Some(Version(14, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(16, 9, 0)),
                Self::LogicalAssignment => Some(Version(15, 0, 0)),
                Self::ClassFields => Some(Version(12, 0, 0)),
                Self::PrivateMethods => Some(Version(14, 6, 0)),
                Self::StaticBlocks => Some(Version(16, 11, 0)),
                Self::DotAllRegex => Some(Version(8, 10, 0)),
                Self::StickyRegex | Self::UnicodeRegex => Some(Version(6, 0, 0)),
                Self::HasIndicesRegex => Some(Version(16, 0, 0)),
                Self::LookbehindAssertion => Some(Version(8, 10, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(10, 0, 0))
                }
                Self::DuplicateNamedCapturingGroupsRegex | Self::RegexpModifiers => {
                    Some(Version(23, 0, 0))
                }
                Self::UnicodeSetsRegex => Some(Version(20, 0, 0)),
            },
            "deno" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(1, 18, 0)),
                Self::TemplateLiteralRevision => Some(Version(1, 0, 0)),
                Self::NestedRestBinding => Some(Version(1, 0, 0)),
                Self::BigInt => Some(Version(1, 0, 0)),
                Self::NumericSeparator => Some(Version(1, 0, 0)),
                Self::ExplicitResourceManagement => None,
                Self::Exponentiation
                | Self::AsyncFunctions
                | Self::AsyncGenerators
                | Self::ObjectRestSpread
                | Self::OptionalCatchBinding
                | Self::JsonStrings
                | Self::ExportNamespaceFrom
                | Self::NullishCoalescing
                | Self::ClassFields
                | Self::PrivateMethods
                | Self::DotAllRegex
                | Self::StickyRegex
                | Self::UnicodeRegex => Some(Version(1, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(1, 9, 0)),
                Self::LogicalAssignment => Some(Version(1, 2, 0)),
                Self::StaticBlocks => Some(Version(1, 14, 0)),
                Self::HasIndicesRegex => Some(Version(1, 8, 0)),
                Self::LookbehindAssertion
                | Self::NamedCapturingGroupsRegex
                | Self::UnicodePropertyRegex => Some(Version(1, 0, 0)),
                Self::DuplicateNamedCapturingGroupsRegex | Self::RegexpModifiers => None,
                Self::UnicodeSetsRegex => Some(Version(1, 32, 0)),
            },
            "electron" => match self {
                Self::UnicodeGroupNamesRegex => Some(Version(17, 0, 0)),
                Self::TemplateLiteralRevision => Some(Version(3, 0, 0)),
                Self::NestedRestBinding => None,
                Self::BigInt => Some(Version(4, 0, 0)),
                Self::NumericSeparator => Some(Version(6, 0, 0)),
                Self::ExplicitResourceManagement => Some(Version(39, 0, 0)),
                Self::Exponentiation => Some(Version(1, 3, 0)),
                Self::AsyncFunctions => Some(Version(1, 6, 0)),
                Self::AsyncGenerators
                | Self::OptionalCatchBinding
                | Self::JsonStrings
                | Self::DotAllRegex => Some(Version(3, 0, 0)),
                Self::ObjectRestSpread => Some(Version(2, 0, 0)),
                Self::ExportNamespaceFrom => Some(Version(5, 0, 0)),
                Self::NullishCoalescing => Some(Version(8, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(13, 0, 0)),
                Self::LogicalAssignment | Self::PrivateMethods => Some(Version(10, 0, 0)),
                Self::ClassFields => Some(Version(6, 0, 0)),
                Self::StaticBlocks => Some(Version(15, 0, 0)),
                Self::StickyRegex => Some(Version(0, 37, 0)),
                Self::UnicodeRegex => Some(Version(1, 1, 0)),
                Self::HasIndicesRegex => Some(Version(13, 0, 0)),
                Self::LookbehindAssertion
                | Self::NamedCapturingGroupsRegex
                | Self::UnicodePropertyRegex => Some(Version(3, 0, 0)),
                Self::DuplicateNamedCapturingGroupsRegex | Self::RegexpModifiers => {
                    Some(Version(31, 0, 0))
                }
                Self::UnicodeSetsRegex => Some(Version(24, 0, 0)),
            },
            "opera_mobile" => match self {
                Self::UnicodeGroupNamesRegex => None,
                Self::TemplateLiteralRevision => None,
                Self::NestedRestBinding => None,
                Self::BigInt => Some(Version(48, 0, 0)),
                Self::NumericSeparator => Some(Version(54, 0, 0)),
                Self::ExplicitResourceManagement => None,
                Self::Exponentiation => Some(Version(41, 0, 0)),
                Self::AsyncFunctions => Some(Version(42, 0, 0)),
                Self::AsyncGenerators | Self::DotAllRegex => Some(Version(46, 0, 0)),
                Self::ObjectRestSpread => Some(Version(44, 0, 0)),
                Self::OptionalCatchBinding | Self::JsonStrings => Some(Version(47, 0, 0)),
                Self::ExportNamespaceFrom => Some(Version(51, 0, 0)),
                Self::NullishCoalescing => Some(Version(57, 0, 0)),
                Self::OptionalChaining | Self::PrivateInObject => Some(Version(64, 0, 0)),
                Self::LogicalAssignment | Self::PrivateMethods => Some(Version(60, 0, 0)),
                Self::ClassFields => Some(Version(53, 0, 0)),
                Self::StaticBlocks => Some(Version(66, 0, 0)),
                Self::StickyRegex => Some(Version(36, 0, 0)),
                Self::UnicodeRegex => Some(Version(37, 0, 0)),
                Self::HasIndicesRegex
                | Self::DuplicateNamedCapturingGroupsRegex
                | Self::RegexpModifiers => None,
                Self::LookbehindAssertion => Some(Version(46, 0, 0)),
                Self::NamedCapturingGroupsRegex | Self::UnicodePropertyRegex => {
                    Some(Version(47, 0, 0))
                }
                Self::UnicodeSetsRegex => Some(Version(75, 0, 0)),
            },
            _ => None,
        }
    }
}
