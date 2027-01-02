use std::collections::BTreeMap;

use clap::ValueEnum;
use swc_next::{
    BoolOr,
    js::{
        JsMinifyApiOptions, JsOutput, JsTransformApiOptions,
        minifier::{JsMinifierConfig, minify_js},
        transformer::{
            JsAssumptions, JsFeature, JsTarget, JsTransformerConfig, checks::transform_js_v2,
            transform_js_v1,
        },
    },
};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Diagnostic, Severity, SourceType};
use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_formatter::js::{self, FormatOptions};
use swc_next_formatter_js::{ArrowParentheses, Semicolons};

use crate::cases::ecma_exec::{ClassFields, Variant};

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Codegen,
    #[value(alias = "transform-v1")]
    Transform,
    TransformV2,
    Minify,
    Format,
}

impl Stage {
    pub const ALL: [Self; 5] = [
        Self::Codegen,
        Self::Transform,
        Self::TransformV2,
        Self::Minify,
        Self::Format,
    ];

    pub fn is_transform(&self) -> bool {
        matches!(self, Self::Transform | Self::TransformV2)
    }

    pub fn runner_name(self) -> &'static str {
        match self {
            Self::Codegen => "codegen",
            Self::Transform => "transform_v1",
            Self::TransformV2 => "transform_v2",
            Self::Minify => "minifier",
            Self::Format => "formatter",
        }
    }
}

type TransformFn = fn(&str, JsTransformApiOptions) -> Result<JsOutput, String>;

pub(super) enum Pipeline<'a> {
    Codegen {
        compact: bool,
    },
    Transform {
        name: &'static str,
        transform: TransformFn,
        target: &'a str,
        fields: Option<ClassFields>,
    },
    Minify {
        compress: bool,
        mangle: bool,
    },
    Format {
        name: &'static str,
        options: FormatOptions,
    },
}

/// Provenance describes where a bug was reported. Every selected stage
/// still checks every fixture, including bugs first seen in a parser.
pub(super) fn pipelines<'a>(
    stage: Stage,
    targets: &'a [String],
    variants: &[Variant],
) -> Vec<Pipeline<'a>> {
    match stage {
        Stage::Codegen => vec![
            Pipeline::Codegen { compact: false },
            Pipeline::Codegen { compact: true },
        ],
        Stage::Transform => transforms(
            "transform",
            |source, options| Ok(transform_js_v1(source, options)),
            targets,
            variants,
        ),
        Stage::TransformV2 => transforms("transform-v2", transform_js_v2, targets, variants),
        Stage::Minify => vec![
            Pipeline::Minify {
                compress: true,
                mangle: true,
            },
            Pipeline::Minify {
                compress: true,
                mangle: false,
            },
            Pipeline::Minify {
                compress: false,
                mangle: true,
            },
        ],
        Stage::Format => {
            let options = FormatOptions::prettier();
            vec![
                Pipeline::Format {
                    name: "format",
                    options,
                },
                Pipeline::Format {
                    name: "format/no-semi",
                    options: FormatOptions {
                        semicolons: Semicolons::AsNeeded,
                        ..options
                    },
                },
                Pipeline::Format {
                    name: "format/arrow-parens-as-needed",
                    options: FormatOptions {
                        arrow_parentheses: ArrowParentheses::AsNeeded,
                        ..options
                    },
                },
            ]
        }
    }
}

fn transforms<'a>(
    name: &'static str,
    transform: TransformFn,
    targets: &'a [String],
    variants: &[Variant],
) -> Vec<Pipeline<'a>> {
    let mut checks = Vec::with_capacity(targets.len() * (1 + variants.len()));
    for target in targets {
        let check = |fields| Pipeline::Transform {
            name,
            transform,
            target,
            fields,
        };
        checks.push(check(None));
        for variant in variants {
            checks.push(check(Some(variant.class_fields)));
        }
    }
    checks
}

impl Pipeline<'_> {
    pub fn name(&self) -> String {
        match self {
            Self::Codegen { compact: false } => "codegen".into(),
            Self::Codegen { compact: true } => "codegen/compact".into(),
            Self::Transform {
                name,
                target,
                fields,
                ..
            } => {
                let suffix = match fields {
                    None => "",
                    Some(ClassFields::Define) => "/define",
                    Some(ClassFields::Assign) => "/assign",
                };
                format!("{name}/{target}{suffix}")
            }
            Self::Minify {
                compress: true,
                mangle: true,
            } => "minify".into(),
            Self::Minify { compress: true, .. } => "minify/compress".into(),
            Self::Minify { .. } => "minify/mangle".into(),
            Self::Format { name, .. } => (*name).into(),
        }
    }

    pub fn emit(&self, filename: &str, source: &str) -> Result<String, String> {
        let parser = ParserOptions {
            source_type: SourceType::from_path(filename),
            ..Default::default()
        };
        match *self {
            Self::Codegen { compact } => {
                let allocator = Allocator::default();
                let parsed = Parser::init(&allocator, source, parser, NoTokenParserConfig).parse();
                check(&parsed.diagnostics)?;
                Ok(generate(
                    &parsed.ast,
                    GeneratorOptions {
                        minify: compact,
                        ..Default::default()
                    },
                )
                .code)
            }
            Self::Transform {
                transform,
                target,
                fields,
                ..
            } => {
                let mut config = JsTransformerConfig {
                    target: Some(JsTarget::Query(target.into())),
                    ..Default::default()
                };
                if let Some(fields) = fields {
                    config.features = Some(BTreeMap::from([(JsFeature::ClassProperties, true)]));
                    config.assumptions = Some(JsAssumptions {
                        set_public_class_fields: Some(fields == ClassFields::Assign),
                        ..Default::default()
                    });
                }
                output(transform(
                    source,
                    JsTransformApiOptions {
                        filename: Some(filename.into()),
                        transformer: Some(config),
                        ..Default::default()
                    },
                )?)
            }
            Self::Minify { compress, mangle } => {
                let config = JsMinifierConfig {
                    compress: Some(BoolOr::Bool(compress)),
                    mangle: Some(BoolOr::Bool(mangle)),
                    ..Default::default()
                };
                output(minify_js(
                    source,
                    JsMinifyApiOptions {
                        filename: Some(filename.into()),
                        minifier: Some(config),
                        ..Default::default()
                    },
                ))
            }
            Self::Format { options, .. } => {
                js::format(source, parser, options).map_err(|error| error.to_string())
            }
        }
    }
}

fn check(diagnostics: &[Diagnostic]) -> Result<(), String> {
    if let Some(error) = diagnostics.iter().find(|d| d.severity == Severity::Error) {
        return Err(format!(
            "{} at {}..{}",
            error.message, error.span.start, error.span.end
        ));
    }
    Ok(())
}

fn output(result: JsOutput) -> Result<String, String> {
    check(&result.diagnostics)?;
    Ok(result.code)
}
