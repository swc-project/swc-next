pub trait ParserConfig: Clone {
    fn tokens(&self) -> bool;
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct TokenParserConfig;

impl ParserConfig for TokenParserConfig {
    #[inline]
    fn tokens(&self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct NoTokenParserConfig;

impl ParserConfig for NoTokenParserConfig {
    #[inline]
    fn tokens(&self) -> bool {
        false
    }
}
