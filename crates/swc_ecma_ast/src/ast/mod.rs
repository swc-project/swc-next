//! ECMAScript and TypeScript AST node definitions.
//!
//! AST definitions based on
//! [yuku-toolchain/yuku](https://github.com/yuku-toolchain/yuku).
//! Modified for SWC Next.

use swc_next_ast_macros::estree;

mod js;
mod jsx;
mod ts;

pub use js::*;
pub use jsx::*;
pub use ts::*;

/// Source type of a JavaScript or TypeScript file.
///
/// Determines whether the file is parsed as an ES module, a CommonJS module,
/// or a classic script.
#[repr(u8)]
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
#[estree]
pub enum SourceType {
    #[default]
    #[estree(rename = "module")]
    Module = 0,
    #[estree(rename = "script")]
    Script = 1,
    #[estree(rename = "commonjs")]
    CommonJs = 2,
    /// Resolve to a module when module syntax is present, a CommonJS module when
    /// syntax depends on a CommonJS wrapper (such as wrapper-level `return` or
    /// `new.target`), otherwise a script.
    #[estree(rename = "unambiguous")]
    Unambiguous = 3,
}

impl SourceType {
    /// Returns the conventional lowercase name of this source type.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Script => "script",
            Self::CommonJs => "commonjs",
            Self::Unambiguous => "unambiguous",
        }
    }

    /// Infers the source type from a file path.
    ///
    /// Explicit module extensions (`.mjs` and `.mts`) are modules, explicit
    /// CommonJS extensions (`.cjs` and `.cts`) are CommonJS modules, and all
    /// other paths use content-based detection.
    pub fn from_path(path: &str) -> Self {
        if path.ends_with(".mjs") || path.ends_with(".mts") {
            Self::Module
        } else if path.ends_with(".cjs") || path.ends_with(".cts") {
            Self::CommonJs
        } else {
            Self::Unambiguous
        }
    }
}

/// Language variant for JavaScript or TypeScript files. Determines which
/// syntax features are enabled during parsing.
#[repr(u8)]
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
#[estree]
pub enum Lang {
    #[default]
    #[estree(rename = "js")]
    Js,
    #[estree(rename = "ts")]
    Ts,
    #[estree(rename = "jsx")]
    Jsx,
    #[estree(rename = "tsx")]
    Tsx,
    #[estree(rename = "dts")]
    Dts,
    #[estree(rename = "mts")]
    Mts,
    #[estree(rename = "cts")]
    Cts,
}

impl Lang {
    /// Infers the language variant from a file path.
    ///
    /// TypeScript also uses declaration files such as `styles.d.css.ts` for custom extensions.
    pub fn from_path(path: &str) -> Self {
        if path.ends_with(".ts") {
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            return if name.contains(".d.") {
                Self::Dts
            } else {
                Self::Ts
            };
        }
        if path.ends_with(".d.mts") || path.ends_with(".d.cts") {
            Self::Dts
        } else if path.ends_with(".tsx") {
            Self::Tsx
        } else if path.ends_with(".mts") {
            Self::Mts
        } else if path.ends_with(".cts") {
            Self::Cts
        } else if path.ends_with(".jsx") {
            Self::Jsx
        } else {
            Self::Js
        }
    }

    /// Returns whether this language variant enables TypeScript syntax.
    pub fn is_typescript(self) -> bool {
        matches!(
            self,
            Self::Ts | Self::Tsx | Self::Dts | Self::Mts | Self::Cts
        )
    }

    /// Returns whether this language variant enables JSX syntax.
    pub fn is_jsx(self) -> bool {
        matches!(self, Self::Jsx | Self::Tsx)
    }

    /// Whether a generic arrow with one unconstrained type parameter needs a trailing comma.
    pub fn requires_generic_arrow_disambiguation(self) -> bool {
        matches!(self, Self::Tsx | Self::Mts | Self::Cts)
    }
}
