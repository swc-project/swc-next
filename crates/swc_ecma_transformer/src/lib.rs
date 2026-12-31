//! Feature-based JavaScript, JSX and TypeScript transformation.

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

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TransformerOptions {
    pub filename: Option<String>,
    pub assumptions: Assumptions,

    /// Syntax the target platforms natively support. Defaults to all features.
    pub supported: FeatureSet,
    /// Explicit decisions, independent of the target platform.
    pub features: FeatureOverrides,
    pub jsx: Option<JsxOptions>,
    pub typescript: Option<TypeScriptOptions>,
    pub decorators: Option<DecoratorOptions>,
    pub module: ModuleOptions,
    /// Global expressions substituted at unshadowed read sites.
    pub define: Option<DefineOptions>,
    /// Optional core-js 3 dependencies for runtime APIs.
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

    #[inline]
    pub fn should_lower(&self, feature: Feature) -> bool {
        self.features.should_lower(self.supported, feature)
    }
}

/// Semantic indexes for the transformed AST.
pub struct TransformerReturn<'a> {
    pub semantic: ScopeModel<'a>,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct Transformer;

impl Transformer {
    /// Transforms a program using its bound semantic model.
    ///
    /// Consumes the analysis binding, releasing the AST for subsequent use.
    pub fn transform<'ast>(
        analyzed: SemanticAst<'ast, &mut AstCtx<'ast>>,
        options: TransformerOptions,
    ) -> TransformerReturn<'ast> {
        Self::run(analyzed, options, true)
    }

    /// Lower directly for code generation. A module wrapper changes the root
    /// scope and all of its bindings. Callers that only emit code can skip
    /// building a new semantic model for that wrapper.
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
