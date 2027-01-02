use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use jsonc_parser::{ParseOptions, parse_to_serde_value};
use jwalk::WalkDir;
use rayon::prelude::*;
use serde_json::Value;
use swc_core::{
    base::config::{
        Config, FileMatcher, GlobalInliningPassEnvs, InputSourceMap, IsModule, ModuleConfig,
        OptimizerConfig, OutputCharset, Rc, SimplifyOption, SourceMapsConfig, TransformConfig,
    },
    ecma::{
        ast::EsVersion as SwcEsVersion,
        parser::Syntax,
        preset_env::{Caniuse, EnvConfig, Feature, FeatureOrModule, Mode},
        transforms::{base::assumptions::Assumptions, react::Runtime},
    },
};
use swc_next::{
    BoolOr,
    js::{
        CommentsOption, JsTransformApiOptions,
        generator::JsGeneratorConfig,
        parser::JsParserConfig,
        transformer::{
            JsAmdModuleConfig, JsAssumptions, JsCommonJsModuleConfig, JsDecoratorConfig,
            JsDecoratorVersion, JsDynamicImport, JsFeature, JsImportMeta, JsModule, JsModuleConfig,
            JsModuleInterop, JsModuleType, JsPolyfillConfig, JsPolyfillMode, JsReactRefreshConfig,
            JsTarget, JsTransformerConfig, JsTypeScriptConfig, JsUmdModuleConfig, JsxConfig,
            JsxRuntime,
        },
    },
};
use swc_next_ecma_ast::{Lang, SourceType};

use crate::{
    cases::{Case, TransformCase, fixtures},
    util::{read_optional, with_suffix},
};

#[derive(Debug)]
pub struct SwcTransformCase {
    path: PathBuf,
    name: String,
    input: String,
    output: String,
    options: Option<SwcCaseConfig>,
    unsupported_snapshot: bool,
}

impl SwcTransformCase {
    fn try_read() -> io::Result<Vec<Self>> {
        let root = fixtures().join("swc/crates/swc/tests/compile");
        let mut paths = Vec::new();
        for entry in WalkDir::new(&root) {
            let entry = entry.map_err(io::Error::other)?;
            if !entry.file_type().is_dir() || entry.file_name() != "input" {
                continue;
            }
            let input_dir = entry.path();
            // The fixture macro ignores hidden fixture directories, but the
            // compiler walks every source inside a selected input directory.
            for entry in WalkDir::new(&input_dir).skip_hidden(false) {
                let entry = entry.map_err(io::Error::other)?;
                let path = entry.path();
                if !entry.file_type().is_file()
                    || !matches!(
                        path.extension().and_then(|v| v.to_str()),
                        Some("js" | "jsx" | "ts" | "tsx")
                    )
                {
                    continue;
                }
                let relative_path = path.strip_prefix(&input_dir).unwrap();
                let output = input_dir
                    .parent()
                    .unwrap()
                    .join("output")
                    .join(relative_path);
                paths.push((path, output));
            }
        }
        let mut cases = paths
            .into_par_iter()
            .map(|(path, output)| {
                let options = from_test_path(&path, &root)?;
                // This suite compares emitted code. Diagnostics, source maps and
                // additional compiler products need APIs that are not yet exposed.
                let mut unsupported_snapshot = false;
                for suffix in [".stderr", ".map", ".d.ts", ".extra.json"] {
                    let snapshot = read_optional(&with_suffix(&output, suffix))?;
                    unsupported_snapshot |= snapshot.is_some_and(|source| !source.is_empty());
                }
                let raw = with_suffix(&output, ".raw");
                let output = if raw.is_file() { raw } else { output };
                let output = read_optional(&output)?.unwrap_or_default();
                let relative_path = path.strip_prefix(&root).unwrap();
                Ok(Self {
                    name: relative_path.to_string_lossy().replace('\\', "/"),
                    input: fs::read_to_string(&path)?,
                    path,
                    output,
                    options,
                    unsupported_snapshot,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        cases.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        Ok(cases)
    }
}

impl Case for SwcTransformCase {
    const NAME: &'static str = "swc";

    fn read() -> Vec<Self> {
        Self::try_read().unwrap()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn code(&self) -> &str {
        &self.input
    }

    fn source_type(&self) -> SourceType {
        self.options
            .as_ref()
            .map_or(SourceType::Module, |case| source_type(&case.config))
    }

    fn lang(&self) -> Lang {
        self.options
            .as_ref()
            .map_or(Lang::Js, |case| lang(&case.config))
    }

    fn expects_error(&self) -> bool {
        false
    }
}

impl TransformCase for SwcTransformCase {
    fn supports_options(&self) -> bool {
        !self.unsupported_snapshot && self.options.as_ref().is_some_and(supports_options)
    }

    fn expected_output(&self) -> Option<&str> {
        Some(&self.output)
    }

    fn options(&self) -> JsTransformApiOptions {
        options(self.options.as_ref().unwrap(), &self.path)
    }
}

#[derive(Debug)]
struct SwcCaseConfig {
    config: Config,
    env_target: Option<JsTarget>,
    inline_helpers: bool,
}

const UNSUPPORTED_ENV_FEATURES: &[Feature] = &[
    // ES2015
    Feature::BlockScopedFunctions,
    Feature::TemplateLiterals,
    Feature::Classes,
    Feature::NewTarget,
    Feature::Spread,
    Feature::ObjectSuper,
    Feature::ForOf,
    Feature::Parameters,
    Feature::ArrowFunctions,
    Feature::ShorthandProperties,
    Feature::FunctionName,
    Feature::DuplicateKeys,
    Feature::TypeOfSymbol,
    Feature::ComputedProperties,
    Feature::Destructuring,
    Feature::BlockScoping,
    Feature::Regenerator,
    // ES3
    Feature::PropertyLiterals,
    Feature::MemberExpressionLiterals,
    Feature::ReservedWords,
];

/// Select the nearest .swcrc; parent configurations are not merged.
fn from_test_path(path: &Path, root: &Path) -> io::Result<Option<SwcCaseConfig>> {
    for dir in path.parent().unwrap().ancestors() {
        if let Some(source) = read_optional(&dir.join(".swcrc"))? {
            return Ok(from_source(&source, path));
        }
        if dir == root {
            break;
        }
    }
    Ok(Rc::default()
        .into_config(Some(path))
        .ok()
        .flatten()
        .map(|config| SwcCaseConfig {
            config,
            env_target: None,
            inline_helpers: false,
        }))
}

fn parse_env_target(value: &Value) -> Option<JsTarget> {
    let raw = value.get("env")?.get("targets")?;
    if raw.is_null() {
        return None;
    }
    if let Some(map) = raw.as_object()
        && map.get("esmodules").and_then(Value::as_bool) == Some(true)
        && map.len() == 1
    {
        return Some(JsTarget::Query("supports es6-module".into()));
    }
    serde_json::from_value(raw.clone()).ok()
}

fn from_source(source: &str, path: &Path) -> Option<SwcCaseConfig> {
    let source = source.trim_start_matches('\u{feff}');
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    };
    let value: Value = parse_to_serde_value(source, &options).ok()?;
    let values = match value {
        Value::Array(values) => values,
        value => vec![value],
    };
    for value in values {
        // Select before decoding options so an unsupported, unselected branch
        // does not hide a supported configuration.
        if let Some(test) = value.get("test").filter(|v| !v.is_null()) {
            let matcher: FileMatcher = serde_json::from_value(test.clone()).ok()?;
            if !matcher.matches(path).ok()? {
                continue;
            }
        }
        if let Some(exclude) = value.get("exclude").filter(|v| !v.is_null()) {
            let matcher: FileMatcher = serde_json::from_value(exclude.clone()).ok()?;
            if matcher.matches(path).ok()? {
                continue;
            }
        }
        let env_target = parse_env_target(&value);
        let inline_helpers = value
            .get("jsc")
            .and_then(|jsc| jsc.get("externalHelpers"))
            .and_then(Value::as_bool)
            == Some(false);
        let mut config: Config = serde_json::from_value(value).ok()?;
        config.adjust(path);
        return Some(SwcCaseConfig {
            config,
            env_target,
            inline_helpers,
        });
    }
    None
}

fn source_type(config: &Config) -> SourceType {
    match config.is_module.unwrap_or_default() {
        IsModule::Bool(false) => SourceType::Script,
        IsModule::Bool(true) => SourceType::Module,
        IsModule::Unknown => SourceType::Unambiguous,
        IsModule::CommonJS => SourceType::CommonJs,
    }
}

fn lang(config: &Config) -> Lang {
    match config.jsc.syntax.unwrap_or_default() {
        Syntax::Typescript(parser) if parser.dts => Lang::Dts,
        Syntax::Typescript(parser) if parser.tsx => Lang::Tsx,
        Syntax::Typescript(_) => Lang::Ts,
        Syntax::Es(parser) if parser.jsx => Lang::Jsx,
        _ => Lang::Js,
    }
}

fn map_es_version(version: SwcEsVersion) -> Option<&'static str> {
    match version {
        // SwcEsVersion::Es3 => Some("es3"),
        // SwcEsVersion::Es5 => Some("es5"),
        SwcEsVersion::Es3 | SwcEsVersion::Es5 => None,
        SwcEsVersion::Es2015 => Some("es2015"),
        SwcEsVersion::Es2016 => Some("es2016"),
        SwcEsVersion::Es2017 => Some("es2017"),
        SwcEsVersion::Es2018 => Some("es2018"),
        SwcEsVersion::Es2019 => Some("es2019"),
        SwcEsVersion::Es2020 => Some("es2020"),
        SwcEsVersion::Es2021 => Some("es2021"),
        SwcEsVersion::Es2022 => Some("es2022"),
        SwcEsVersion::Es2023 => Some("es2023"),
        SwcEsVersion::Es2024 => Some("es2024"),
        SwcEsVersion::EsNext => Some("esnext"),
    }
}

fn map_decorators(config: &Config) -> Option<Option<JsDecoratorConfig>> {
    let syntax = config.jsc.syntax.unwrap_or_default();
    if !syntax.decorators() {
        return Some(None);
    }
    let default_transform = TransformConfig::default();
    let transform = config.jsc.transform.as_ref().unwrap_or(&default_transform);
    let version = transform
        .decorator_version
        .map(|version| format!("{version:?}"));
    match version.as_deref() {
        None | Some("V202112") if transform.legacy_decorator.into_bool() => {
            Some(Some(JsDecoratorConfig {
                version: Some(JsDecoratorVersion::Legacy),
                metadata: Some(transform.decorator_metadata.into_bool()),
            }))
        }
        Some("V202311") => Some(Some(JsDecoratorConfig {
            version: Some(JsDecoratorVersion::V2023_11),
            metadata: Some(false),
        })),
        _ => None,
    }
}

fn map_module(config: &Config) -> Option<Option<JsModule>> {
    let Some(module) = config.module.as_ref() else {
        return Some(None);
    };
    let value = serde_json::to_value(module).ok()?;
    let map = value.as_object()?;
    let kind = match module {
        ModuleConfig::Es6(_) => JsModuleType::Preserve,
        ModuleConfig::CommonJs(_) => JsModuleType::CommonJs,
        ModuleConfig::Amd(_) => JsModuleType::Amd,
        ModuleConfig::Umd(_) => JsModuleType::Umd,
        ModuleConfig::SystemJs(_) => JsModuleType::SystemJs,
        _ => return None,
    };

    let supports_import_options = matches!(kind, JsModuleType::CommonJs | JsModuleType::Amd);
    let mut interop = None;
    let mut no_interop = None;
    let mut dynamic_import = None;
    let mut import_meta = None;
    let mut export_interop_annotation = None;
    for (key, val) in map {
        match key.as_str() {
            "type" => {}
            "importInterop" => {
                if !matches!(
                    kind,
                    JsModuleType::CommonJs | JsModuleType::Amd | JsModuleType::Umd
                ) {
                    return None;
                }
                interop = Some(match val.as_str()? {
                    "swc" | "babel" => JsModuleInterop::Babel,
                    "node" => JsModuleInterop::Node,
                    "none" => JsModuleInterop::None,
                    _ => return None,
                });
            }
            "noInterop" => {
                if !matches!(
                    kind,
                    JsModuleType::CommonJs | JsModuleType::Amd | JsModuleType::Umd
                ) {
                    return None;
                }
                no_interop = Some(val.as_bool()?);
            }
            "exportInteropAnnotation" => {
                if kind != JsModuleType::CommonJs {
                    return None;
                }
                export_interop_annotation = Some(val.as_bool()?);
            }
            "ignoreDynamic" if supports_import_options => {
                dynamic_import = Some(if val.as_bool()? {
                    JsDynamicImport::Preserve
                } else {
                    JsDynamicImport::Transform
                });
            }
            "preserveImportMeta" if supports_import_options => {
                import_meta = Some(if val.as_bool()? {
                    JsImportMeta::Preserve
                } else {
                    JsImportMeta::Transform
                });
            }
            _ => return None,
        }
    }

    let interop = interop.or_else(|| {
        no_interop.map(|no_interop| {
            if no_interop {
                JsModuleInterop::None
            } else {
                JsModuleInterop::Babel
            }
        })
    });
    if kind == JsModuleType::CommonJs && export_interop_annotation == Some(false) {
        return None;
    }

    if interop.is_none() && dynamic_import.is_none() && import_meta.is_none() {
        Some(Some(JsModule::Type(kind)))
    } else {
        let config = match kind {
            JsModuleType::CommonJs => JsModuleConfig::CommonJs(JsCommonJsModuleConfig {
                interop,
                dynamic_import,
                import_meta,
            }),
            JsModuleType::Amd => JsModuleConfig::Amd(JsAmdModuleConfig {
                interop,
                dynamic_import,
                import_meta,
            }),
            JsModuleType::Umd => JsModuleConfig::Umd(JsUmdModuleConfig { interop }),
            JsModuleType::Preserve | JsModuleType::SystemJs => return None,
        };
        Some(Some(JsModule::Config(config)))
    }
}

fn supports_options(case: &SwcCaseConfig) -> bool {
    let config = &case.config;
    let jsc = &config.jsc;
    if case.inline_helpers
        || jsc.loose.into_bool()
        || config.env.as_ref().is_some_and(|env| env.loose)
    {
        return false;
    }
    if let Some(env) = &config.env {
        let polyfill_supported = env.core_js.is_none_or(|version| version.major == 3);
        if jsc.target.is_some()
            || !env
                .include
                .iter()
                .chain(&env.exclude)
                .all(is_supported_feature)
            || !polyfill_supported
            || env.force_all_transforms
            || !env.skip.is_empty()
        {
            return false;
        }
        if env.targets.is_none() || case.env_target.is_none() {
            return false;
        }
        let feature_config = EnvConfig::from(env.clone()).get_feature_config();
        if UNSUPPORTED_ENV_FEATURES
            .iter()
            .any(|&feature| !feature_config.caniuse(feature))
        {
            return false;
        }
    } else if map_es_version(jsc.target.unwrap_or_default()).is_none() {
        return false;
    }
    let syntax_supported = match jsc.syntax.unwrap_or_default() {
        Syntax::Es(parser) => {
            !parser.export_default_from && !parser.fn_bind && !parser.explicit_resource_management
        }
        Syntax::Typescript(parser) => {
            !parser.disallow_ambiguous_jsx_like && !parser.no_early_errors
        }
    };
    if !syntax_supported || map_decorators(config).is_none() || map_module(config).is_none() {
        return false;
    }
    if let Some(transform) = jsc.transform.as_ref()
        && (transform.ts_enum_is_mutable.into_bool()
            || transform.const_modules.is_some()
            || transform
                .optimizer
                .as_ref()
                .is_some_and(|optimizer| map_define(optimizer).is_none())
            || transform.regenerator.import_path.is_some()
            || transform.react_compiler.is_true()
            || transform.react_compiler.is_obj()
            || transform.hidden.jest.into_bool())
    {
        return false;
    }
    let experimental = &jsc.experimental;
    matches!(
        config.source_maps,
        None | Some(SourceMapsConfig::Bool(false))
    ) && matches!(
        config.input_source_map,
        None | Some(InputSourceMap::Bool(false))
    ) && config.source_map_ignore_list.is_none()
        && !jsc.keep_class_names.into_bool()
        && jsc.base_url.as_os_str().is_empty()
        && jsc.paths.is_empty()
        && jsc.minify.is_none()
        && !jsc.rewrite_relative_import_extensions.into_bool()
        && !jsc.preserve_symlinks.into_bool()
        && jsc.output.preamble.is_empty()
        && jsc.output.source_map_url.is_none()
        && !jsc.output.preserve_annotations.into_bool()
        && !experimental.emit_assert_for_import_attributes.into_bool()
        && !experimental.keep_import_attributes.into_bool()
        && !experimental.emit_source_map_scopes.into_bool()
        && !experimental.emit_isolated_dts.into_bool()
        && !experimental
            .disable_builtin_transforms_for_internal_testing
            .into_bool()
        && experimental.plugins.is_none()
        && experimental.plugin_env_vars.is_none()
}

fn map_define(optimizer: &OptimizerConfig) -> Option<Option<BTreeMap<String, String>>> {
    if optimizer.jsonify.is_some() {
        return None;
    }
    if !matches!(optimizer.simplify, None | Some(SimplifyOption::Bool(false))) {
        return None;
    }
    let Some(globals) = optimizer.globals.as_ref() else {
        return Some(None);
    };
    let mut defines = BTreeMap::new();
    match &globals.envs {
        GlobalInliningPassEnvs::List(list) if !list.is_empty() => return None,
        GlobalInliningPassEnvs::List(_) => {}
        GlobalInliningPassEnvs::Map(map) => {
            for (k, v) in map {
                let key = format!(
                    "process.env[{}]",
                    serde_json::to_string(k.as_str()).unwrap()
                );
                defines.insert(key, v.to_string());
            }
        }
    }
    for (k, v) in &globals.vars {
        defines.insert(k.to_string(), v.to_string());
    }
    for (k, v) in &globals.typeofs {
        let value = serde_json::to_string(v.as_str()).unwrap();
        defines.insert(format!("typeof {k}"), value);
    }
    Some((!defines.is_empty()).then_some(defines))
}

fn map_feature(feature: Feature) -> Option<JsFeature> {
    match feature {
        Feature::ExponentiationOperator => Some(JsFeature::ExponentiationOperator),
        Feature::AsyncToGenerator => Some(JsFeature::AsyncToGenerator),
        Feature::AsyncGeneratorFunctions => Some(JsFeature::AsyncGeneratorFunctions),
        Feature::ObjectRestSpread => Some(JsFeature::ObjectRestSpread),
        Feature::OptionalCatchBinding => Some(JsFeature::OptionalCatchBinding),
        Feature::ExportNamespaceFrom => Some(JsFeature::ExportNamespaceFrom),
        Feature::NullishCoalescing => Some(JsFeature::NullishCoalescingOperator),
        Feature::OptionalChaining => Some(JsFeature::OptionalChaining),
        Feature::LogicalAssignmentOperators => Some(JsFeature::LogicalAssignmentOperators),
        Feature::ClassStaticBlock => Some(JsFeature::ClassStaticBlock),
        Feature::ClassProperties => Some(JsFeature::ClassProperties),
        Feature::PrivatePropertyInObject => Some(JsFeature::PrivatePropertyInObject),
        Feature::DotAllRegex => Some(JsFeature::DotallRegex),
        Feature::StickyRegex => Some(JsFeature::StickyRegex),
        Feature::UnicodeRegex => Some(JsFeature::UnicodeRegex),
        Feature::UnicodeSetsRegex => Some(JsFeature::UnicodeSetsRegex),
        _ => None,
    }
}

fn is_supported_feature(feature: &FeatureOrModule) -> bool {
    match feature {
        FeatureOrModule::Feature(feature) => map_feature(*feature).is_some(),
        FeatureOrModule::CoreJsModule(module) => module != "regenerator-runtime/runtime.js",
    }
}

fn polyfill_options(config: &Config) -> Option<BoolOr<JsPolyfillConfig>> {
    let env = config.env.as_ref()?;
    let mode = match env.mode? {
        Mode::Entry => JsPolyfillMode::EntryGlobal,
        Mode::Usage => JsPolyfillMode::UsageGlobal,
    };
    let core_js = match env.core_js {
        Some(v) => format!("{}.{}.{}", v.major, v.minor, v.patch),
        None => "3.0.0".into(),
    };
    let mut modules = BTreeMap::new();
    for item in &env.include {
        if let FeatureOrModule::CoreJsModule(module) = item {
            modules.insert(module.clone(), true);
        }
    }
    for item in &env.exclude {
        if let FeatureOrModule::CoreJsModule(module) = item {
            modules.insert(module.clone(), false);
        }
    }
    Some(BoolOr::Options(JsPolyfillConfig {
        mode,
        core_js,
        target: None,
        proposals: Some(env.shipped_proposals),
        modules: (!modules.is_empty()).then_some(modules),
    }))
}

fn feature_overrides(config: &Config) -> Option<BTreeMap<JsFeature, bool>> {
    let env = config.env.as_ref()?;
    if env.include.is_empty() && env.exclude.is_empty() {
        return None;
    }
    let mut overrides = BTreeMap::new();
    for item in &env.include {
        if let FeatureOrModule::Feature(feature) = item
            && let Some(js_feature) = map_feature(*feature)
        {
            overrides.insert(js_feature, true);
        }
    }
    for item in &env.exclude {
        if let FeatureOrModule::Feature(feature) = item
            && let Some(js_feature) = map_feature(*feature)
        {
            overrides.insert(js_feature, false);
        }
    }
    (!overrides.is_empty()).then_some(overrides)
}

fn options(case: &SwcCaseConfig, path: &Path) -> JsTransformApiOptions {
    let config = &case.config;
    let default_transform = TransformConfig::default();
    let transform = config.jsc.transform.as_ref().unwrap_or(&default_transform);
    let react = &transform.react;
    let lang = lang(config);
    let jsx = if lang.is_jsx() && react.runtime != Some(Runtime::Preserve) {
        BoolOr::Options(JsxConfig {
            runtime: Some(match react.runtime {
                Some(Runtime::Automatic) => JsxRuntime::Automatic,
                _ => JsxRuntime::Classic,
            }),
            development: react.development,
            source_self: react.development,
            import_source: react.import_source.as_ref().map(ToString::to_string),
            pragma: react.pragma.as_ref().map(ToString::to_string),
            pragma_frag: react.pragma_frag.as_ref().map(ToString::to_string),
            throw_if_namespace: react.throw_if_namespace,
            display_name: Some(true),
            refresh: react.refresh.as_ref().map(|options| {
                BoolOr::Options(JsReactRefreshConfig {
                    refresh_reg: Some(options.refresh_reg.to_string()),
                    refresh_sig: Some(options.refresh_sig.to_string()),
                    emit_full_signatures: Some(options.emit_full_signatures),
                })
            }),
            ..Default::default()
        })
    } else {
        BoolOr::Bool(false)
    };
    let typescript = if lang.is_typescript() {
        BoolOr::Options(JsTypeScriptConfig {
            verbatim_module_syntax: Some(transform.verbatim_module_syntax.into_bool()),
            ..Default::default()
        })
    } else {
        BoolOr::Bool(false)
    };
    let target = if config.env.is_some() {
        case.env_target
            .clone()
            .or_else(|| Some(JsTarget::Queries(Vec::new())))
    } else {
        let es_version = config.jsc.target.unwrap_or_default();
        map_es_version(es_version).map(|v| JsTarget::Query(v.into()))
    };
    let decorators = map_decorators(config).flatten().map(BoolOr::Options);
    let module = map_module(config).flatten();
    let mut js_assumptions = config.jsc.assumptions.map(assumptions);
    if !transform.use_define_for_class_fields.into_bool() {
        js_assumptions
            .get_or_insert_with(Default::default)
            .set_public_class_fields = Some(true);
    }

    JsTransformApiOptions {
        // SWC's snapshots normalize the source file to its basename.
        filename: Some(path.file_name().unwrap().to_string_lossy().into_owned()),
        parser: Some(JsParserConfig {
            source_type: Some(source_type(config).into()),
            lang: Some(lang.into()),
            ..Default::default()
        }),
        transformer: Some(JsTransformerConfig {
            target,
            jsx: Some(jsx),
            typescript: Some(typescript),
            decorators,
            module,
            assumptions: js_assumptions,
            features: feature_overrides(config),
            polyfill: polyfill_options(config),
            define: transform.optimizer.as_ref().and_then(map_define).flatten(),
            ..Default::default()
        }),
        generator: Some(JsGeneratorConfig {
            minify: Some(config.minify.into_bool()),
            ascii_only: Some(matches!(
                config.jsc.output.charset,
                Some(OutputCharset::Ascii)
            )),
            ..Default::default()
        }),
        comments: Some(if config.jsc.preserve_all_comments.into_bool() {
            CommentsOption::All
        } else {
            CommentsOption::None
        }),
        ..Default::default()
    }
}

fn assumptions(options: Assumptions) -> JsAssumptions {
    JsAssumptions {
        constant_super: Some(options.constant_super),
        ignore_function_length: Some(options.ignore_function_length),
        no_document_all: Some(options.no_document_all),
        object_rest_no_symbols: Some(options.object_rest_no_symbols),
        private_fields_as_properties: Some(options.private_fields_as_properties),
        pure_getters: Some(options.pure_getters),
        set_public_class_fields: Some(options.set_public_class_fields),
        set_spread_properties: Some(options.set_spread_properties),
        ..Default::default()
    }
}
