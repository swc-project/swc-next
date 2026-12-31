//! Public formatting options and validated option values.

use swc_next_formatter_core::PrintOptions;
pub use swc_next_formatter_core::{IndentStyle, IndentWidth, InvalidIndentWidth, LineEnding};

/// JavaScript and TypeScript formatting options.
///
/// Use [`Self::prettier`] for Prettier-style defaults or [`SyntaxOptions`]
/// when a host supplies the layout.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    /// Target width in columns. Defaults to 120.
    pub line_width: u16,
    /// Indentation for nested lines. Defaults to tabs.
    pub indent_style: IndentStyle,
    pub indent_width: IndentWidth,
    pub line_ending: LineEnding,
    pub semicolons: Semicolons,
    pub quote_style: QuoteStyle,
    pub jsx_quote_style: QuoteStyle,
    pub quote_properties: QuoteProperties,
    pub trailing_commas: TrailingCommas,
    pub arrow_parentheses: ArrowParentheses,
    pub bracket_spacing: bool,
    pub bracket_same_line: bool,
    /// Put each JSX attribute on its own line when an element has multiple attributes.
    pub single_attribute_per_line: bool,
    pub object_wrap: ObjectWrap,
    pub experimental_operator_position: OperatorPosition,
    pub experimental_ternaries: bool,
}

impl FormatOptions {
    /// Prettier-style defaults with an 80-column target and space indentation.
    pub const fn prettier() -> Self {
        Self::from_parts(
            PrintOptions {
                line_width: 80,
                indent_style: IndentStyle::Space,
                indent_width: IndentWidth::DEFAULT,
                line_ending: LineEnding::Lf,
            },
            SyntaxOptions::prettier(),
        )
    }

    /// Combines shared host layout with JavaScript and TypeScript syntax options.
    pub const fn from_parts(layout: PrintOptions, syntax: SyntaxOptions) -> Self {
        Self {
            line_width: layout.line_width,
            indent_style: layout.indent_style,
            indent_width: layout.indent_width,
            line_ending: layout.line_ending,
            semicolons: syntax.semicolons,
            quote_style: syntax.quote_style,
            jsx_quote_style: syntax.jsx_quote_style,
            quote_properties: syntax.quote_properties,
            trailing_commas: syntax.trailing_commas,
            arrow_parentheses: syntax.arrow_parentheses,
            bracket_spacing: syntax.bracket_spacing,
            bracket_same_line: syntax.bracket_same_line,
            single_attribute_per_line: syntax.single_attribute_per_line,
            object_wrap: syntax.object_wrap,
            experimental_operator_position: syntax.experimental_operator_position,
            experimental_ternaries: syntax.experimental_ternaries,
        }
    }
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            line_width: 120,
            indent_style: IndentStyle::Tab,
            ..Self::prettier()
        }
    }
}

/// JavaScript and TypeScript document construction options.
///
/// Use [`FormatOptions`] to specify syntax and layout together.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    /// Width of one indentation level for grouping short member-chain heads.
    pub indent_width: IndentWidth,
    pub semicolons: Semicolons,
    pub quote_style: QuoteStyle,
    pub jsx_quote_style: QuoteStyle,
    pub quote_properties: QuoteProperties,
    pub trailing_commas: TrailingCommas,
    pub arrow_parentheses: ArrowParentheses,
    pub bracket_spacing: bool,
    pub bracket_same_line: bool,
    /// Put each JSX attribute on its own line when an element has multiple attributes.
    pub single_attribute_per_line: bool,
    pub object_wrap: ObjectWrap,
    pub experimental_operator_position: OperatorPosition,
    pub experimental_ternaries: bool,
}

impl SyntaxOptions {
    /// Syntax options matching Prettier's defaults.
    pub const fn prettier() -> Self {
        Self {
            indent_width: IndentWidth::DEFAULT,
            semicolons: Semicolons::Always,
            quote_style: QuoteStyle::Double,
            jsx_quote_style: QuoteStyle::Double,
            quote_properties: QuoteProperties::AsNeeded,
            trailing_commas: TrailingCommas::All,
            arrow_parentheses: ArrowParentheses::Always,
            bracket_spacing: true,
            bracket_same_line: false,
            single_attribute_per_line: false,
            object_wrap: ObjectWrap::Preserve,
            experimental_operator_position: OperatorPosition::End,
            experimental_ternaries: false,
        }
    }
}

impl Default for SyntaxOptions {
    fn default() -> Self {
        Self::prettier()
    }
}

/// Controls terminators owned by a statement list or class. Required
/// separators remain even with [`Self::AsNeeded`].
///
/// `prettier-ignore` preserves punctuation inside the ignored syntax.
/// An enclosing export can still supply a terminator for a type alias.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum Semicolons {
    Always,
    AsNeeded,
}

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum QuoteStyle {
    Double,
    Single,
}

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum QuoteProperties {
    AsNeeded,
    Consistent,
    Preserve,
}

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum TrailingCommas {
    All,
    Es5,
    None,
}

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum ArrowParentheses {
    Always,
    AsNeeded,
}

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum ObjectWrap {
    Preserve,
    Collapse,
}

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum OperatorPosition {
    End,
    Start,
}

impl From<FormatOptions> for PrintOptions {
    fn from(options: FormatOptions) -> Self {
        Self {
            line_width: options.line_width,
            indent_style: options.indent_style,
            indent_width: options.indent_width,
            line_ending: options.line_ending,
        }
    }
}

impl From<FormatOptions> for SyntaxOptions {
    fn from(options: FormatOptions) -> Self {
        Self {
            indent_width: options.indent_width,
            semicolons: options.semicolons,
            quote_style: options.quote_style,
            jsx_quote_style: options.jsx_quote_style,
            quote_properties: options.quote_properties,
            trailing_commas: options.trailing_commas,
            arrow_parentheses: options.arrow_parentheses,
            bracket_spacing: options.bracket_spacing,
            bracket_same_line: options.bracket_same_line,
            single_attribute_per_line: options.single_attribute_per_line,
            object_wrap: options.object_wrap,
            experimental_operator_position: options.experimental_operator_position,
            experimental_ternaries: options.experimental_ternaries,
        }
    }
}
