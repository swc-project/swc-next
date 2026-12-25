//! SWC JavaScript transform passes ported to the SWC Next AST.
//!
//! Options follow SWC Next's per-edition and language grouping, with the fields
//! and defaults of legacy SWC's transform configurations. [`Transformer::transform`]
//! accepts a mutable AST without a semantic model. JSX, TypeScript, ES2016–ES2022,
//! RegExp, and module lowering are available. The source inventory is in
//! `docs/transform-inventory.md`.
//!
//! Configuring one edition does not enable another edition or RegExp lowering.
//! Switches default to `false`; optional transforms default to `None` (disabled).
//! Use `Some(Default::default())` to enable a configurable transform with SWC's
//! defaults. Per-transform SWC flags remain local to their transform options.
//!
//! ```
//! use swc_next_ecma_transformer_v1::{
//!     TransformerOptions,
//!     env::EnvOptions,
//!     es2016::ES2016Options,
//!     es2017::{AsyncToGeneratorOptions, ES2017Options},
//!     es2018::{ES2018Options, ObjectRestSpreadOptions},
//!     es2019::ES2019Options,
//!     es2020::{ES2020Options, NullishCoalescingOptions, OptionalChainingOptions},
//!     es2021::ES2021Options,
//!     es2022::{ClassPropertiesOptions, ES2022Options},
//!     jsx::{JsxOptions, JsxRuntime, ReactRefreshOptions},
//!     module::{ModuleOptions, ModuleType},
//!     regexp::RegExpOptions,
//!     typescript::{TsImportExportAssignConfig, TypeScriptOptions},
//! };
//!
//! let options = TransformerOptions {
//!     filename: Some("input.tsx".into()),
//!     env: EnvOptions {
//!         es2016: ES2016Options { exponentiation: true },
//!         es2017: ES2017Options {
//!             async_to_generator: Some(AsyncToGeneratorOptions::default()),
//!             ..Default::default()
//!         },
//!         es2018: ES2018Options {
//!             object_rest_spread: Some(ObjectRestSpreadOptions::default()),
//!         },
//!         es2019: ES2019Options { optional_catch_binding: true },
//!         es2020: ES2020Options {
//!             export_namespace_from: true,
//!             nullish_coalescing: Some(NullishCoalescingOptions::default()),
//!             optional_chaining: Some(OptionalChainingOptions::default()),
//!         },
//!         es2021: ES2021Options { logical_assignments: true },
//!         es2022: ES2022Options {
//!             class_fields_use_set: None,
//!             static_blocks: true,
//!             class_properties: Some(ClassPropertiesOptions::default()),
//!             private_in_object: true,
//!         },
//!         regexp: RegExpOptions { dot_all_regex: true, ..Default::default() },
//!         ..Default::default()
//!     },
//!     jsx: Some(JsxOptions {
//!         runtime: Some(JsxRuntime::Automatic),
//!         development: Some(true),
//!         refresh: Some(ReactRefreshOptions::default()),
//!         ..Default::default()
//!     }),
//!     module: ModuleOptions {
//!         r#type: ModuleType::CommonJs,
//!         ..Default::default()
//!     },
//!     typescript: Some(TypeScriptOptions {
//!         import_export_assign_config: TsImportExportAssignConfig::EsNext,
//!         ..Default::default()
//!     }),
//!     ..Default::default()
//! };
//! ```

use swc_next_ecma_ast::{AstCtx, Diagnostic, GetSpan, Lang, SubRange, TraverseMutCtx};

use self::{
    common::{TraverseCtx, resolver::context::Resolver},
    module::ModuleOptions,
};

pub mod decorators;
pub mod define;
pub mod env;
pub mod es2016;
pub mod es2017;
pub mod es2018;
pub mod es2019;
pub mod es2020;
pub mod es2021;
pub mod es2022;
pub mod jsx;
pub mod module;
pub mod polyfill;
pub mod regexp;
pub mod typescript;

mod common;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
#[unsafe(no_mangle)]
unsafe extern "Rust" fn __getrandom_v03_custom(
    dest: *mut u8,
    len: usize,
) -> Result<(), getrandom::Error> {
    use core::sync::atomic::{AtomicU64, Ordering};

    static STATE: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let mut i = 0;
    while i < len {
        let mut z = STATE
            .fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed)
            .wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let bytes = z.to_le_bytes();
        let take = (len - i).min(bytes.len());
        // SAFETY: `dest` is valid for `len` bytes by the getrandom custom backend contract.
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), dest.add(i), take);
        }
        i += take;
    }
    Ok(())
}

/// A boolean shorthand or explicit configuration, as in SWC Next's public API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoolOr<T> {
    Bool(bool),
    Options(T),
}

/// Selects ported SWC transforms using SWC Next's option grouping.
///
/// All transforms are disabled by default. Edition groups select individual
/// passes. Use [`env::EnvConfig`] to select transforms for a target.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct TransformerOptions {
    /// Source filename for transforms such as JSX development metadata.
    pub filename: Option<String>,
    /// Decorator transform options.
    pub decorators: Option<decorators::DecoratorOptions>,
    /// Resolved ECMAScript and RegExp transform selections.
    pub env: env::EnvOptions,
    /// SWC's React preset options, including JSX and React Refresh.
    pub jsx: Option<jsx::JsxOptions>,
    /// TypeScript stripping/lowering and JSX import-retention options.
    pub typescript: Option<typescript::TypeScriptOptions>,
    /// Module output format. Defaults to preserving ECMAScript modules.
    pub module: ModuleOptions,
    /// Optional `core-js@3` polyfill injection pass.
    pub polyfill: Option<polyfill::PolyfillOptions>,
    /// Global expression replacement options.
    pub define: Option<define::DefineOptions>,
}

/// Diagnostics produced while transforming an AST in place.
#[derive(Debug, Default)]
pub struct TransformerReturn {
    pub diagnostics: Vec<Diagnostic>,
}

/// Entry point for ported SWC transforms on the SWC Next AST.
pub struct Transformer;

impl Transformer {
    /// Transforms a program in place without requiring a semantic model.
    ///
    /// Call after parsing. The caller does not need to normalize or analyze the
    /// AST. Analysis needed by the selected passes belongs inside this pipeline.
    /// Previously computed semantic indexes must be recomputed after mutation.
    /// Name resolution runs before the selected passes; hygiene runs once after
    /// all passes have finished.
    ///
    /// ```
    /// use swc_next_allocator::Allocator;
    /// use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
    /// use swc_next_ecma_transformer_v1::{Transformer, TransformerOptions};
    ///
    /// let allocator = Allocator::new();
    /// let parsed = Parser::init(
    ///     &allocator, "const value = 1;", Options::default(), NoTokenParserConfig,
    /// ).parse();
    /// assert!(parsed.diagnostics.is_empty());
    /// let mut ast = parsed.ast;
    /// let result = Transformer::transform(&mut ast, TransformerOptions::default());
    /// assert!(result.diagnostics.is_empty());
    /// ```
    ///
    /// Supports the selected JSX, TypeScript, ES2016–ES2022, RegExp, and module passes.
    /// Runtime helpers are loaded from `@swc/helpers`.
    ///
    /// # Panics
    ///
    /// Panics if the AST root is not a program.
    ///
    /// SWC pipeline ordering: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc/src/config/mod.rs#L806>.
    pub fn transform(ast: &mut AstCtx<'_>, options: TransformerOptions) -> TransformerReturn {
        // SAFETY: The program and all handles used by these passes belong to
        // this context. Passes only construct well-typed nodes in the same AST.
        let ast = unsafe { ast.ast_mut() };
        if options.typescript.is_some() && ast.lang() == Lang::Dts {
            let program = ast.root_program();
            program.set_directives(ast, SubRange::empty());
            program.set_body(ast, SubRange::empty());
            program.set_hashbang(ast, None);
            ast.clear_attached_comments();
            return TransformerReturn {
                diagnostics: Vec::new(),
            };
        }
        let mut diagnostics = Vec::new();
        let mut resolver = Resolver::new(ast);
        let mut context = TraverseMutCtx::new(ast, TraverseCtx::new(&mut resolver));
        let header_end = {
            let program = context.ast.root_program();
            let mut boundary = u32::MAX;
            if let Some(directive) = program.directives(context.ast).get_node(context.ast, 0) {
                boundary = boundary.min(directive.span(context.ast).start);
            }
            if let Some(statement) = program.body(context.ast).get_node(context.ast, 0) {
                boundary = boundary.min(statement.span(context.ast).start);
            }
            boundary
        };
        if let Some(decorators) = options.decorators {
            decorators::transform(context.ast, &mut context.state, decorators);
            context.state.resolver.mark_all_features();
        }
        if let Some(mut typescript) = options.typescript {
            let jsx_enabled = match options.jsx.as_ref() {
                Some(jsx) => jsx.runtime != Some(jsx::JsxRuntime::Preserve),
                None => false,
            };
            let mut jsx_automatic = false;
            if jsx_enabled && let Some(jsx) = &options.jsx {
                jsx_automatic = jsx.runtime == Some(jsx::JsxRuntime::Automatic);
                typescript.jsx.pragma = jsx.pragma.clone();
                typescript.jsx.pragma_frag = jsx.pragma_frag.clone();
            }
            let tsx = context.ast.lang().is_jsx();
            diagnostics.extend(typescript::typescript(
                context.ast,
                typescript,
                tsx,
                jsx_automatic,
                header_end,
                options.module.r#type,
                context.state.resolver,
            ));
        }
        if let Some(jsx) = &options.jsx {
            diagnostics.extend(jsx::transform(
                context.ast,
                jsx,
                options.filename.as_deref(),
                header_end,
                context.state.resolver,
            ));
        }
        if let Some(define) = &options.define {
            let (define_diagnostics, changed) =
                define::inline_globals(context.ast, context.state.resolver, define);
            diagnostics.extend(define_diagnostics);
            if changed {
                context.state.resolver.mark_all_features();
            }
        }

        diagnostics.extend(env::transform(&mut context, options.env));
        if let Some(polyfill) = &options.polyfill {
            polyfill::transform(context.ast, context.state.resolver, polyfill);
        }
        module::transform(
            context.ast,
            &mut context.state,
            options.module,
            options.filename.as_deref(),
            options.env.module_features,
        );

        // SWC runs hygiene once, after all transform passes, before its fixer.
        resolver.hygiene(ast);
        TransformerReturn { diagnostics }
    }
}
