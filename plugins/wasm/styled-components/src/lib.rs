//! styled-components transform for the SWC Next AST.

mod bindings;
mod css;
mod css_prop;
mod template;
mod transform;

use serde::Deserialize;
use swc_next_ecma_ast::*;

/// Options accepted by the Wasm guest (camelCase in JSON).
#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    /// Add a component display name (default: true).
    pub display_name: bool,
    /// Generate stable component IDs for server/client rendering (default: true).
    pub ssr: bool,
    /// Include the filename in display names (default: true).
    pub file_name: bool,
    /// Use the parent directory instead of these file stems (default: `["index"]`).
    pub meaningless_file_names: Vec<String>,
    /// Prefix generated component IDs with this namespace.
    pub namespace: String,
    /// Exact replacement import paths. By default match styled-components and its subpaths.
    pub top_level_import_paths: Vec<String>,
    /// Lower tagged templates to calls (default: true).
    pub transpile_template_literals: bool,
    /// Compress CSS and remove interpolations in CSS comments (default: true).
    pub minify: bool,
    /// Mark styled component and side-effect-free helper invocations as pure (default: false).
    pub pure: bool,
    /// Transform JSX `css` attributes before JSX lowering (default: true).
    pub css_prop: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            display_name: true,
            ssr: true,
            file_name: true,
            meaningless_file_names: vec!["index".into()],
            namespace: String::new(),
            top_level_import_paths: Vec::new(),
            transpile_template_literals: true,
            minify: true,
            pure: false,
            css_prop: true,
        }
    }
}

/// Transform a parsed program in place. `filename` is used only for display names.
pub fn transform(ctx: &mut AstCtx, filename: &str, config: &Config) {
    // SAFETY: these read-only candidate handles are only used on this same AST.
    let inputs = bindings::Inputs::collect(unsafe { ctx.ast() }, config);
    if inputs.is_empty() {
        return;
    }
    let (ctx, semantic) = swc_next_ecma_semantic::analyze(ctx, Default::default())
        .semantic
        .into_parts();
    // SAFETY: all handles are obtained from this AST. Only references in the
    // original tree are queried against the detached semantic model.
    let ast = unsafe { ctx.ast_mut() };
    let scope = semantic.scope_of(ast.root_program().node_id()).unwrap();
    let css_prop = inputs.css_prop;
    let mut bindings = bindings::Bindings::resolve(ast, &semantic, inputs, scope);
    if css_prop {
        css_prop::process(ast, &mut bindings, &semantic, config.minify);
    }
    if !bindings.is_empty() {
        transform::process(ast, &bindings, filename, config);
    }
}

#[cfg(target_arch = "wasm32")]
swc_next_ecma_ast::wasm_plugin!(run);

#[cfg(target_arch = "wasm32")]
fn run<'a>(
    _: &'a swc_next_allocator::Allocator,
    metadata: &Metadata,
    ctx: &mut AstCtx<'a>,
    diagnostics: &mut DiagnosticCollector,
) {
    let raw = wasm_plugin::get();
    let config = if raw.is_empty() {
        Config::default()
    } else {
        match serde_json::from_str(raw) {
            Ok(config) => config,
            Err(error) => {
                let mut diagnostic =
                    Diagnostic::error("invalid styled-components options", DUMMY_SP);
                diagnostic.message = format!("invalid styled-components options: {error}").into();
                diagnostics.push(&diagnostic);
                return;
            }
        }
    };
    transform(ctx, metadata.filename(), &config);
}
