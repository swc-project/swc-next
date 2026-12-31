//! Lower JavaScript, TypeScript and JSX in place on a shared syntax tree.
//!
//! Describe the syntax the target can run with [`TransformerOptions::supported`].
//! [Prepare](normalize::Normalizer::prepare) the tree before binding it.
//! Use [`Transformer::transform_for_emit`] for code generation or
//! [`Transformer::transform`] for further analysis.
//!
//! Here the target supports `??` but needs `??=` lowered.
//!
//! ```
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_codegen::generate;
//! use swc_next_ecma_parser::{NoTokenParserConfig, Parser};
//! use swc_next_ecma_semantic::analyze;
//! use swc_next_ecma_transformer::{
//!     FeatureSet, Transformer, TransformerOptions, normalize::Normalizer,
//! };
//!
//! let arena = Allocator::default();
//! let source = "let count; count ??= 1;";
//! let parsed = Parser::init(&arena, source, Default::default(), NoTokenParserConfig).parse();
//! assert!(parsed.diagnostics.is_empty());
//! let mut ast = parsed.ast;
//! let options = TransformerOptions {
//!     supported: FeatureSet::from_edition(2020).unwrap(),
//!     ..Default::default()
//! };
//! if Normalizer::prepare(&mut ast, &options) {
//!     let input = analyze(&mut ast, Default::default());
//!     assert!(input.diagnostics.is_empty());
//!     let diagnostics = Transformer::transform_for_emit(input.semantic, options);
//!     assert!(diagnostics.is_empty());
//! }
//! let code = generate(&ast, Default::default()).code;
//! assert!(code.contains("??"));
//! assert!(!code.contains("??="));
//! ```

use swc_next_ecma_ast::{AstCtx, Diagnostic};
use swc_next_ecma_semantic::{AnalyzeOptions, ScopeModel, Semantic, SemanticAst, analyze};

pub mod assumptions;
#[cfg(feature = "checks")]
mod checks;
#[cfg(feature = "checks")]
#[doc(hidden)]
pub use checks::check_output;
mod context;
mod driver;
pub mod features;
mod module;
pub mod normalize;
pub use module::{ImportInterop, ModuleFormat, ModuleOptions};
mod plugins;

pub use assumptions::Assumptions;
use driver::Driver;
pub use features::{Feature, FeatureOverrides, FeatureSet, ResolvedTarget};
pub use plugins::{
    class::{DecoratorOptions, DecoratorVersion},
    define::DefineOptions,
    polyfill::{PolyfillMode, PolyfillOptions},
    react::{JsxOptions, JsxRuntime, ReactRefreshOptions},
    typescript::{JsxImportOptions, TypeScriptOptions},
};

/// Lowering decisions for one program. The defaults preserve the input language
/// and module format. Enable TypeScript and JSX independently of the parser.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TransformerOptions {
    /// Source name for generated names and JSX development metadata.
    pub filename: Option<String>,
    /// Behavior the input permits a rewrite to assume.
    pub assumptions: Assumptions,

    /// Syntax shared by every target. Defaults to [`FeatureSet::all`].
    pub supported: FeatureSet,
    /// Per-feature decisions that take precedence over [`Self::supported`].
    pub features: FeatureOverrides,
    /// JSX lowering and optional React transforms.
    pub jsx: Option<JsxOptions>,
    /// Type erasure and lowering of TypeScript constructs with runtime effects.
    pub typescript: Option<TypeScriptOptions>,
    /// Decorator and auto-accessor lowering. Omit to preserve decorators.
    pub decorators: Option<DecoratorOptions>,
    /// Output format for module inputs. Scripts keep their original format.
    pub module: ModuleOptions,
    /// Global expressions substituted at unshadowed read sites.
    pub define: Option<DefineOptions>,
    /// Runtime dependencies resolved separately from syntax support.
    pub polyfill: Option<PolyfillOptions>,
}

impl Default for TransformerOptions {
    fn default() -> Self {
        Self {
            filename: None,
            assumptions: Assumptions::default(),
            supported: FeatureSet::all(),
            features: FeatureOverrides::default(),
            jsx: None,
            typescript: None,
            decorators: None,
            module: ModuleOptions::default(),
            define: None,
            polyfill: None,
        }
    }
}

impl TransformerOptions {
    /// TypeScript's assignment policy also applies on platforms with native
    /// fields. An explicit feature override still takes precedence.
    fn lower_class_fields(&self) -> bool {
        let mut supported = self.supported;
        if self.typescript.is_some()
            && self
                .assumptions
                .contains(Assumptions::SET_PUBLIC_CLASS_FIELDS)
        {
            supported.remove(Feature::ClassFields);
        }
        self.features.should_lower(supported, Feature::ClassFields)
    }

    /// Whether the target and explicit overrides request this rewrite.
    /// Related rewrites may still consume the same syntax.
    #[inline]
    pub fn should_lower(&self, feature: Feature) -> bool {
        self.features.should_lower(self.supported, feature)
    }
}

/// Result of [`Transformer::transform`]. The caller retains the mutated AST.
pub struct TransformerReturn<'a> {
    /// Scopes, symbols and references for subsequent consumers of this tree.
    pub semantic: ScopeModel<'a>,
    /// Diagnostics from lowering. Keep parser and analysis diagnostics separately.
    pub diagnostics: Vec<Diagnostic>,
}

/// Applies the selected rewrites to a normalized, bound program.
pub struct Transformer;

impl Transformer {
    /// Lower the program and return a scope model for the resulting tree.
    /// Replacing scopes can require a fresh analysis. The caller can use the
    /// mutated tree again once this function returns.
    pub fn transform<'ast>(
        analyzed: SemanticAst<'ast, &mut AstCtx<'ast>>,
        options: TransformerOptions,
    ) -> TransformerReturn<'ast> {
        Self::run(analyzed, options, true)
    }

    /// Lower the program and return diagnostics. Rewrites such as a module
    /// wrapper can replace the root scope. Emitting code alone lets the
    /// caller skip rebuilding [`TransformerReturn::semantic`] for that scope.
    pub fn transform_for_emit<'ast>(
        analyzed: SemanticAst<'ast, &mut AstCtx<'ast>>,
        options: TransformerOptions,
    ) -> Vec<Diagnostic> {
        Self::run(analyzed, options, false).diagnostics
    }

    fn run<'ast>(
        analyzed: SemanticAst<'ast, &mut AstCtx<'ast>>,
        options: TransformerOptions,
        output_model: bool,
    ) -> TransformerReturn<'ast> {
        let transformer = TransformInput::new(analyzed);
        Driver::new(&options).transform(transformer, output_model)
    }
}

/// The bound source before plug-ins start mutating the tree.
struct TransformInput<'ctx, 'a> {
    ctx: &'ctx mut AstCtx<'a>,
    semantic: Semantic<'a>,
    interner: context::StringInterner<'a>,
    used_names: Option<context::UidGenerator>,
    #[cfg(test)]
    reanalyses: usize,
}

impl<'ctx, 'a> TransformInput<'ctx, 'a> {
    fn new(analyzed: SemanticAst<'a, &'ctx mut AstCtx<'a>>) -> Self {
        let (ctx, semantic) = analyzed.into_parts();
        // SAFETY: Only reads arena allocator and source length.
        let ast = unsafe { ctx.ast() };
        let interner = context::StringInterner::new(ast.allocator(), ast.source().len());
        Self {
            ctx,
            semantic,
            interner,
            used_names: None,
            #[cfg(test)]
            reanalyses: 0,
        }
    }

    fn analyze(&mut self) {
        let (_, semantic) = analyze(&*self.ctx, AnalyzeOptions::default())
            .semantic
            .into_parts();
        self.semantic = semantic;
        #[cfg(test)]
        {
            self.reanalyses += 1;
        }
    }
}
