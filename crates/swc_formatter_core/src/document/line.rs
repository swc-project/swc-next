//! Line breaks and whitespace handling for raw document input.

/// How a Prettier `{ type: "line" }` command behaves in flat and broken
/// layouts. If both `hard` and `soft` are set, `hard` takes precedence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineMode {
    /// Neither flag set. Print a space when flat and a newline when broken.
    #[default]
    Normal,
    /// `soft: true`. Print nothing when flat and a newline when broken.
    Soft,
    /// `hard: true`. Print a newline in both layouts.
    Hard,
}

/// A raw Prettier `line` command for [`super::Writer::raw_line`]. Even a hard
/// line here leaves enclosing groups free to stay flat. Prettier's `hardline`
/// and `literalline` builders add `breakParent`. Use [`super::Writer::hard_line`]
/// or [`super::Writer::literal_line`] for those compositions.
#[derive(Debug, Clone, Copy, Default)]
pub struct LineOptions {
    /// Prettier's `hard` and `soft` flags after normalization.
    pub mode: LineMode,
    /// `literal: true` preserves trailing whitespace and resumes at the
    /// marked root on a newline. This flag alone does not force a newline.
    pub literal: bool,
}
