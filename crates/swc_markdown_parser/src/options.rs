#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Dialect {
    #[default]
    Markdown,
    /// Includes alerts, description lists, footnote references, inline math and single-tilde strike.
    Extended,
    /// Markdown with JSX, embedded expressions and module declarations.
    #[cfg(feature = "mdx")]
    Mdx,
}

/// The grammar of a document, independent of parser resource limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Syntax {
    pub dialect: Dialect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParseOptions {
    pub syntax: Syntax,
    pub limits: Limits,
}

/// Bounds on the work performed during one parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Limits {
    /// Maximum nested block or inline levels, up to the library's stack-safe ceiling.
    pub max_nesting: usize,
    /// Limit lookahead per inline paragraph independently of its input-dependent default.
    pub max_inline_steps: Option<usize>,
    /// Return one recoverable source region for documents exceeding this size in bytes.
    pub max_input_bytes: Option<usize>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_nesting: crate::MAX_DEPTH,
            max_inline_steps: None,
            max_input_bytes: None,
        }
    }
}
