//! Format JavaScript, JSX, TypeScript and TSX from source or a program AST.
//!
//! [`format()`] configures the parser to retain annotations. Use [`format_ast`]
//! when the program already satisfies its source and comment requirements.
//! [`FormatOptions::prettier`] selects Prettier-style layout defaults.

mod range;

pub use range::{
    FormatEdit, FormatRangeError, format_ast_range, format_ast_range_with_dispatcher, format_range,
    format_range_with_dispatcher,
};

use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_parser::Options as ParserOptions;
use swc_next_formatter_host::{EmbeddedDispatcher, EmbeddedOptions, FormatSession};
use swc_next_formatter_js::{self as formatter, EcmaDocumentProducer, InvalidIndentWidth};

pub use swc_next_formatter_js::{FormatError, FormatErrorKind, FormatOptions};

use crate::{BuiltinFormatters, IndentStyle, LineEnding, PrintConfig, print_source_document};

// The resolved script options are shared by JS templates and by hosts
// that embed JS alongside other languages. Layout stays with the session.
impl From<FormatOptions> for BuiltinFormatters {
    fn from(options: FormatOptions) -> Self {
        Self::from(formatter::SyntaxOptions::from(options))
    }
}

impl From<formatter::SyntaxOptions> for BuiltinFormatters {
    fn from(options: formatter::SyntaxOptions) -> Self {
        Self {
            js: options,
            css: crate::css::SyntaxOptions {
                single_quote: options.quote_style == formatter::QuoteStyle::Single,
                trailing_commas: options.trailing_commas != formatter::TrailingCommas::None,
                ..Default::default()
            },
            graphql: crate::graphql::SyntaxOptions {
                bracket_spacing: options.bracket_spacing,
            },
            json: crate::json::SyntaxOptions {
                bracket_spacing: options.bracket_spacing,
                preserve_object_breaks: options.object_wrap == formatter::ObjectWrap::Preserve,
                trailing_commas: options.trailing_commas != formatter::TrailingCommas::None,
                ..Default::default()
            },
            toml: Default::default(),
            yaml: crate::yaml::SyntaxOptions {
                bracket_spacing: options.bracket_spacing,
                single_quote: options.quote_style == formatter::QuoteStyle::Single,
                trailing_commas: options.trailing_commas != formatter::TrailingCommas::None,
                ..Default::default()
            },
            markdown: crate::markdown::SyntaxOptions {
                single_quote: options.quote_style == formatter::QuoteStyle::Single,
                ..Default::default()
            },
            markup: crate::markup::SyntaxOptions {
                jsx_single_quote: options.jsx_quote_style == formatter::QuoteStyle::Single,
                bracket_same_line: options.bracket_same_line,
                single_attribute_per_line: options.single_attribute_per_line,
                ..Default::default()
            },
        }
    }
}

/// Parse and format source text.
///
/// Comment collection and parenthesis preservation are always enabled because
/// the formatter needs both to preserve annotation boundaries.
pub fn format(
    source: &str,
    parser_options: ParserOptions,
    options: FormatOptions,
) -> Result<String, FormatError> {
    format_with_dispatcher(
        source,
        parser_options,
        options,
        &BuiltinFormatters::from(options),
        EmbeddedOptions::default(),
    )
}

/// Let a custom host format embedded templates. The guest supplies the
/// layout between interpolations. JavaScript formats each expression and
/// uses the ordinary template layout if the host declines the request.
pub fn format_with_dispatcher(
    source: &str,
    parser_options: ParserOptions,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
    embedded: EmbeddedOptions,
) -> Result<String, FormatError> {
    let session = FormatSession::new(options.into());
    let producer = EcmaDocumentProducer::new(parser_options);
    let context = session.context_with_dispatcher(dispatcher, embedded);
    let writer = producer.write(context, source, options.into())?;
    Ok(writer.with_doc(|doc| print_source_document(source, doc, session.print_options())))
}

/// Format an already parsed program AST.
///
/// The AST must have a program root, as produced by
/// [`swc_next_ecma_parser::Parser::parse`]. Expression and statement fragment roots
/// are not supported.
///
/// Keep the original source and all comments. Parse with
/// [`swc_next_ecma_parser::CommentMode::Flat`] and `preserve_parens: true`.
/// The formatter trusts this input. Missing comments or parentheses can
/// remove an annotation or change its target.
///
/// # Panics
///
/// Panics if the AST has no root or its root is not a program.
pub fn format_ast(ast: &AstCtx<'_>, options: FormatOptions) -> Result<String, FormatError> {
    format_ast_with_dispatcher(
        ast,
        options,
        &BuiltinFormatters::from(options),
        EmbeddedOptions::default(),
    )
}

/// Format an existing JS/TS program under the same host policy as [`format_with_dispatcher`].
pub fn format_ast_with_dispatcher(
    ast: &AstCtx<'_>,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
    embedded: EmbeddedOptions,
) -> Result<String, FormatError> {
    let session = FormatSession::new(options.into());
    let context = session.context_with_dispatcher(dispatcher, embedded);
    let writer = formatter::ast_to_writer(ast, context, options.into())?;
    Ok(writer.with_doc(|doc| print_source_document(ast.source(), doc, session.print_options())))
}

/// JavaScript and TypeScript formatting options.
///
/// JSON uses SWC option names and rejects unknown fields. Conversion validates
/// indentation widths before constructing the formatter's native options.
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsFormatterConfig {
    /// Maximum line width.
    ///
    /// @default 120
    pub line_width: Option<u16>,
    /// Indentation style.
    ///
    /// @default "tab"
    pub indent_style: Option<IndentStyle>,
    /// Indentation width in the inclusive range `0..=64`.
    ///
    /// @default 2
    pub indent_width: Option<u8>,
    /// Output line ending.
    ///
    /// @default "lf"
    pub line_ending: Option<LineEnding>,
    /// Semicolon policy.
    ///
    /// @default "always"
    pub semicolons: Option<JsSemicolons>,
    /// JavaScript string quote style.
    ///
    /// @default "double"
    pub quote_style: Option<JsQuoteStyle>,
    /// JSX attribute quote style.
    ///
    /// @default "double"
    pub jsx_quote_style: Option<JsQuoteStyle>,
    /// Object property quoting policy.
    ///
    /// @default "as-needed"
    pub quote_properties: Option<JsQuoteProperties>,
    /// Trailing comma policy.
    ///
    /// @default "all"
    pub trailing_commas: Option<JsTrailingCommas>,
    /// Arrow function parameter parentheses.
    ///
    /// @default "always"
    pub arrow_parentheses: Option<JsArrowParentheses>,
    /// Spaces inside object literal braces.
    ///
    /// @default true
    pub bracket_spacing: Option<bool>,
    /// Place a multiline JSX opening tag's closing bracket on the last attribute line.
    ///
    /// @default false
    pub bracket_same_line: Option<bool>,
    /// Put each JSX attribute on its own line when an element has multiple attributes.
    ///
    /// @default false
    pub single_attribute_per_line: Option<bool>,
    /// Preserve the source newline after an opening object brace, or collapse when it fits.
    ///
    /// @default "preserve"
    pub object_wrap: Option<JsObjectWrap>,
    /// Position a binary or intersection operator at the start or end of a wrapped line.
    ///
    /// @default "end"
    pub experimental_operator_position: Option<JsOperatorPosition>,
    /// Use experimental ternary layout for conditional expressions and types.
    ///
    /// @default false
    pub experimental_ternaries: Option<bool>,
}

impl TryFrom<JsFormatterConfig> for FormatOptions {
    type Error = InvalidIndentWidth;

    fn try_from(options: JsFormatterConfig) -> Result<Self, Self::Error> {
        let layout = PrintConfig {
            line_width: options.line_width,
            indent_style: options.indent_style,
            indent_width: options.indent_width,
            line_ending: options.line_ending,
        }
        .resolve(Self::default().into())?;
        Ok(Self::from_parts(
            layout,
            options.syntax(layout.indent_width),
        ))
    }
}

impl JsFormatterConfig {
    fn syntax(self, indent_width: formatter::IndentWidth) -> formatter::SyntaxOptions {
        let defaults = formatter::SyntaxOptions::default();
        formatter::SyntaxOptions {
            indent_width,
            semicolons: self
                .semicolons
                .map(Into::into)
                .unwrap_or(defaults.semicolons),
            quote_style: self
                .quote_style
                .map(Into::into)
                .unwrap_or(defaults.quote_style),
            jsx_quote_style: self
                .jsx_quote_style
                .map(Into::into)
                .unwrap_or(defaults.jsx_quote_style),
            quote_properties: self
                .quote_properties
                .map(Into::into)
                .unwrap_or(defaults.quote_properties),
            trailing_commas: self
                .trailing_commas
                .map(Into::into)
                .unwrap_or(defaults.trailing_commas),
            arrow_parentheses: self
                .arrow_parentheses
                .map(Into::into)
                .unwrap_or(defaults.arrow_parentheses),
            bracket_spacing: self.bracket_spacing.unwrap_or(defaults.bracket_spacing),
            bracket_same_line: self.bracket_same_line.unwrap_or(defaults.bracket_same_line),
            single_attribute_per_line: self
                .single_attribute_per_line
                .unwrap_or(defaults.single_attribute_per_line),
            object_wrap: self
                .object_wrap
                .map(Into::into)
                .unwrap_or(defaults.object_wrap),
            experimental_operator_position: self
                .experimental_operator_position
                .map(Into::into)
                .unwrap_or(defaults.experimental_operator_position),
            experimental_ternaries: self
                .experimental_ternaries
                .unwrap_or(defaults.experimental_ternaries),
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsSemicolons {
    Always,
    AsNeeded,
}

impl From<JsSemicolons> for formatter::Semicolons {
    fn from(value: JsSemicolons) -> Self {
        match value {
            JsSemicolons::Always => Self::Always,
            JsSemicolons::AsNeeded => Self::AsNeeded,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsQuoteStyle {
    Double,
    Single,
}

impl From<JsQuoteStyle> for formatter::QuoteStyle {
    fn from(value: JsQuoteStyle) -> Self {
        match value {
            JsQuoteStyle::Double => Self::Double,
            JsQuoteStyle::Single => Self::Single,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsQuoteProperties {
    AsNeeded,
    Consistent,
    Preserve,
}

impl From<JsQuoteProperties> for formatter::QuoteProperties {
    fn from(value: JsQuoteProperties) -> Self {
        match value {
            JsQuoteProperties::AsNeeded => Self::AsNeeded,
            JsQuoteProperties::Consistent => Self::Consistent,
            JsQuoteProperties::Preserve => Self::Preserve,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsTrailingCommas {
    All,
    Es5,
    None,
}

impl From<JsTrailingCommas> for formatter::TrailingCommas {
    fn from(value: JsTrailingCommas) -> Self {
        match value {
            JsTrailingCommas::All => Self::All,
            JsTrailingCommas::Es5 => Self::Es5,
            JsTrailingCommas::None => Self::None,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsArrowParentheses {
    Always,
    AsNeeded,
}

impl From<JsArrowParentheses> for formatter::ArrowParentheses {
    fn from(value: JsArrowParentheses) -> Self {
        match value {
            JsArrowParentheses::Always => Self::Always,
            JsArrowParentheses::AsNeeded => Self::AsNeeded,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsObjectWrap {
    Preserve,
    Collapse,
}

impl From<JsObjectWrap> for formatter::ObjectWrap {
    fn from(value: JsObjectWrap) -> Self {
        match value {
            JsObjectWrap::Preserve => Self::Preserve,
            JsObjectWrap::Collapse => Self::Collapse,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsOperatorPosition {
    End,
    Start,
}

impl From<JsOperatorPosition> for formatter::OperatorPosition {
    fn from(value: JsOperatorPosition) -> Self {
        match value {
            JsOperatorPosition::End => Self::End,
            JsOperatorPosition::Start => Self::Start,
        }
    }
}

/// Internal document transport for JavaScript and TypeScript bindings.
#[cfg(feature = "bridge")]
pub mod bridge {
    use std::range::Range;

    use swc_next_bridge::{BridgeDecodeOptional, bridge};
    use swc_next_ecma_ast::Severity;
    use swc_next_ecma_parser::Options as ParserOptions;
    use swc_next_formatter_core::{LineEnding, PrintOptions, Writer};
    use swc_next_formatter_host::{FormatSession, InputOrigin, TemplateRequest};
    use swc_next_formatter_js::{
        EcmaDocumentProducer, FormatError, FormatErrorKind, FormatRangeError, SyntaxOptions,
    };

    use super::{
        JsArrowParentheses, JsFormatterConfig, JsObjectWrap, JsOperatorPosition, JsQuoteProperties,
        JsQuoteStyle, JsSemicolons, JsTrailingCommas,
    };
    use crate::bridge::{decode_layout, field, utf8_range, utf16_range_record};

    pub use crate::bridge::FormatDocOutput;
    pub use swc_next_formatter_js::TemplateCallLayout;

    /// Inputs for an unprinted JS document. The target line ending matters for
    /// preserving literal newlines inside JSX attributes.
    #[derive(Clone, Copy, Debug)]
    pub struct JsDocOptions {
        pub syntax: SyntaxOptions,
        pub line_ending: LineEnding,
    }

    impl Default for JsDocOptions {
        fn default() -> Self {
            Self {
                syntax: SyntaxOptions::default(),
                line_ending: LineEnding::Lf,
            }
        }
    }

    /// Parse source and produce a document or a source diagnostic.
    pub fn format_doc(
        source: String,
        parser: Option<ParserOptions>,
        options: Option<JsDocOptions>,
    ) -> Result<FormatDocOutput, String> {
        format_plugin_doc(source, parser, options, false, InputOrigin::Unspecified)
    }

    /// Produce a plugin document, optionally exposing embedded templates to its host.
    pub fn format_plugin_doc(
        source: String,
        parser: Option<ParserOptions>,
        options: Option<JsDocOptions>,
        include_embeds: bool,
        input_origin: InputOrigin,
    ) -> Result<FormatDocOutput, String> {
        let options = options.unwrap_or_default();
        let session = FormatSession::for_document(options.line_ending);
        let context = session.context().with_input_origin(input_origin);
        let producer = EcmaDocumentProducer::new(parser.unwrap_or_default());
        let result = if include_embeds {
            producer
                .produce_with_embeds(context, &source, options.syntax)
                .and_then(|doc| doc.encode_with_template_data(encode_template_data))
        } else {
            producer
                .write(context, &source, options.syntax)
                .map(|writer| writer.with_doc(|doc| doc.encode()))
        };
        match result {
            Ok(document) => Ok(FormatDocOutput::Document(document)),
            Err(error) => FormatDocOutput::from_error(error),
        }
    }

    fn encode_template_data(request: TemplateRequest<'_, '_>, data: &mut Vec<u8>) {
        if let ("markdown", [quasi]) = (request.language, request.quasis) {
            use crate::builtins::markdown_template::{Layout, plugin_layout};
            match plugin_layout(*quasi) {
                Some(Layout::Root) => data.push(0),
                Some(Layout::Indented { indent, fixed }) => {
                    data.push(u8::from(fixed));
                    data.extend_from_slice(indent.as_bytes());
                }
                Some(Layout::FrontMatter) => data.push(2),
                None => data.push(3),
            }
        }
    }

    /// Host that resolves the selected JavaScript templates.
    pub enum RangeHost<'a> {
        Native,
        Prettier {
            input_origin: InputOrigin,
            call_layouts: Option<&'a [TemplateCallLayout]>,
        },
    }

    /// The final metadata record holds the actual UTF-16 range as two little-endian u32s.
    /// A document with no records denotes an empty selection.
    pub fn format_range_doc(
        source: String,
        parser: Option<ParserOptions>,
        options: Option<JsDocOptions>,
        requested: impl Into<Range<u32>>,
        host: RangeHost<'_>,
    ) -> Result<FormatDocOutput, String> {
        let options = options.unwrap_or_default();
        let session = FormatSession::for_document(options.line_ending);
        let bytes = utf8_range(&source, requested)?;
        let producer = EcmaDocumentProducer::new(parser.unwrap_or_default());
        let selected = match host {
            RangeHost::Prettier {
                input_origin,
                call_layouts,
            } => producer.produce_range_with_template_layouts(
                session.context().with_input_origin(input_origin),
                &source,
                bytes,
                options.syntax,
                call_layouts,
            ),
            RangeHost::Native => {
                let builtins = crate::BuiltinFormatters::from(options.syntax);
                session
                    .context_with_dispatcher(&builtins, Default::default())
                    .produce_range(&producer, &source, bytes, &options.syntax)
                    .map(|doc| doc.map(Into::into))
            }
        };
        let selected = match selected {
            Ok(Some(doc)) => doc,
            Ok(None) => {
                return Ok(FormatDocOutput::Document(
                    Writer::new(session.allocator()).finish().encode(),
                ));
            }
            Err(FormatRangeError::Format(error)) => return FormatDocOutput::from_error(error),
            Err(error) => return Err(error.to_string()),
        };
        let bounds = utf16_range_record(&source, selected.source_range());
        selected
            .encode_with_template_data(bounds, encode_template_data)
            .map(FormatDocOutput::Document)
            .map_err(|error| error.to_string())
    }

    impl FormatDocOutput {
        fn from_error(error: FormatError) -> Result<Self, String> {
            let (span, message) = match error.kind() {
                FormatErrorKind::Parse(diagnostics) => {
                    let diagnostic = diagnostics
                        .iter()
                        .find(|d| d.severity == Severity::Error)
                        .ok_or("formatter returned parse failure without error diagnostic")?;
                    (diagnostic.span, diagnostic.message.to_string())
                }
                FormatErrorKind::Unsupported { span, .. } => (*span, error.to_string()),
                FormatErrorKind::Embedded(_) => return Err(error.to_string()),
            };
            Ok(FormatDocOutput::Error {
                start: span.start,
                end: span.end,
                message,
            })
        }
    }

    #[bridge]
    impl BridgeDecodeOptional for JsDocOptions {
        type Wire = Vec<u8>;

        fn decode_optional(bytes: Self::Wire) -> Option<Option<Self>> {
            if bytes.is_empty() {
                return Some(None);
            }
            let (known_mask, extra): (_, &[u8]) = match bytes.len() {
                22 => (0x1fff, &[0; 3]),
                25 => (0xffff, &bytes[22..]),
                _ => return None,
            };
            let (mask, layout) = decode_layout(&bytes[..13], known_mask)?;
            let layout = PrintOptions::try_from(layout).ok()?;
            let config = JsFormatterConfig {
                semicolons: field(
                    mask,
                    4,
                    bytes[13],
                    &[JsSemicolons::Always, JsSemicolons::AsNeeded],
                )?,
                quote_style: field(
                    mask,
                    5,
                    bytes[14],
                    &[JsQuoteStyle::Double, JsQuoteStyle::Single],
                )?,
                jsx_quote_style: field(
                    mask,
                    6,
                    bytes[15],
                    &[JsQuoteStyle::Double, JsQuoteStyle::Single],
                )?,
                quote_properties: field(
                    mask,
                    7,
                    bytes[16],
                    &[
                        JsQuoteProperties::AsNeeded,
                        JsQuoteProperties::Consistent,
                        JsQuoteProperties::Preserve,
                    ],
                )?,
                trailing_commas: field(
                    mask,
                    8,
                    bytes[17],
                    &[
                        JsTrailingCommas::All,
                        JsTrailingCommas::Es5,
                        JsTrailingCommas::None,
                    ],
                )?,
                arrow_parentheses: field(
                    mask,
                    9,
                    bytes[18],
                    &[JsArrowParentheses::Always, JsArrowParentheses::AsNeeded],
                )?,
                bracket_spacing: field(mask, 10, bytes[19], &[false, true])?,
                bracket_same_line: field(mask, 11, bytes[20], &[false, true])?,
                single_attribute_per_line: field(mask, 12, bytes[21], &[false, true])?,
                object_wrap: field(
                    mask,
                    13,
                    extra[0],
                    &[JsObjectWrap::Preserve, JsObjectWrap::Collapse],
                )?,
                experimental_operator_position: field(
                    mask,
                    14,
                    extra[1],
                    &[JsOperatorPosition::End, JsOperatorPosition::Start],
                )?,
                experimental_ternaries: field(mask, 15, extra[2], &[false, true])?,
                ..Default::default()
            };
            Some(Some(Self {
                syntax: config.syntax(layout.indent_width),
                line_ending: layout.line_ending,
            }))
        }
    }
}
