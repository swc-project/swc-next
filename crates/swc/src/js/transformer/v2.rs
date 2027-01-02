use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Diagnostic, Lang, SourceType};
use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, SourceMap, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};
use swc_next_ecma_transformer::{
    Assumptions, DecoratorOptions, DecoratorVersion, DefineOptions, Feature, FeatureOverrides,
    FeatureSet, ImportInterop, JsxImportOptions, JsxOptions, JsxRuntime as TransformJsxRuntime,
    ModuleFormat, ModuleOptions, PolyfillMode, PolyfillOptions, ReactRefreshOptions,
    ResolvedTarget, Transformer, TransformerOptions, TypeScriptOptions, features::TargetError,
};

use crate::{
    BoolOr,
    js::{CommentsOption, JsOutput, JsTransformApiOptions},
};

use super::{
    JsAssumptions, JsDecoratorConfig, JsDecoratorVersion, JsDynamicImport, JsFeature, JsImportMeta,
    JsModule, JsModuleConfig, JsModuleInterop, JsModuleType, JsPolyfillConfig, JsPolyfillMode,
    JsReactRefreshConfig, JsTarget, JsTransformerConfig, JsTypeScriptConfig, JsxConfig, JsxRuntime,
    enabled_options, has_errors,
};

fn resolve_target(target: &JsTarget) -> Result<ResolvedTarget, TargetError> {
    match target {
        JsTarget::Query(query) => ResolvedTarget::from_query(query),
        JsTarget::Queries(queries) => ResolvedTarget::from_browserslist(queries),
        JsTarget::Engines(engines) => ResolvedTarget::from_engines(
            engines
                .iter()
                .map(|(name, version)| (name.as_str(), version.as_str())),
        ),
    }
}

fn config_error(message: &'static str, detail: impl ToString) -> Vec<Diagnostic> {
    let mut diagnostic = Diagnostic::error(message, swc_next_ecma_ast::DUMMY_SP);
    diagnostic.help = Some(detail.to_string().into());
    vec![diagnostic]
}

fn resolve_polyfill(
    option: Option<BoolOr<JsPolyfillConfig>>,
    inherited: Option<&ResolvedTarget>,
) -> Result<Option<PolyfillOptions>, Vec<Diagnostic>> {
    const ERROR: &str = "Invalid polyfill configuration";
    let config = match option {
        None | Some(BoolOr::Bool(false)) => return Ok(None),
        Some(BoolOr::Bool(true)) => {
            return Err(config_error(
                ERROR,
                "Specify mode and coreJs or disable polyfill with false",
            ));
        }
        Some(BoolOr::Options(config)) => config,
    };
    let target = config
        .target
        .as_ref()
        .map(resolve_target)
        .transpose()
        .map_err(|error| config_error(ERROR, error))?;
    let mode = match config.mode {
        JsPolyfillMode::UsageGlobal => PolyfillMode::Usage,
        JsPolyfillMode::EntryGlobal => PolyfillMode::Entry,
    };
    PolyfillOptions::resolve(
        mode,
        &config.core_js,
        target.as_ref().or(inherited),
        config.proposals.unwrap_or(false),
        &config.modules.unwrap_or_default(),
    )
    .map_err(|error| config_error(ERROR, error))
}

pub(super) fn to_options(
    config: JsTransformerConfig,
    filename: Option<String>,
) -> Result<TransformerOptions, Vec<Diagnostic>> {
    let target = config
        .target
        .as_ref()
        .map(resolve_target)
        .transpose()
        .map_err(|error| config_error("Invalid transformer target", error))?;
    let supported = target
        .as_ref()
        .map_or_else(FeatureSet::all, ResolvedTarget::supported);
    let polyfill = resolve_polyfill(config.polyfill, target.as_ref())?;
    let mut features = FeatureOverrides::default();
    for (feature, enabled) in config.features.into_iter().flatten() {
        let feature = match feature {
            JsFeature::ExponentiationOperator => Feature::Exponentiation,
            JsFeature::AsyncToGenerator => Feature::AsyncFunctions,
            JsFeature::AsyncGeneratorFunctions => Feature::AsyncGenerators,
            JsFeature::ObjectRestSpread => Feature::ObjectRestSpread,
            JsFeature::OptionalCatchBinding => Feature::OptionalCatchBinding,
            JsFeature::ExportNamespaceFrom => Feature::ExportNamespaceFrom,
            JsFeature::NullishCoalescingOperator => Feature::NullishCoalescing,
            JsFeature::OptionalChaining => Feature::OptionalChaining,
            JsFeature::LogicalAssignmentOperators => Feature::LogicalAssignment,
            JsFeature::ClassStaticBlock => Feature::StaticBlocks,
            JsFeature::ClassProperties => {
                features.set(Feature::PrivateMethods, enabled);
                Feature::ClassFields
            }
            JsFeature::PrivatePropertyInObject => Feature::PrivateInObject,
            JsFeature::NumericSeparator => Feature::NumericSeparator,
            JsFeature::JsonStrings => Feature::JsonStrings,
            JsFeature::BigInt => Feature::BigInt,
            JsFeature::NestedRestBinding => Feature::NestedRestBinding,
            JsFeature::TemplateLiteralRevision => Feature::TemplateLiteralRevision,
            JsFeature::ExplicitResourceManagement => Feature::ExplicitResourceManagement,
            JsFeature::DotallRegex => Feature::DotAllRegex,
            JsFeature::NamedCapturingGroupsRegex => Feature::NamedCapturingGroupsRegex,
            JsFeature::UnicodeGroupNamesRegex => Feature::UnicodeGroupNamesRegex,
            JsFeature::DuplicateNamedCapturingGroupsRegex => {
                Feature::DuplicateNamedCapturingGroupsRegex
            }
            JsFeature::UnicodePropertyRegex => Feature::UnicodePropertyRegex,
            JsFeature::RegexpModifiers => Feature::RegexpModifiers,
            JsFeature::StickyRegex => Feature::StickyRegex,
            JsFeature::UnicodeRegex => Feature::UnicodeRegex,
            JsFeature::UnicodeSetsRegex => Feature::UnicodeSetsRegex,
        };
        features.set(feature, enabled);
    }
    let decorators: Option<DecoratorOptions> = enabled_options(config.decorators);
    if let Some(DecoratorOptions {
        version: DecoratorVersion::V2023_11,
        metadata: true,
    }) = decorators
    {
        let mut diagnostic = Diagnostic::error(
            "Invalid decorator configuration",
            swc_next_ecma_ast::DUMMY_SP,
        );
        diagnostic.help = Some("Decorator metadata requires legacy decorators".into());
        return Err(vec![diagnostic]);
    }
    Ok(TransformerOptions {
        module: config.module.map(Into::into).unwrap_or_default(),
        define: config
            .define
            .filter(|map| !map.is_empty())
            .map(DefineOptions::new)
            .transpose()?,
        decorators,
        polyfill,
        supported,
        features,
        filename: config.filename.or(filename),
        assumptions: config.assumptions.map(Into::into).unwrap_or_default(),
        typescript: enabled_options(config.typescript),
        jsx: enabled_options(config.jsx),
    })
}

/// Transform a source file using the v2 transformer pipeline.
pub fn transform_js(source: &str, options: JsTransformApiOptions) -> JsOutput {
    transform_js_inner::<true>(source, options)
}

#[doc(hidden)]
pub fn transform_js_recovering(source: &str, options: JsTransformApiOptions) -> JsOutput {
    transform_js_inner::<false>(source, options)
}

fn transform_js_inner<const STOP_ON_ERRORS: bool>(
    source: &str,
    options: JsTransformApiOptions,
) -> JsOutput {
    let mut output = JsOutput::default();

    // ======================= Options =======================
    let parser_options = options.parser.unwrap_or_default();
    let output_comments = options.comments.unwrap_or(CommentsOption::All);
    let lang = {
        let inferred = options.filename.as_deref().map(Lang::from_path);
        let explicit = parser_options.lang.map(Into::into);
        explicit.or(inferred).unwrap_or_default()
    };
    let transform = {
        let mut transform = options.transformer.unwrap_or_default();
        let typescript = BoolOr::Bool(lang.is_typescript());
        let jsx = BoolOr::Bool(lang.is_jsx());
        transform.typescript.get_or_insert(typescript);
        transform.jsx.get_or_insert(jsx);
        transform
    };

    // ======================= Parse =======================
    let allocator = Allocator::default();
    let mut ast = {
        let jsx_enabled = !matches!(&transform.jsx, None | Some(BoolOr::Bool(false)));
        let typescript_enabled = !matches!(&transform.typescript, None | Some(BoolOr::Bool(false)));
        let amd = transform
            .module
            .is_some_and(|module| module.module_type() == JsModuleType::Amd);
        let collect_pragmas = parser_options.comments.is_none()
            && (jsx_enabled || (typescript_enabled && lang.is_jsx()) || amd);
        let parser_comments = if collect_pragmas {
            CommentsOption::All
        } else {
            parser_options.comments.unwrap_or(output_comments)
        };
        let source_type = {
            let inferred = options.filename.as_deref().map(SourceType::from_path);
            let explicit = parser_options.source_type.map(Into::into);
            explicit.or(inferred).unwrap_or_default()
        };
        let parser_options = ParserOptions {
            source_type,
            lang,
            comments: parser_comments.into(),
            // V2 removes parentheses together with nested sequences before binding.
            preserve_parens: true,
            ..parser_options.into()
        };
        let parser = Parser::init(&allocator, source, parser_options, NoTokenParserConfig);
        let parsed = parser.parse();
        output.diagnostics.extend(parsed.diagnostics);
        if STOP_ON_ERRORS && has_errors(&output.diagnostics) {
            return output;
        }
        parsed.ast
    };

    // ======================= Normalize =======================
    let transform = match to_options(transform, options.filename.clone()) {
        Ok(options) => options,
        Err(diagnostics) => {
            output.diagnostics.extend(diagnostics);
            return output;
        }
    };
    let transformer = Transformer::prepare(&mut ast, &transform);

    // ======================= Analyze and Transform =======================
    let semantic_errors = parser_options.semantic_errors.unwrap_or(false);
    if transformer.is_some() || semantic_errors {
        let check_syntax = if semantic_errors {
            SyntaxChecks::all()
        } else {
            SyntaxChecks::empty()
        };
        let analyzed = analyze(&mut ast, AnalyzeOptions { check_syntax });
        output.diagnostics.extend(analyzed.diagnostics);
        if STOP_ON_ERRORS && has_errors(&output.diagnostics) {
            return output;
        }
        if let Some(transformer) = transformer {
            output
                .diagnostics
                .extend(transformer.transform(analyzed.semantic).diagnostics);
        }
    }

    // ======================= Generate =======================
    {
        if output_comments == CommentsOption::None {
            // SAFETY: This AST remains owned by the transform call.
            unsafe { ast.ast_mut() }.clear_attached_comments();
        }
        let mut generator = GeneratorOptions::from(options.generator.unwrap_or_default());
        let source_map = options.source_map.unwrap_or(false);
        let filename = options.filename.as_deref().unwrap_or("input.js");
        generator.source_map_path = source_map.then(|| filename.into());
        generator.comments = if output_comments == CommentsOption::All {
            Comments::all()
        } else {
            Comments::none()
        };
        let generated = generate(&ast, generator);
        output.code = generated.code;
        output.map = generated.map.map(SourceMap::into_owned);
    }

    output
}

impl From<JsTypeScriptConfig> for TypeScriptOptions {
    fn from(options: JsTypeScriptConfig) -> Self {
        let defaults = Self::default();
        Self {
            verbatim_module_syntax: options
                .verbatim_module_syntax
                .unwrap_or(defaults.verbatim_module_syntax),
            preserve_const_enums: options
                .preserve_const_enums
                .unwrap_or(defaults.preserve_const_enums),
            jsx: JsxImportOptions {
                pragma: options.jsx_pragma,
                pragma_frag: options.jsx_pragma_frag,
            },
        }
    }
}

impl From<JsxRuntime> for TransformJsxRuntime {
    fn from(runtime: JsxRuntime) -> Self {
        match runtime {
            JsxRuntime::Classic => Self::Classic,
            JsxRuntime::Automatic => Self::Automatic,
        }
    }
}

impl From<JsxConfig> for JsxOptions {
    fn from(options: JsxConfig) -> Self {
        let defaults = Self::default();
        Self {
            preserve: options.preserve.unwrap_or(defaults.preserve),
            runtime: options.runtime.map(Into::into).unwrap_or(defaults.runtime),
            development: options.development.unwrap_or(defaults.development),
            source_self: options.source_self.unwrap_or(defaults.source_self),
            import_source: options.import_source,
            pragma: options.pragma,
            pragma_frag: options.pragma_frag,
            throw_if_namespace: options
                .throw_if_namespace
                .unwrap_or(defaults.throw_if_namespace),
            pure: options.pure,
            display_name: options.display_name.unwrap_or(defaults.display_name),
            refresh: enabled_options(options.refresh),
        }
    }
}

impl From<JsReactRefreshConfig> for ReactRefreshOptions {
    fn from(options: JsReactRefreshConfig) -> Self {
        let defaults = Self::default();
        Self {
            refresh_reg: options.refresh_reg.unwrap_or(defaults.refresh_reg),
            refresh_sig: options.refresh_sig.unwrap_or(defaults.refresh_sig),
            emit_full_signatures: options
                .emit_full_signatures
                .unwrap_or(defaults.emit_full_signatures),
        }
    }
}

impl From<JsAssumptions> for Assumptions {
    fn from(options: JsAssumptions) -> Self {
        let mut assumptions = Self::default();
        let mut set = |flag, value: Option<bool>| {
            if let Some(enabled) = value {
                assumptions.set(flag, enabled);
            }
        };
        set(Self::ARRAY_LIKE_IS_ITERABLE, options.array_like_is_iterable);
        set(Self::CONSTANT_REEXPORTS, options.constant_reexports);
        set(Self::CONSTANT_SUPER, options.constant_super);
        set(Self::ENUMERABLE_MODULE_META, options.enumerable_module_meta);
        set(Self::IGNORE_FUNCTION_LENGTH, options.ignore_function_length);
        set(
            Self::IGNORE_TO_PRIMITIVE_HINT,
            options.ignore_to_primitive_hint,
        );
        set(Self::ITERABLE_IS_ARRAY, options.iterable_is_array);
        set(
            Self::MUTABLE_TEMPLATE_OBJECT,
            options.mutable_template_object,
        );
        set(Self::NO_CLASS_CALLS, options.no_class_calls);
        set(
            Self::NO_CLASS_PROTOTYPE_ASSIGN,
            options.no_class_prototype_assign,
        );
        set(
            Self::NO_CONSTRUCTOR_PRIMITIVE_RETURN,
            options.no_constructor_primitive_return,
        );
        set(Self::NO_DOCUMENT_ALL, options.no_document_all);
        set(
            Self::NO_INCOMPLETE_NS_IMPORT_DETECTION,
            options.no_incomplete_ns_import_detection,
        );
        set(Self::NO_NEW_ARROWS, options.no_new_arrows);
        set(
            Self::NO_UNINITIALIZED_PRIVATE_FIELD_ACCESS,
            options.no_uninitialized_private_field_access,
        );
        set(Self::NO_UNINITIALIZED_THIS, options.no_uninitialized_this);
        set(Self::OBJECT_REST_NO_SYMBOLS, options.object_rest_no_symbols);
        set(
            Self::PRIVATE_FIELDS_AS_SYMBOLS,
            options.private_fields_as_symbols,
        );
        set(
            Self::PRIVATE_FIELDS_AS_PROPERTIES,
            options.private_fields_as_properties,
        );
        set(Self::PURE_GETTERS, options.pure_getters);
        set(Self::SET_CLASS_METHODS, options.set_class_methods);
        set(
            Self::SET_COMPUTED_PROPERTIES,
            options.set_computed_properties,
        );
        set(
            Self::SET_PUBLIC_CLASS_FIELDS,
            options.set_public_class_fields,
        );
        set(Self::SET_SPREAD_PROPERTIES, options.set_spread_properties);
        set(
            Self::SKIP_FOR_OF_ITERATOR_CLOSING,
            options.skip_for_of_iterator_closing,
        );
        set(
            Self::SUPER_IS_CALLABLE_CONSTRUCTOR,
            options.super_is_callable_constructor,
        );
        assumptions
    }
}

impl From<JsDecoratorConfig> for DecoratorOptions {
    fn from(options: JsDecoratorConfig) -> Self {
        Self {
            version: match options.version.unwrap_or_default() {
                JsDecoratorVersion::Legacy => DecoratorVersion::Legacy,
                JsDecoratorVersion::V2023_11 => DecoratorVersion::V2023_11,
            },
            metadata: options.metadata.unwrap_or(false),
        }
    }
}

impl From<JsModule> for ModuleOptions {
    fn from(module: JsModule) -> Self {
        let format = match module.module_type() {
            JsModuleType::Preserve => ModuleFormat::Preserve,
            JsModuleType::CommonJs => ModuleFormat::CommonJs,
            JsModuleType::Amd => ModuleFormat::Amd,
            JsModuleType::Umd => ModuleFormat::Umd,
            JsModuleType::SystemJs => ModuleFormat::SystemJs,
        };
        let (interop, dynamic_import, import_meta) = match module {
            JsModule::Config(JsModuleConfig::CommonJs(config)) => {
                (config.interop, config.dynamic_import, config.import_meta)
            }
            JsModule::Config(JsModuleConfig::Amd(config)) => {
                (config.interop, config.dynamic_import, config.import_meta)
            }
            JsModule::Config(JsModuleConfig::Umd(config)) => (config.interop, None, None),
            _ => (None, None, None),
        };
        let interop = match interop.unwrap_or_default() {
            JsModuleInterop::Babel => ImportInterop::Babel,
            JsModuleInterop::Node => ImportInterop::Node,
            JsModuleInterop::None => ImportInterop::None,
        };
        Self {
            format,
            interop,
            preserve_dynamic_import: matches!(dynamic_import, Some(JsDynamicImport::Preserve)),
            preserve_import_meta: matches!(import_meta, Some(JsImportMeta::Preserve)),
        }
    }
}
