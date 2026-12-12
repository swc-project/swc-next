pub trait ParserConfig: Clone + Copy {
    const COLLECT_TOKENS: bool;
}

#[derive(Clone, Copy, Default)]
pub struct TokenParserConfig;

impl ParserConfig for TokenParserConfig {
    const COLLECT_TOKENS: bool = true;
}

#[derive(Clone, Copy, Default)]
pub struct NoTokenParserConfig;

impl ParserConfig for NoTokenParserConfig {
    const COLLECT_TOKENS: bool = false;
}

/// Whether comments are collected in a flat, source-ordered list.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CommentMode {
    None,
    /// Collect optimizer annotations and intervening comments.
    Annotations,
    #[default]
    Flat,
}
