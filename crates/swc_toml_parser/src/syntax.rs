/// Regions include their delimiters. A header covers only the header, so
/// top-level assignments remain direct children of the document.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum SyntaxKind {
    Document,
    TableHeader,
    ArrayTableHeader,
    /// From the first key segment through the value, excluding trailing comments.
    KeyValue,
    Array,
    InlineTable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum TokenKind {
    Bom,
    /// A run of spaces and tabs outside a scalar or quoted key.
    Whitespace,
    /// One line ending outside a string.
    Newline,
    /// Includes the hash, excludes the line ending.
    Comment,
    /// A complete `[` or `[[` at the start of a header.
    HeaderOpen,
    /// A complete `]` or `]]` at the end of a header.
    HeaderClose,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Dot,
    Equals,
    Comma,
    /// One segment of a possibly dotted path, including any quotes.
    Key {
        role: KeyRole,
        style: KeyStyle,
    },
    /// Includes quotes, signs, base prefixes and any date/time separator.
    Scalar(ScalarKind),
    /// Unclassified source text retained during recovery.
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum KeyRole {
    Property,
    InlineProperty,
    Table,
    ArrayTable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum KeyStyle {
    Bare,
    Basic,
    Literal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ScalarKind {
    BasicString,
    LiteralString,
    MultilineBasicString,
    MultilineLiteralString,
    Integer(IntegerRadix),
    Float,
    Boolean,
    OffsetDateTime,
    LocalDateTime,
    LocalDate,
    LocalTime,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum IntegerRadix {
    Dec,
    Hex,
    Oct,
    Bin,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ErrorKind {
    Unexpected,
    ExpectedKey,
    ExpectedEquals,
    ExpectedValue,
    ExpectedComma,
    ExpectedNewline,
    ExpectedHeaderEnd,
    ExpectedArrayEnd,
    ExpectedInlineTableEnd,
    InvalidNumber,
    InvalidDateTime,
    InvalidEscape,
    InvalidNewline,
    ControlCharacter,
    UnterminatedString,
    /// An escape introduced in TOML 1.1 was used in 1.0 mode.
    UnsupportedEscape,
    /// TOML 1.0 requires seconds in a time.
    MissingSeconds,
    /// TOML 1.0 forbids line breaks between inline table fields.
    MultilineInlineTable,
    /// TOML 1.0 forbids a trailing comma in an inline table.
    TrailingComma,
}
