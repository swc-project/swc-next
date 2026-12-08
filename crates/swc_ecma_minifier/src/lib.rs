//! JavaScript minification for the flat SWC Next AST.
//!
//! Parsing and printing are separate operations, provided by
//! `swc_next_ecma_parser` and `swc_next_ecma_codegen`. Use the code generator's
//! `minify` option to print the optimized AST compactly.
//!
//! Compression folds constant expressions, removes branches that constant
//! conditions never run, shortens booleans, negations, unshadowed global
//! constants, and `typeof` comparisons with `"undefined"`, inlines local
//! constants, moves local functions that are referenced once to their
//! reference, and removes unused local declarations, unused names of function
//! and class expressions, and computations whose values are unused and have no
//! side effects. It rewrites `if` statements and returns as shorter
//! expressions, shortens comparisons, such as `===` to `==` for operands of the
//! same type, and property names, and shortens loops, such as moving a leading
//! `if (a) break;` into the loop test. It calls global constructors such as
//! `Error` without `new`. It moves single-use local values and assignments to
//! local variables into the reads that follow them. It also joins adjacent
//! expression statements and declarations, and removes empty statements,
//! unneeded blocks, and `debugger` statements. Opt-in options replace
//! user-defined global constants, such as `process.env.NODE_ENV`, before
//! folding, and remove `console` calls and the unused calls of functions that
//! the options mark as pure. With `toplevel`, unused top-level declarations are
//! removed and top-level constants are inlined too. Function declarations move
//! before the statements they separate, and `const` declarations that nothing
//! assigns change to `let`. Immediately called functions lose trailing
//! parameters that are unused or receive no argument. `var` declarations
//! without initializers join the first `var` declaration of their function.
//! Mangling shortens the names of local bindings, reuses names across scopes,
//! and builds names from the characters the rest of the code uses most. With
//! the mangle option `toplevel`, it also shortens the names of top-level
//! bindings that are not exported. Opt-in property mangling renames property
//! names, keeping the names of builtins and of properties of undeclared
//! globals. Enabled semantic optimizations and mangling share one analysis and
//! one traversal.

#![deny(clippy::all)]
#![deny(unused)]

use swc_next_ecma_ast::AstCtx;

mod compress;
mod dynamic;
mod id_set;
mod mangle;
mod mangle_private;
mod mangle_props;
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
    /// Semantic optimizations and mangling build their own model before the
    /// single traversal. They skip the bindings of the scopes around an `eval`
    /// reference or a `with` statement, and the unresolved names that such
    /// dynamic lookup can shadow.
    ///
    /// With `compress: None` and `mangle: None`, the AST is left unchanged and
    /// analysis is skipped.
    ///
    /// # Panics
    ///
    /// Panics if compression or mangling is enabled and the AST root is not a
    /// program.
    pub fn minify(ast: &mut AstCtx<'_>, options: MinifierOptions) {
        if options.compress.is_none() && options.mangle.is_none() {
            return;
        }
        let compress = options.compress.unwrap_or_else(CompressOptions::disabled);
        compress::compress(ast, compress, options.mangle.as_ref());
    }
}
