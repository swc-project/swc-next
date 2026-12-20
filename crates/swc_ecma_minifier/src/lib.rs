//! JavaScript AST minification for SWC Next.
//!
//! Compresses the AST and mangles names in place.
//! Parsing, lowering non-JavaScript syntax, and printing are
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
//! [`CompressOptions`], [`DefineValue`], [`MangleOptions`], and
//! [`PropertyMangleOptions`] for configuration.

#![deny(clippy::all)]
#![deny(unused)]

use swc_next_ecma_ast::{AstCtx, SourceType};

mod compress;
mod dynamic;
mod id_set;
mod mangle;
mod mangle_private;
mod mangle_props;
mod node_flags;
mod options;

pub use options::{
    CompressOptions, DefineValue, MangleOptions, MinifierOptions, PropertyMangleOptions,
};

/// Optimizes a JavaScript program in place.
pub struct Minifier;

impl Minifier {
    /// Minifies a valid JavaScript Program AST.
    ///
    /// The caller must handle parser and semantic errors before calling this
    /// method. Parsing, lowering non-JavaScript syntax, and printing remain the
    /// caller's responsibility.
    ///
    /// Transformations may replace nodes and invalidate semantic information.
    /// Recompute semantic analysis before querying the transformed program;
    /// do not reuse a model computed before minification.
    ///
    /// By default, mangling analyzes the AST after compression. When property
    /// mangling is enabled, both steps share the original semantic model.
    /// They skip the bindings of the scopes around a direct
    /// `eval` call or a `with` statement, and the unresolved names that such
    /// dynamic lookup can shadow.
    ///
    /// Other code cannot see the top-level bindings of a module, so both
    /// `top_level` options are enabled for a module AST, as Terser's `module`
    /// option does.
    ///
    /// With `compress: None` and `mangle: None`, the AST is left unchanged and
    /// analysis is skipped.
    ///
    /// # Panics
    ///
    /// Panics if compression or mangling is enabled and the AST root is not a
    /// program.
    pub fn minify(ast: &mut AstCtx<'_>, mut options: MinifierOptions) {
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
        let mangle = options.mangle.as_ref();
        // Plan names after moving single-use functions so prospective renames
        // cannot block a move. Property mangling needs the original quoted keys.
        let compress = match options.compress {
            Some(first) if mangle.is_some_and(|m| m.props.is_none()) => {
                let target = first.target;
                compress::compress(ast, first, None);
                // A rename can make an object property eligible for shorthand.
                CompressOptions {
                    target,
                    ..CompressOptions::disabled()
                }
            }
            Some(compress) => compress,
            None => CompressOptions::disabled(),
        };
        compress::compress(ast, compress, mangle);
    }
}
