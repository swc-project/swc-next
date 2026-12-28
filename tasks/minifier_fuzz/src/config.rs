//! Minifier configurations in the format of the minifier fixture
//! `options.json` files (`JsMinifierConfig` in the `minify` key).
//!
//! The fuzzer never enables options that change the observable behavior by
//! design: `dropConsole` removes the output that the oracle compares,
//! `pureFuncs` and `define` change the program, and property mangling
//! requires programs that never compute property names.

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use swc_next::js::minifier::JsMinifierConfig;
use swc_next_ecma_ast::SourceType;
use swc_next_ecma_minifier::MinifierOptions;

use crate::rng::Rng;

/// A boolean option and its value that optimizes less.
pub struct Flag {
    pub key: &'static str,
    pub default: bool,
    pub conservative: bool,
}

const fn flag(key: &'static str, default: bool, conservative: bool) -> Flag {
    Flag {
        key,
        default,
        conservative,
    }
}

/// Compression options that the fuzzer varies, with the defaults of
/// `CompressOptions`.
pub const COMPRESS_FLAGS: &[Flag] = &[
    flag("arrows", true, false),
    flag("blocks", true, false),
    flag("booleans", true, false),
    flag("collapseVars", true, false),
    flag("comparisons", true, false),
    flag("conditionals", true, false),
    flag("constToLet", true, false),
    flag("deadCode", true, false),
    flag("directives", true, false),
    flag("evaluate", true, false),
    flag("hoistFuns", true, false),
    flag("hoistVars", false, false),
    flag("ifReturn", true, false),
    flag("iifeParams", true, false),
    flag("inline", true, false),
    flag("joinVars", true, false),
    flag("keepFargs", true, true),
    flag("loops", true, false),
    flag("negateIife", true, false),
    flag("pristineGlobals", true, false),
    flag("properties", true, false),
    flag("reduceFuncs", true, false),
    flag("reduceVars", true, false),
    flag("sequences", true, false),
    flag("sideEffects", true, false),
    flag("typeofs", true, false),
    flag("unused", true, false),
];

/// Top-level minifier boolean options that the fuzzer varies.
pub const MINIFIER_FLAGS: &[Flag] = &[
    flag("keepClassNames", false, true),
    flag("keepFnNames", false, true),
    flag("topLevel", false, false),
];

const TARGETS: &[&str] = &["es5", "es2015", "es2017", "es2020", "es2022", "esnext"];

/// Converts the `minify` value of a fixture `options.json` file.
pub fn minifier_options(minify: &Value) -> Result<MinifierOptions> {
    let config: JsMinifierConfig =
        serde_json::from_value(minify.clone()).context("invalid minifier configuration")?;
    config
        .try_into()
        .map_err(|errors| anyhow::anyhow!("invalid minifier configuration: {errors:?}"))
}

/// The content of a fixture `options.json` file.
pub fn fixture_options(source_type: SourceType, minify: &Value) -> Value {
    let source_type = match source_type {
        SourceType::Module => "module",
        _ => "script",
    };
    let mut options = json!({ "source_type": source_type });
    if minify.as_object().is_none_or(|map| !map.is_empty()) {
        options["minify"] = minify.clone();
    }
    options
}

/// Configurations to test each program with: the defaults, a configuration
/// that also optimizes top-level bindings, and two random configurations.
pub fn configs_for_program(rng: &mut Rng) -> Vec<Value> {
    vec![
        json!({}),
        json!({ "topLevel": true }),
        random_config(rng),
        random_config(rng),
    ]
}

fn random_config(rng: &mut Rng) -> Value {
    let mut config = Map::new();
    if rng.chance(30) {
        config.insert("target".into(), json!(*rng.pick(TARGETS)));
    }
    for flag in MINIFIER_FLAGS {
        if rng.chance(30) {
            config.insert(flag.key.into(), json!(rng.chance(50)));
        }
    }
    let compress_off = rng.chance(5);
    if compress_off {
        config.insert("compress".into(), json!(false));
    } else {
        let mut compress = Map::new();
        for flag in COMPRESS_FLAGS {
            if rng.chance(25) {
                compress.insert(flag.key.into(), json!(rng.chance(50)));
            }
        }
        config.insert("compress".into(), Value::Object(compress));
    }
    if !compress_off && rng.chance(20) {
        config.insert("mangle".into(), json!(false));
    }
    Value::Object(config)
}

/// A configuration with every varied option set explicitly, so that each
/// option can be switched without depending on defaults.
#[derive(Clone)]
pub struct Explicit {
    pub target: Option<Value>,
    pub shared: Vec<bool>,
    /// `None` when compression is disabled.
    pub compress: Option<Vec<bool>>,
    /// `false` when mangling is disabled.
    pub mangle: bool,
}

impl Explicit {
    pub fn from_config(minify: &Value) -> Self {
        let shared = MINIFIER_FLAGS
            .iter()
            .map(|flag| {
                minify
                    .get(flag.key)
                    .and_then(Value::as_bool)
                    .unwrap_or(flag.default)
            })
            .collect();
        let compress = match minify.get("compress") {
            Some(Value::Bool(false)) => None,
            value => Some(
                COMPRESS_FLAGS
                    .iter()
                    .map(|flag| {
                        value
                            .and_then(|value| value.get(flag.key))
                            .and_then(Value::as_bool)
                            .unwrap_or(flag.default)
                    })
                    .collect(),
            ),
        };
        let mangle = !matches!(minify.get("mangle"), Some(Value::Bool(false)));
        Self {
            target: minify.get("target").cloned(),
            shared,
            compress,
            mangle,
        }
    }

    /// The shortest configuration with the same effect: only values that
    /// differ from the defaults.
    pub fn to_config(&self) -> Value {
        let mut config = Map::new();
        if let Some(target) = &self.target {
            config.insert("target".into(), target.clone());
        }
        for (flag, value) in MINIFIER_FLAGS.iter().zip(&self.shared) {
            if flag.default != *value {
                config.insert(flag.key.to_owned(), json!(value));
            }
        }
        match &self.compress {
            None => {
                config.insert("compress".into(), json!(false));
            }
            Some(values) => {
                let map: Map<String, Value> = COMPRESS_FLAGS
                    .iter()
                    .zip(values)
                    .filter(|(flag, value)| flag.default != **value)
                    .map(|(flag, value)| (flag.key.to_owned(), json!(value)))
                    .collect();
                if !map.is_empty() {
                    config.insert("compress".into(), Value::Object(map));
                }
            }
        }
        if !self.mangle {
            config.insert("mangle".into(), json!(false));
        }
        Value::Object(config)
    }

    /// Options that optimize, for a configuration after minimization. These
    /// are the options that the failure needs.
    pub fn active(&self) -> Vec<String> {
        let mut active = Vec::new();
        for (flag, value) in MINIFIER_FLAGS.iter().zip(&self.shared) {
            if *value != flag.conservative {
                active.push(flag.key.to_owned());
            }
        }
        if let Some(values) = &self.compress {
            for (flag, value) in COMPRESS_FLAGS.iter().zip(values) {
                if *value != flag.conservative {
                    active.push(flag.key.to_owned());
                }
            }
        }
        if self.mangle {
            active.push("mangle".to_owned());
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Explicit, minifier_options};

    #[test]
    fn explicit_round_trip() {
        let config = json!({ "compress": { "inline": false, "hoistVars": true }, "mangle": false });
        let explicit = Explicit::from_config(&config);
        assert_eq!(explicit.to_config(), config);
        assert!(minifier_options(&explicit.to_config()).is_ok());

        assert_eq!(Explicit::from_config(&json!({})).to_config(), json!({}));
    }
}
