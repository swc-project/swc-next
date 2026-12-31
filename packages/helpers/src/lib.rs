//! Runtime helper names exported by the `@swc-next/helpers` npm package.

/// Package entry point exposing helpers by their function names.
pub const MODULE: &str = "@swc-next/helpers";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    Intrinsics,
    Pow,
    TaggedTemplate,
    ObjectSpreadGroups,
    BindMethod,
    ModuleMeta,
    DynamicImport,
    ExportStar,
    ModuleNamespace,
    MetadataType,
    DecorateMetadata,
    DecorateParam,
    LegacyDecorators,
    DecoratorReceiver,
    Decorators,
    ClassFields,
    DefineProperty,
    PrivateBrand,
    UsingCtx,
    ForAwait,
    AsyncGeneratorDelegate,
    AsyncGenerator,
    Await,
    SuperReference,
    Async,
    IterableWithGaps,
    ObjectSpread,
    ObjectSpreadHome,
    ObjectSpreadProps,
    ObjectWithoutProperties,
    ToPropertyKey,
    SetFunctionName,
}

impl Helper {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Intrinsics => "_intrinsics",
            Self::Pow => "_pow",
            Self::TaggedTemplate => "_tagged_template",
            Self::ObjectSpreadGroups => "_object_spread_groups",
            Self::BindMethod => "_bind_method",
            Self::ModuleMeta => "_module_meta",
            Self::DynamicImport => "_dynamic_import",
            Self::ExportStar => "_export_star",
            Self::ModuleNamespace => "_module_namespace",
            Self::MetadataType => "_metadata_type",
            Self::DecorateMetadata => "_decorate_metadata",
            Self::DecorateParam => "_decorate_param",
            Self::LegacyDecorators => "_legacy_decorators",
            Self::DecoratorReceiver => "_decorator_receiver",
            Self::Decorators => "_decorators",
            Self::ClassFields => "_class_fields",
            Self::DefineProperty => "_define_property",
            Self::PrivateBrand => "_private_brand",
            Self::UsingCtx => "_using_ctx",
            Self::ForAwait => "_for_await",
            Self::AsyncGeneratorDelegate => "_async_generator_delegate",
            Self::AsyncGenerator => "_async_generator",
            Self::Await => "_await",
            Self::SuperReference => "_super_reference",
            Self::Async => "_async",
            Self::IterableWithGaps => "_iterable_with_gaps",
            Self::ObjectSpread => "_object_spread",
            Self::ObjectSpreadHome => "_object_spread_home",
            Self::ObjectSpreadProps => "_object_spread_props",
            Self::ObjectWithoutProperties => "_object_without_properties",
            Self::ToPropertyKey => "_to_property_key",
            Self::SetFunctionName => "_set_function_name",
        }
    }
}
