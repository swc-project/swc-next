/// Parsing context at an element, including HTML foreign content.
/// XML names and namespace declarations retain their lexical spelling.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Namespace {
    Html,
    Svg,
    MathMl,
    Xml,
}

/// Balanced source regions. Every region includes its own delimiters.
/// An element without an end tag ends at its last source byte. A missing
/// required tag produces an error immediately before the element ends.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum SyntaxKind {
    Document,
    Fragment,
    Element(Namespace),
    StartTag,
    EndTag,
    Attribute,
    /// A framework binding, listener or directive, including its value.
    Directive,
    AttributeValue,
    /// An expression in braces. In Astro it can contain further elements.
    Interpolation,
    /// Astro component script, including both fence lines.
    FrontMatter,
    Block(BlockKind),
    /// Opening or alternative block header, including its delimiters.
    BlockHeader,
    /// Svelte closing marker or Angular closing brace.
    BlockEnd,
    /// Svelte `{@html ...}`, `{@render ...}` and related tags.
    SpecialTag,
    /// Angular `@let ...;`.
    LetDeclaration,
    /// Angular ICU message and its individual cases.
    Expansion,
    ExpansionCase,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum BlockKind {
    If,
    Each,
    Await,
    Key,
    Snippet,
    Else,
    ElseIf,
    For,
    Empty,
    Switch,
    Case,
    Default,
    Defer,
    Boundary,
    Content,
    Placeholder,
    Loading,
    Error,
}

/// No token is empty. Text and attribute contents preserve whitespace,
/// entities and escapes. Whitespace between attributes is separate.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum TokenKind {
    Bom,
    Whitespace,
    Text,
    Entity,
    Comment,
    Doctype,
    Declaration,
    ProcessingInstruction,
    Cdata,
    /// `<` or `</`.
    TagOpen,
    TagName,
    /// `>`.
    TagEnd,
    /// `>` on an HTML void element, which cannot have an end tag.
    VoidTagEnd,
    /// `/>`, or just `>` when Astro includes the slash in an unquoted value.
    SelfClosingTagEnd,
    AttributeName,
    Equals,
    Quote,
    AttributeText,
    /// Script, style, preprocessor or other opaque element content.
    RawText,
    /// HTML `textarea` or `title` content.
    Rcdata,
    FrontMatterFence,
    /// Code between delimiters, with its original whitespace.
    Expression,
    /// Template punctuation, including interpolation and control flow markers.
    Delimiter,
    Keyword,
    /// Source skipped while recovering from a syntax error.
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum ErrorKind {
    UnexpectedEndTag,
    UnclosedElement,
    InvalidTag,
    InvalidAttribute,
    UnquotedAttribute,
    MissingAttributeValue,
    UnterminatedAttribute,
    UnterminatedComment,
    UnterminatedDeclaration,
    UnterminatedCdata,
    UnterminatedFrontMatter,
    UnterminatedExpression,
    UnexpectedBlock,
    UnclosedBlock,
    NestingLimit,
}
