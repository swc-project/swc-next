//! Layout options shared by all language printers.

/// Layout settings for the printer. Only the target line ending can affect
/// how a language producer represents a literal newline.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub struct PrintOptions {
    /// Target width in columns. Unbreakable text can exceed it.
    pub line_width: u16,
    /// How to emit indentation levels. Literal spaces requested by a
    /// language, such as YAML indentation, remain spaces in tab mode.
    pub indent_style: IndentStyle,
    /// Columns per indentation level, including tab stops in leading indentation.
    pub indent_width: IndentWidth,
    /// Match the producer's line ending when literal newlines carry
    /// meaning, as in a quoted JSX attribute.
    pub line_ending: LineEnding,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            line_width: 80,
            indent_style: IndentStyle::Space,
            indent_width: IndentWidth::DEFAULT,
            line_ending: LineEnding::Lf,
        }
    }
}

/// Indentation emitted at the start of a nested line.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum IndentStyle {
    Tab,
    Space,
}

/// A validated indentation width in columns. Use [`Self::try_from`] to
/// reject values above [`Self::MAX`]. Zero is allowed.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub struct IndentWidth(u8);

impl IndentWidth {
    pub const DEFAULT: Self = Self(2);
    pub const MAX: u8 = 64;

    pub const fn value(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for IndentWidth {
    type Error = InvalidIndentWidth;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if value <= Self::MAX {
            Ok(Self(value))
        } else {
            Err(InvalidIndentWidth(value))
        }
    }
}

/// An indentation width outside the supported range.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct InvalidIndentWidth(pub u8);

impl std::fmt::Display for InvalidIndentWidth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "indentation width {} exceeds {}",
            self.0,
            IndentWidth::MAX
        )
    }
}

impl std::error::Error for InvalidIndentWidth {}

/// Line ending emitted by the printer.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub(crate) fn write_to(self, output: &mut String) {
        match self {
            Self::Lf => output.push('\n'),
            Self::CrLf => output.push_str("\r\n"),
            Self::Cr => output.push('\r'),
        }
    }
}

/// Layout of soft breaks within prose.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum ProseWrap {
    /// Keep the existing line breaks within paragraphs.
    #[default]
    Preserve,
    /// Wrap paragraphs to the document printer's line width.
    Always,
    /// Avoid wrapping prose while retaining meaningful source breaks.
    Never,
}
