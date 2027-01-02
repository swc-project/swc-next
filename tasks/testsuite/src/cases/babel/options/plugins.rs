use std::collections::BTreeMap;

use serde::{
    Deserialize,
    de::value::{Error, StrDeserializer},
};
use swc_next::js::transformer::{
    JsAmdModuleConfig, JsCommonJsModuleConfig, JsDecoratorConfig, JsDynamicImport, JsFeature,
    JsImportMeta, JsModule, JsModuleConfig, JsModuleInterop, JsModuleType, JsTypeScriptConfig,
    JsUmdModuleConfig, JsxConfig,
};

use super::PluginPresetEntries;

#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyntaxTypeScriptOptions {
    pub dts: bool,
    pub disallow_ambiguous_jsx_like: bool,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct TransformTypeScriptOptions {
    #[serde(flatten)]
    syntax: SyntaxTypeScriptOptions,
    only_remove_type_imports: bool,
    optimize_const_enums: bool,
    jsx_pragma: Option<String>,
    jsx_pragma_frag: Option<String>,
}

impl From<TransformTypeScriptOptions> for JsTypeScriptConfig {
    fn from(options: TransformTypeScriptOptions) -> Self {
        Self {
            verbatim_module_syntax: Some(options.only_remove_type_imports),
            preserve_const_enums: Some(!options.optimize_const_enums),
            jsx_pragma: options.jsx_pragma,
            jsx_pragma_frag: options.jsx_pragma_frag,
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(try_from = "PluginPresetEntries")]
pub struct BabelPlugins {
    pub errors: Vec<String>,
    pub unsupported: Vec<String>,

    // Syntax
    pub syntax_typescript: Option<SyntaxTypeScriptOptions>,
    pub syntax_jsx: bool,

    // TypeScript / JSX
    pub typescript: Option<JsTypeScriptConfig>,
    pub react_jsx: Option<JsxConfig>,
    pub react_jsx_dev: Option<JsxConfig>,
    pub react_display_name: bool,
    pub react_pure_annotations: bool,

    pub features: BTreeMap<JsFeature, bool>,
    pub decorators: Option<JsDecoratorConfig>,
    pub module: Option<JsModule>,
}

// A feature setting is a boolean in the transform API. Reject any additional
// plugin options that cannot be represented by that switch.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoOptions {}

fn feature(name: &str) -> Option<JsFeature> {
    let feature = name.strip_prefix("transform-")?;
    if feature == "private-methods" {
        return Some(JsFeature::ClassProperties);
    }
    JsFeature::deserialize(StrDeserializer::<Error>::new(feature)).ok()
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct ModuleOptions {
    import_interop: Option<JsModuleInterop>,
    no_interop: bool,
}

impl ModuleOptions {
    fn config(&self, name: &str, dynamic: bool) -> Option<JsModule> {
        let interop = if self.no_interop {
            Some(JsModuleInterop::None)
        } else {
            self.import_interop
        };
        let dynamic_import = Some(if dynamic {
            JsDynamicImport::Transform
        } else {
            JsDynamicImport::Preserve
        });
        // Babel leaves `import.meta` intact in CommonJS and AMD output.
        let import_meta = Some(JsImportMeta::Preserve);
        let module = match name {
            "transform-modules-commonjs" => JsModuleConfig::CommonJs(JsCommonJsModuleConfig {
                interop,
                dynamic_import,
                import_meta,
            }),
            "transform-modules-amd" => JsModuleConfig::Amd(JsAmdModuleConfig {
                interop,
                dynamic_import,
                import_meta,
            }),
            "transform-modules-umd" if !dynamic => {
                JsModuleConfig::Umd(JsUmdModuleConfig { interop })
            }
            "transform-modules-systemjs" if interop.is_none() => {
                return Some(JsModuleType::SystemJs.into());
            }
            _ => return None,
        };
        Some(module.into())
    }
}

impl TryFrom<PluginPresetEntries> for BabelPlugins {
    type Error = String;

    fn try_from(entries: PluginPresetEntries) -> Result<Self, Self::Error> {
        let mut plugins = Self::default();
        let dynamic = entries
            .0
            .iter()
            .any(|entry| entry.name() == "transform-dynamic-import");
        for entry in entries.0 {
            match entry.name() {
                "typescript" | "syntax-typescript" => {
                    plugins.syntax_typescript = Some(entry.value::<SyntaxTypeScriptOptions>()?);
                }
                "jsx" | "syntax-jsx" => plugins.syntax_jsx = true,
                "transform-typescript" => match entry.value::<TransformTypeScriptOptions>() {
                    Ok(options) => {
                        plugins.syntax_typescript = Some(options.syntax);
                        plugins.typescript = Some(options.into());
                    }
                    Err(error) => plugins.errors.push(error),
                },
                "transform-react-jsx" => {
                    plugins.react_jsx = entry
                        .value::<JsxConfig>()
                        .map_err(|error| plugins.errors.push(error))
                        .ok();
                }
                // Babel 8 removed the standalone JSX self/source plugins.
                // Metadata stays opt-in through this plugin's `sourceSelf` option.
                "transform-react-jsx-development" => {
                    plugins.react_jsx_dev = entry
                        .value::<JsxConfig>()
                        .map(|mut options| {
                            options.development = Some(true);
                            options
                        })
                        .map_err(|error| plugins.errors.push(error))
                        .ok();
                }
                "transform-react-display-name" => plugins.react_display_name = true,
                "transform-react-pure-annotations" => plugins.react_pure_annotations = true,
                "proposal-decorators" => match entry.value::<JsDecoratorConfig>() {
                    Ok(config) => plugins.decorators = Some(config),
                    Err(error) => plugins.errors.push(error),
                },
                name if name.starts_with("transform-modules-") => {
                    let name = name.to_owned();
                    match entry.value::<ModuleOptions>() {
                        Ok(config) => match config.config(&name, dynamic) {
                            Some(module) => plugins.module = Some(module),
                            None => plugins.unsupported.push(name),
                        },
                        Err(error) => plugins.errors.push(error),
                    }
                }
                "transform-dynamic-import" => {
                    if let Err(error) = entry.value::<NoOptions>() {
                        plugins.errors.push(error);
                    }
                }
                name => {
                    let Some(feature) = feature(name) else {
                        plugins.unsupported.push(name.to_owned());
                        continue;
                    };
                    match entry.value::<NoOptions>() {
                        Ok(_) => {
                            plugins.features.insert(feature, true);
                        }
                        Err(error) => plugins.errors.push(error),
                    }
                }
            }
        }
        if dynamic && plugins.module.is_none() {
            plugins.unsupported.push("transform-dynamic-import".into());
        }
        Ok(plugins)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BabelPlugins, JsDynamicImport, JsFeature, JsModule, JsModuleConfig, JsModuleInterop,
    };

    fn parse(source: &str) -> BabelPlugins {
        serde_json::from_str(source).unwrap()
    }

    #[test]
    fn features() {
        let plugins = parse(r#"["transform-optional-chaining", "transform-object-rest-spread"]"#);
        assert_eq!(
            plugins.features.get(&JsFeature::OptionalChaining),
            Some(&true)
        );
        assert_eq!(
            plugins.features.get(&JsFeature::ObjectRestSpread),
            Some(&true)
        );

        let plugins = parse(r#"["transform-private-methods", "transform-class-properties"]"#);
        assert_eq!(plugins.features.len(), 1);
        assert_eq!(
            plugins.features.get(&JsFeature::ClassProperties),
            Some(&true)
        );

        let plugins = parse(r#"[["transform-optional-chaining", {"loose": true}]]"#);
        assert!(plugins.features.is_empty());
        assert!(!plugins.errors.is_empty());

        let plugins = parse(r#"["transform-classes"]"#);
        assert_eq!(plugins.unsupported, ["transform-classes"]);
    }

    #[test]
    fn modules() {
        let plugins = parse(r#"[["transform-modules-commonjs", {"importInterop":"node"}]]"#);
        let Some(JsModule::Config(JsModuleConfig::CommonJs(options))) = plugins.module else {
            panic!();
        };
        assert_eq!(options.interop, Some(JsModuleInterop::Node));
        assert_eq!(options.dynamic_import, Some(JsDynamicImport::Preserve));

        let first = parse(r#"["transform-dynamic-import", "transform-modules-amd"]"#);
        let last = parse(r#"["transform-modules-amd", "transform-dynamic-import"]"#);
        assert_eq!(first.module, last.module);
        let Some(JsModule::Config(JsModuleConfig::Amd(options))) = first.module else {
            panic!();
        };
        assert_eq!(options.dynamic_import, Some(JsDynamicImport::Transform));

        let plugins = parse(r#"["transform-dynamic-import"]"#);
        assert!(!plugins.unsupported.is_empty());
    }

    #[test]
    fn removed_react_options() {
        let plugins = parse(r#"[["transform-react-jsx", {"useSpread": false}]]"#);
        assert_eq!(plugins.errors.len(), 1);
        assert!(plugins.react_jsx.is_none());

        let plugins = parse(r#"[["transform-react-jsx", {"useSpread": true}]]"#);
        assert_eq!(plugins.errors.len(), 1);
        assert!(plugins.react_jsx.is_none());

        let plugins = parse(r#"[["transform-react-jsx-development", {"useBuiltIns": false}]]"#);
        assert_eq!(plugins.errors.len(), 1);
        assert!(plugins.react_jsx_dev.is_none());

        let plugins = parse(r#"[["transform-react-jsx-development", {"useBuiltIns": true}]]"#);
        assert_eq!(plugins.errors.len(), 1);
        assert!(plugins.react_jsx_dev.is_none());
    }

    #[test]
    fn removed_react_plugins() {
        let plugins = parse(r#"["transform-react-jsx-self"]"#);
        assert_eq!(plugins.unsupported, ["transform-react-jsx-self"]);

        let plugins = parse(r#"["transform-react-jsx-source"]"#);
        assert_eq!(plugins.unsupported, ["transform-react-jsx-source"]);
    }

    #[test]
    fn development_metadata() {
        let plugins = parse(r#"["transform-react-jsx-development"]"#);
        let options = plugins.react_jsx_dev.unwrap();
        assert_eq!(options.development, Some(true));
        assert!(options.source_self.is_none());

        let plugins = parse(r#"[["transform-react-jsx-development", {"sourceSelf": true}]]"#);
        let options = plugins.react_jsx_dev.unwrap();
        assert_eq!(options.development, Some(true));
        assert_eq!(options.source_self, Some(true));
    }
}
