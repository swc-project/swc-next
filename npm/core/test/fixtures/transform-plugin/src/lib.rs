use std::sync::atomic::{AtomicU32, Ordering};

use swc_next_plugin::{
    PluginContext, Stage, TransformPlugin,
    allocator::wtf8::Wtf8,
    ast::{Ast, AstUtf8, Expr, GetSpan, NumericLiteral, Visit},
};

static CALLS: AtomicU32 = AtomicU32::new(0);

struct TestPlugin;

struct NumberFinder<'ast, 'arena> {
    ast: &'ast Ast<'arena>,
    nodes: Vec<NumericLiteral>,
}

impl<'arena> Visit<'arena> for NumberFinder<'_, 'arena> {
    fn ast(&self) -> &Ast<'arena> {
        self.ast
    }

    fn visit_numeric_literal(&mut self, node: NumericLiteral) {
        self.nodes.push(node);
    }
}

struct IdentFinder<'ast, 'arena> {
    ast: &'ast Ast<'arena>,
    target: &'ast str,
    nodes: Vec<Expr>,
}

impl<'arena> Visit<'arena> for IdentFinder<'_, 'arena> {
    fn ast(&self) -> &Ast<'arena> {
        self.ast
    }

    fn visit_expr(&mut self, expr: Expr) {
        if let Some(ident) = expr.as_identifier_reference(self.ast)
            && self.ast.get_utf8(ident.name(self.ast)) == self.target
        {
            self.nodes.push(expr);
            return;
        }
        swc_next_plugin::ast::VisitWith::visit_children_with(expr, self);
    }
}

impl TransformPlugin for TestPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String> {
        let config = ctx.config();
        match config {
            "empty" => return Ok(()),
            "diagnostic" => return Err("fixture rejected input".into()),
            #[cfg(target_family = "wasm")]
            "trap" => std::arch::wasm32::unreachable(),
            #[cfg(target_family = "wasm")]
            "fuel" => loop {
                std::hint::black_box(());
            },
            "fresh" => {
                if CALLS.fetch_add(1, Ordering::Relaxed) != 0 {
                    return Err("instance was reused".into());
                }
            }
            "count" => {
                let n = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
                let numbers = {
                    let ast = ctx.ast();
                    let mut finder = NumberFinder {
                        ast,
                        nodes: Vec::new(),
                    };
                    finder.visit_program(ast.root_program());
                    finder.nodes
                };
                if !numbers.is_empty() {
                    let ast = ctx.ast_mut();
                    for node in numbers {
                        node.set_value(ast, n as f64);
                    }
                }
                return Ok(());
            }
            "filename-tag" => {
                let label = ctx.filename().unwrap_or("<none>").to_owned();
                let matches = {
                    let ast = ctx.ast();
                    let mut finder = IdentFinder {
                        ast,
                        target: "__FILE__",
                        nodes: Vec::new(),
                    };
                    finder.visit_program(ast.root_program());
                    finder.nodes
                };
                if !matches.is_empty() {
                    let ast = ctx.ast_mut();
                    for expr in matches {
                        let span = expr.span(ast);
                        let value = ast.add_wtf8(Wtf8::from_str(&label));
                        let new = ast.expr_string_literal(span, value, AstUtf8::EMPTY);
                        unsafe { ast.replace_data(expr, new) };
                    }
                }
                return Ok(());
            }
            "stage-tag" => {
                let tag = match ctx.stage() {
                    Stage::AfterParse => "afterParse",
                    Stage::BeforeCodegen => "beforeCodegen",
                };
                let target = match ctx.stage() {
                    Stage::AfterParse => "__AFTER_PARSE__",
                    Stage::BeforeCodegen => "__BEFORE_CODEGEN__",
                };
                let matches = {
                    let ast = ctx.ast();
                    let mut finder = IdentFinder {
                        ast,
                        target,
                        nodes: Vec::new(),
                    };
                    finder.visit_program(ast.root_program());
                    finder.nodes
                };
                if !matches.is_empty() {
                    let ast = ctx.ast_mut();
                    for expr in matches {
                        let span = expr.span(ast);
                        let value = ast.add_wtf8(Wtf8::from_str(tag));
                        let new = ast.expr_string_literal(span, value, AstUtf8::EMPTY);
                        unsafe { ast.replace_data(expr, new) };
                    }
                }
                return Ok(());
            }
            _ => {}
        }

        let numbers = {
            let ast = ctx.ast();
            let mut finder = NumberFinder {
                ast,
                nodes: Vec::new(),
            };
            finder.visit_program(ast.root_program());
            finder.nodes
        };
        if numbers.is_empty() {
            return Ok(());
        }

        let delta: Option<f64> = if let Some(rest) = config.strip_prefix("{\"delta\":") {
            rest.strip_suffix('}').and_then(|s| s.parse().ok())
        } else {
            None
        };

        let mode = config.to_owned();
        let ast = ctx.ast_mut();
        for node in numbers {
            let value = node.value(ast);
            let next = if let Some(d) = delta {
                value + d
            } else {
                match mode.as_str() {
                    "" | "add" | "fresh" => value + 1.0,
                    "double" => value * 2.0,
                    _ => value,
                }
            };
            node.set_value(ast, next);
        }
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
swc_next_plugin::export_native_plugin!(TestPlugin);

#[cfg(target_family = "wasm")]
swc_next_plugin::export_wasm_plugin!(TestPlugin);
