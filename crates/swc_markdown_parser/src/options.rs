#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Dialect {
    #[default]
    Markdown,
    /// Markdown with JSX, embedded expressions and module declarations.
    #[cfg(feature = "mdx")]
    Mdx,
}

/// The grammar of a document, independent of parser resource limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Syntax {
    pub dialect: Dialect,
    pub extensions: Extensions,
}

/// Optional grammar shared by Markdown and MDX. All extensions are off by default.
///
/// `GFM` is a starting point. Each field can be changed independently.
///
/// ```
/// use swc_next_markdown_parser::{Extensions, ParseOptions, Strikethrough};
///
/// let mut options = ParseOptions::default();
/// options.syntax.extensions = Extensions {
///     footnotes: true,
///     strikethrough: Strikethrough::Double,
///     ..Extensions::GFM
/// };
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extensions {
    pub tables: bool,
    pub task_lists: bool,
    /// Bare HTTP(S), www and email links. Angle links are separate.
    pub autolink_literals: bool,
    /// Definitions and references, including references without definitions.
    pub footnotes: bool,
    /// Named blockquote alerts such as `> [!NOTE]`.
    pub alerts: bool,
    pub description_lists: bool,
    pub wiki_links: bool,
    /// Liquid templates. In MDX, JavaScript expressions take precedence.
    pub liquid: bool,
    pub strikethrough: Strikethrough,
    pub inline_math: InlineMath,
    pub block_math: BlockMath,
    pub front_matter: FrontMatterStyle,
}

impl Extensions {
    /// GitHub Flavored Markdown syntax. Footnotes and alerts are independent.
    pub const GFM: Self = Self {
        tables: true,
        task_lists: true,
        autolink_literals: true,
        footnotes: false,
        alerts: false,
        description_lists: false,
        wiki_links: false,
        liquid: false,
        strikethrough: Strikethrough::SingleOrDouble,
        inline_math: InlineMath::Off,
        block_math: BlockMath::Off,
        front_matter: FrontMatterStyle::Off,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Strikethrough {
    #[default]
    Off,
    Double,
    SingleOrDouble,
}

/// Inline math uses matching dollar runs of at least the specified width.
/// Single-dollar math requires non-whitespace inside each delimiter and
/// excludes closing delimiters followed by a digit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InlineMath {
    #[default]
    Off,
    DoubleOrMore,
    SingleOrMore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlockMath {
    #[default]
    Off,
    /// A pair of `$$` lines with no intervening blank line.
    Paired,
    /// Two or more dollars with optional metadata. A closing fence can
    /// be wider than its opener or omitted at the end of a block.
    Fenced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FrontMatterStyle {
    #[default]
    Off,
    /// An untagged `---` header.
    Yaml,
    /// An untagged `+++` header.
    Toml,
    YamlAndToml,
    /// Both delimiters, also allowing explicit language tags.
    Tagged,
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
