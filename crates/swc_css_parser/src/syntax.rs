//! Stylesheet regions and lexical token kinds.

/// Grammar regions. A declaration includes its semicolon when present.
/// A value includes all trivia following the colon, up to the terminator.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum SyntaxKind {
    Stylesheet,
    AtRule(AtRuleKind),
    Prelude,
    QualifiedRule,
    /// A rule excluded by the custom property ambiguity rule in CSS Syntax.
    InvalidRule,
    SelectorList,
    Selector,
    Block,
    Declaration,
    CustomProperty,
    Value,
    Function,
    Parentheses,
    Brackets,
    Braces,
    /// SCSS or Less variable binding, including its value.
    VariableDeclaration,
    /// SCSS nested property, e.g. `font: { size: 1rem }`.
    PropertyGroup,
    /// Less mixin invocation or standalone extend.
    MixinCall,
    /// Interpolation outside a string or URL, including both delimiters.
    Interpolation,
}

/// Distinguishes prelude and block grammars. Unknown bodies are balanced
/// component values, with no assumptions about rules or declarations.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum AtRuleKind {
    Media,
    Supports,
    Container,
    Layer,
    Scope,
    StartingStyle,
    Keyframes,
    Descriptors,
    Import,
    Namespace,
    Unknown,
    /// SCSS control flow, mixin, function or other language directive.
    Scss,
}

/// CSS Syntax tokens plus source trivia and malformed tokens. A function
/// token includes the opening parenthesis. Unquoted URLs are single tokens.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum TokenKind {
    Bom,
    Whitespace,
    Comment,
    /// A SCSS or Less silent comment. The newline belongs to the following whitespace.
    LineComment,
    Ident,
    Function,
    AtKeyword,
    Hash,
    String,
    Url,
    Number,
    Percentage,
    Dimension,
    Cdo,
    Cdc,
    Colon,
    Semicolon,
    Comma,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Delim(char),
    BadString,
    BadUrl,
    BadComment,
    BadEscape,
    /// A dollar-prefixed SCSS variable or Less property reference.
    Variable,
    /// The two-byte opener of a SCSS or Less interpolation.
    InterpolationStart,
    /// End-of-input sentinel. Never emitted as a token.
    Eof,
}

impl TokenKind {
    /// Includes both comment styles, whitespace and the leading BOM.
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace | Self::Comment | Self::Bom | Self::LineComment
        )
    }
}
