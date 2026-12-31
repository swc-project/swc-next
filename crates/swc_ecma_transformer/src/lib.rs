//! Feature-based JavaScript, JSX and TypeScript transformation.

use swc_next_ecma_ast::{AstCtx, Diagnostic};
use swc_next_ecma_semantic::{AnalyzeOptions, ScopeModel, Semantic, SemanticAst, analyze};

pub mod assumptions;
mod context;
mod driver;
pub mod features;
pub mod normalize;
mod plugins;

pub use assumptions::Assumptions;
use driver::Driver;
pub use features::{Feature, FeatureOverrides, FeatureSet};
pub use plugins::{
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
        }
    }
}

impl TransformerOptions {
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
        mut options: TransformerOptions,
    ) -> TransformerReturn<'ast> {
        let mut transformer = MultiPassTransformer::new(analyzed);
        let filename = options.filename.as_deref();
        let mut diagnostics = Vec::new();

        // JSX Transformer
        let jsx = &mut options.jsx;
        if let Some(jsx) = jsx {
            transformer.jsx_pragmas(jsx);
            let jsx_diagnostics = transformer.jsx(jsx, filename);
            transformer.analyze();
            diagnostics.extend(jsx_diagnostics);
        }

        // TypeScript Transformer
        if let Some(typescript) = options.typescript.as_mut() {
            let mut jsx_automatic = false;
            if let Some(jsx) = jsx {
                jsx_automatic = jsx.runtime == JsxRuntime::Automatic;
                typescript.jsx.pragma = jsx.pragma.clone();
                typescript.jsx.pragma_frag = jsx.pragma_frag.clone();
            }
            transformer.typescript(typescript, jsx_automatic);
            transformer.analyze();
        }

        let semantic = Driver::new(&options).transform(transformer);
        TransformerReturn {
            semantic,
            diagnostics,
        }
    }
}

/// Hosts the JSX and TypeScript transformers as separate passes.
///
/// When both are enabled, the pipeline runs JSX -> reanalyze -> TypeScript ->
/// reanalyze before handing off to [`Driver`]. These transformers
/// should eventually move into `Driver` and share its single pass.
///
/// Starts with an exclusive analysis binding. JSX and TypeScript lowering may
/// leave the model stale; callers must reanalyze before the next pass or discard
/// the pipeline. React Refresh reanalyzes before returning to JSX lowering.
/// This ordering is an internal safety invariant.
struct MultiPassTransformer<'ctx, 'a> {
    ctx: &'ctx mut AstCtx<'a>,
    semantic: Semantic<'a>,
    interner: context::StringInterner<'a>,
}

impl<'ctx, 'a> MultiPassTransformer<'ctx, 'a> {
    fn new(analyzed: SemanticAst<'a, &'ctx mut AstCtx<'a>>) -> Self {
        let (ctx, semantic) = analyzed.into_parts();
        // SAFETY: Only reads arena allocator and source length.
        let ast = unsafe { ctx.ast() };
        let interner = context::StringInterner::new(ast.allocator(), ast.source().len());
        Self {
            ctx,
            semantic,
            interner,
        }
    }

    fn analyze(&mut self) {
        let (_, semantic) = analyze(&*self.ctx, AnalyzeOptions::default())
            .semantic
            .into_parts();
        self.semantic = semantic;
    }
}
