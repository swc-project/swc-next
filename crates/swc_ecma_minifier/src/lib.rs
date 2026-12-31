//! JavaScript AST minification for SWC Next.
//!
//! Performs in-place compression and name mangling in a single analysis and
//! traversal pass. Parsing, lowering non-JavaScript syntax, and printing are
//! handled separately by `swc_next_ecma_parser` and `swc_next_ecma_codegen`
//! (print with the code generator's `minify` option for compact output).
//!
//! ```js
//! // Before
//! function greet(name) {
//!   const greeting = "hello, " + name;
//!   if (false) console.log("unused");
//!   return greeting;
//! }
//!
//! // After
//! function greet(e) {
//!   return "hello, " + e;
//! }
//! ```
//!
//! See [`Minifier::minify`] to run the minifier, and [`MinifierOptions`],
//! [`CompressOptions`], [`DefineOptions`], [`MangleOptions`], and
//! [`PropertyMangleOptions`] for configuration.

#![deny(clippy::all)]
#![deny(unused)]

use swc_next_ecma_ast::{AstCtx, SourceType};

mod compress;
mod define;
mod dynamic;
mod id_map;
mod id_set;
mod mangle;
mod mangle_private;
mod mangle_props;
mod node_flags;
mod options;

pub use define::DefineOptions;
pub use options::{CompressOptions, MangleOptions, MinifierOptions, PropertyMangleOptions};

/// Optimizes a JavaScript program in place.
pub struct Minifier;

impl Minifier {
    /// Minifies a valid JavaScript Program AST.
    ///
    /// The caller must handle parser and semantic errors before calling this
    /// method. Parsing, lowering non-JavaScript syntax, and printing remain the
    /// caller's responsibility. Enable `bind_annotations` in
    /// `swc_next_ecma_parser::Options` when optimizer annotations
    /// (`/* #__PURE__ */`, `/* #__NOINLINE__ */`, `/* #__NO_SIDE_EFFECTS__ */`)
    /// should be honored during compression.
    ///
    /// Transformations may replace nodes and invalidate semantic information.
    /// Recompute semantic analysis before querying the transformed program;
    /// do not reuse a model computed before minification.
    ///
    /// Semantic optimizations and mangling build their own model before the
    /// single traversal. They skip the bindings of the scopes around a direct
    /// `eval` call or a `with` statement, and the unresolved names that such
    /// dynamic lookup can shadow.
    ///
    /// Other code cannot see the top-level bindings of a module, so both
    /// `top_level` options are enabled for a module AST, as Terser's `module`
    /// option does.
    ///
    /// With `define: None`, `compress: None`, and `mangle: None`, the AST is
    /// left unchanged and analysis is skipped.
    ///
    /// # Panics
    ///
    /// Panics if compression or mangling is enabled and the AST root is not a
    /// program.
    pub fn minify(ast: &mut AstCtx<'_>, mut options: MinifierOptions) {
        if let Some(define) = &options.define
            && !define.is_empty()
        {
            define::inline_globals(ast, define);
        }
        if options.compress.is_none() && options.mangle.is_none() {
            return;
        }
        if ast.source_type() == SourceType::Module {
            if let Some(compress) = &mut options.compress {
                compress.top_level = true;
            }
            if let Some(mangle) = &mut options.mangle {
                mangle.top_level = true;
            }
        }
        let compress = options.compress.unwrap_or_else(CompressOptions::disabled);
        compress::compress(ast, compress, options.mangle.as_ref());
    }
}
