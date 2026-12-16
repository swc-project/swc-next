//! JavaScript and TypeScript APIs.

#[cfg(all(feature = "bridge", feature = "js_parser"))]
use swc_next_bridge::bridge;

#[cfg(all(feature = "bridge", feature = "js_parser", not(target_family = "wasm")))]
use swc_next_bridge::napi;

/// Comment policy.
#[cfg_attr(
    all(feature = "bridge", feature = "js_parser"),
    bridge(string_enum = "lowercase", js_name = "CommentMode")
)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommentsOption {
    /// Keep all comments.
    All,
    // Some,
    /// Remove all comments.
    None,
    // Options(CommentsOptions),
}

#[cfg(feature = "js_generator")]
pub mod generator;
#[cfg(feature = "js_minifier")]
pub mod minifier;
#[cfg(feature = "js_parser")]
pub mod parser;
#[cfg(any(
    feature = "js_minifier",
    feature = "js_transformer_v1",
    feature = "js_transformer_v2"
))]
mod source_map;
#[cfg(feature = "js_transformer")]
pub mod transformer;
#[cfg(feature = "wasm_plugin")]
cfg_select! {
    all(not(target_family = "wasm"), target_endian = "little") => {
        pub mod wasm_plugin;
    }
    _ => {
        compile_error!("`wasm_plugin` requires a non-wasm little-endian target");
    }
}

/// Options for transforming JavaScript and TypeScript source.
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Debug, Default)]
pub struct JsTransformApiOptions {
    /// Used to infer the language and source type, and for diagnostics and source maps.
    pub filename: Option<String>,
    /// Source map generation.
    ///
    /// @default false
    pub source_map: Option<bool>,
    /// Source Map v3 JSON of the input source, for example from an earlier
    /// compilation step. Index maps with `sections` are supported.
    ///
    /// When `source_map` is enabled, the output map is composed with this map
    /// and points to its original sources. Output positions without a mapping
    /// in this map stay unmapped. An invalid map produces a warning diagnostic
    /// and a map to the input source.
    pub input_source_map: Option<String>,
    // Override the shared target for all JavaScript stages.
    // pub target: Option<Target>,
    /// Comment policy.
    pub comments: Option<CommentsOption>,
    /// Parser configuration.
    #[cfg(feature = "js_parser")]
    pub parser: Option<parser::JsParserConfig>,
    /// Transformer configuration.
    #[cfg(feature = "js_transformer")]
    pub transformer: Option<transformer::JsTransformerConfig>,
    /// Generator configuration.
    #[cfg(feature = "js_generator")]
    pub generator: Option<generator::JsGeneratorConfig>,
}

/// Options for minifying JavaScript source.
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Debug, Default)]
pub struct JsMinifyApiOptions {
    /// Source filename used for source maps.
    pub filename: Option<String>,
    /// Source map generation.
    ///
    /// @default false
    pub source_map: Option<bool>,
    /// Source Map v3 JSON of the input source, for example from an earlier
    /// compilation step. Index maps with `sections` are supported.
    ///
    /// When `source_map` is enabled, the output map is composed with this map
    /// and points to its original sources. Output positions without a mapping
    /// in this map stay unmapped. An invalid map produces a warning diagnostic
    /// and a map to the input source.
    pub input_source_map: Option<String>,
    /// Newest syntax compression can introduce. Defaults to ES2019.
    #[cfg(feature = "js_minifier")]
    pub target: Option<minifier::JsMinifyTarget>,
    /// Comment policy.
    pub comments: Option<CommentsOption>,
    /// Minifier configuration.
    #[cfg(feature = "js_minifier")]
    pub minifier: Option<minifier::JsMinifierConfig>,
    /// Generator configuration.
    #[cfg(feature = "js_generator")]
    pub generator: Option<generator::JsGeneratorConfig>,
}

// Draft-only shared types reachable from JsTransformApiOptions. These declarations remain
// commented out until their policies are implemented.
// pub enum Target {
//     EsVersion(EsVersion),
//     Browserslist(Vec<String>),
//     Engines(BTreeMap<Engine, String>),
// }
//
// pub enum EsVersion {
//     Es5,
//     Es2015,
//     Es2016,
//     Es2017,
//     Es2018,
//     Es2019,
//     Es2020,
//     Es2021,
//     Es2022,
//     Es2023,
//     Es2024,
//     Es2025,
//     EsNext,
// }
//
// pub enum Engine {
//     Chrome,
//     Edge,
//     Firefox,
//     Safari,
//     Ios,
//     Opera,
//     Samsung,
//     Node,
//     Deno,
//     Bun,
// }

// pub struct CommentsOptions {
//     pub other: Option<OtherComments>,
//     pub legal: Option<LegalComments>,
//     pub annotations: Option<bool>, // JavaScript annotations; defaults to true.
//     pub keep: Option<Vec<String>>, // Regular-expression patterns.
// }
//
// pub enum OtherComments {
//     All,
//     None,
// }
//
// pub enum LegalComments {
//     Inline,
//     Eof,
//     External,
//     None,
// }

#[cfg(feature = "js_generator")]
pub use swc_next_ecma_codegen::SourceMap;

/// Source processing output.
#[cfg(feature = "js_generator")]
#[derive(Debug, Default)]
pub struct JsOutput {
    pub code: String,
    /// Source map data. `None` when source maps are disabled.
    ///
    /// When `sources_content` is `None`, `map.to_json_string(Some(source))`
    /// serializes the map with the processed source as its content. A map
    /// composed with an input source map has other sources, so serialize it
    /// with `to_json_string(None)` and add `sources_content` as
    /// `sourcesContent` and `ignore_list` as `ignoreList`.
    pub map: Option<SourceMap>,
    /// Contents of `map.sources` when `map` is composed with an input source
    /// map. `None` when `map` points to the processed source, whose content is
    /// that source.
    pub sources_content: Option<Vec<Option<String>>>,
    /// Indexes in `map.sources` of the sources that debuggers should ignore,
    /// from the `ignoreList` of an input source map, or from its deprecated
    /// `x_google_ignoreList` when it has no `ignoreList`.
    pub ignore_list: Vec<u32>,
    /// Legal comments when `comments.legal` is `"external"`.
    pub legal_comments: Option<Vec<String>>,
    /// Diagnostics.
    pub diagnostics: Vec<swc_next_ecma_ast::Diagnostic>,
}

#[cfg(all(feature = "bridge", feature = "js_parser"))]
pub mod bridge {
    //! Shared JavaScript bridge types.

    use swc_next_bridge::bridge;
    #[cfg(not(target_family = "wasm"))]
    use swc_next_bridge::napi;

    #[cfg(feature = "js_generator")]
    mod output;
    #[cfg(any(feature = "js_minifier", feature = "js_transformer_v1"))]
    pub(crate) mod reader;

    #[cfg(feature = "js_generator")]
    pub use output::*;

    #[bridge(object)]
    pub struct DiagnosticLabel {
        pub message: String,
        /// UTF-16 offset in the original source.
        pub start: u32,
        /// UTF-16 offset in the original source.
        pub end: u32,
    }

    #[bridge(object)]
    pub struct Diagnostic {
        #[bridge(ts_type = "\"error\" | \"warning\" | \"hint\" | \"info\"")]
        pub severity: String,
        pub message: String,
        /// UTF-16 offset in the original source.
        pub start: u32,
        /// UTF-16 offset in the original source.
        pub end: u32,
        pub help: Option<String>,
        pub labels: Vec<DiagnosticLabel>,
    }
}
