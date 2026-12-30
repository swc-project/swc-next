//! React Compiler transform and lint APIs for the SWC Next AST.

mod comments;
mod convert;
pub mod diagnostics;
mod options;
mod rename;
mod scope;

pub use options::*;
use react_compiler::entrypoint::{
    compile_result::{CompileResult, LoggerEvent},
    program::compile_program,
};
use swc_next_ecma_ast::{Ast, AstCtx, NodeKind, NodeKindData, VariableKind};

/// Result of running [`transform`] on a parsed program.
#[derive(Default)]
pub struct TransformResult {
    /// Whether a compiled body was installed in the input AST.
    pub changed: bool,
    /// Compiler and lint diagnostics collected during compilation.
    pub diagnostics: Vec<diagnostics::DiagnosticMessage>,
    /// Raw React Compiler logger events emitted during compilation.
    pub events: Vec<LoggerEvent>,
}

/// Compile a pre-parsed program in place. A skipped program keeps its root.
pub fn transform(
    ctx: &mut AstCtx,
    options: PluginOptions,
) -> Result<TransformResult, &'static str> {
    // SAFETY: Only inspect handles belonging to this context.
    let Some(check_using) = prefilter(unsafe { ctx.ast() }, &options) else {
        return Ok(TransformResult::default());
    };
    if !options.no_emit {
        // SAFETY: Only inspect handles belonging to this context.
        let ast = unsafe { ctx.ast() };
        if has_parenthesized_optional_call(ast)
            || has_unsafe_optional_chain(ast)
            || convert::has_binding_name(ast, "undefined")
            || convert::has_binding_name(ast, "Infinity")
            || convert::has_binding_name(ast, "NaN")
            || has_identifier_name(ast, "useMemoCache")
            || (convert::has_binding_name(ast, "Symbol")
                && convert::has_binding_name(ast, "globalThis"))
        {
            return Ok(TransformResult::default());
        }
    }
    if check_using && has_live_using(unsafe { ctx.ast() }) {
        return Ok(TransformResult::default());
    }
    compile(ctx, options)
}

fn compile(ctx: &mut AstCtx, options: PluginOptions) -> Result<TransformResult, &'static str> {
    let model = swc_next_ecma_semantic::analyze(&*ctx, Default::default()).semantic;
    // SAFETY: Scope and node handles are all read from this model's own AST.
    let model_ast = unsafe { model.ctx().ast() };
    let scope = scope::scope_info(model_ast, model.semantic());
    let free_names = free_reference_names(model_ast, model.semantic());
    let is_module = model_ast.is_module();
    let program_require_bound = scope.scopes[scope.program_scope.0 as usize]
        .bindings
        .contains_key("require");
    let rewrite_symbol = !options.no_emit && convert::has_binding_name(model_ast, "Symbol");
    // SAFETY: Conversion only appends nodes and publishes handles from this AST.
    let ast = unsafe { ctx.ast_mut() };
    let mut bridge = convert::Context::new(ast);
    let file = bridge.file()?;
    let no_emit = options.no_emit;
    let result = compile_program(file, scope.clone(), options);
    let diagnostics = diagnostics::compile_result_to_diagnostics(&result, no_emit);
    let mut changed = false;
    let events = match result {
        CompileResult::Success {
            ast,
            events,
            renames,
            ..
        } => {
            if !no_emit
                && let Some(file) = ast
                && !renames.iter().any(|rename| {
                    bridge.has_binding_name(&rename.renamed) || free_names.contains(&rename.renamed)
                })
                && !top_level_binding_names(&file)
                    .iter()
                    .any(|name| free_names.contains(name))
                && !(program_require_bound && !is_module && has_cjs_runtime_require(&file))
            {
                bridge.replace(&file)?;
                changed = true;
                rename::apply_renames(ctx, &scope, &renames);
                if rewrite_symbol {
                    rewrite_builtin_symbol(ctx);
                }
                comments::preserve_anchors(ctx);
            }
            events
        }
        CompileResult::Error { events, .. } => events,
    };
    Ok(TransformResult {
        changed,
        diagnostics,
        events,
    })
}

// None: no possible candidate. Some(true): verify that any `using` is live.
fn prefilter(ast: &Ast, options: &PluginOptions) -> Option<bool> {
    let mut candidate = !matches!(options.compilation_mode.as_str(), "infer" | "annotation");
    let mut maybe_using = false;
    for (id, &kind) in ast.node_kinds().iter_enumerated() {
        match kind {
            NodeKind::JsxElement | NodeKind::JsxFragment => candidate = true,
            NodeKind::VariableDeclaration => {
                if let NodeKindData::VariableDeclaration(d) = ast.kind_data(id)
                    && matches!(d.kind(ast), VariableKind::Using | VariableKind::AwaitUsing)
                {
                    maybe_using = true;
                }
            }
            NodeKind::Directive if !candidate => {
                if let NodeKindData::Directive(d) = ast.kind_data(id) {
                    let s = ast.get_utf8(d.value(ast));
                    candidate =
                        matches!(s, "use memo" | "use forget") || s.starts_with("use memo if(")
                }
            }
            NodeKind::IdentifierReference | NodeKind::IdentifierName if !candidate => {
                let name = match ast.kind_data(id) {
                    NodeKindData::IdentifierReference(n) => n.name(ast),
                    NodeKindData::IdentifierName(n) => n.name(ast),
                    _ => unreachable!(),
                };
                candidate = react_compiler_hir::environment::is_hook_name(ast.get_utf8(name));
            }
            _ => {}
        }
    }
    candidate.then_some(maybe_using)
}

fn is_optional_chain(expr: swc_next_ecma_ast::Expr, ast: &Ast) -> bool {
    use swc_next_ecma_ast::ExprData;
    match ast.expr_data(expr) {
        ExprData::ChainExpression(_) => true,
        ExprData::MemberExpression(m) => m.optional(ast) || is_optional_chain(m.object(ast), ast),
        ExprData::CallExpression(c) => c.optional(ast) || is_optional_chain(c.callee(ast), ast),
        ExprData::ParenthesizedExpression(p) => is_optional_chain(p.expression(ast), ast),
        ExprData::TsAsExpression(t) => is_optional_chain(t.expression(ast), ast),
        ExprData::TsSatisfiesExpression(t) => is_optional_chain(t.expression(ast), ast),
        ExprData::TsTypeAssertion(t) => is_optional_chain(t.expression(ast), ast),
        ExprData::TsNonNullExpression(t) => is_optional_chain(t.expression(ast), ast),
        ExprData::TsInstantiationExpression(t) => is_optional_chain(t.expression(ast), ast),
        _ => false,
    }
}

fn is_parenthesized_optional_callee(callee: swc_next_ecma_ast::Expr, ast: &Ast) -> bool {
    use swc_next_ecma_ast::ExprData;
    match ast.expr_data(callee) {
        ExprData::ParenthesizedExpression(p) => is_optional_chain(p.expression(ast), ast),
        ExprData::TsAsExpression(t) => is_parenthesized_optional_callee(t.expression(ast), ast),
        ExprData::TsSatisfiesExpression(t) => {
            is_parenthesized_optional_callee(t.expression(ast), ast)
        }
        ExprData::TsTypeAssertion(t) => is_parenthesized_optional_callee(t.expression(ast), ast),
        ExprData::TsNonNullExpression(t) => {
            is_parenthesized_optional_callee(t.expression(ast), ast)
        }
        ExprData::TsInstantiationExpression(t) => {
            is_parenthesized_optional_callee(t.expression(ast), ast)
        }
        _ => false,
    }
}

fn chain_has_unsafe_tail(mut expr: swc_next_ecma_ast::Expr, ast: &Ast) -> bool {
    use swc_next_ecma_ast::ExprData;
    let mut non_optional_member_outer = false;
    loop {
        match ast.expr_data(expr) {
            ExprData::MemberExpression(m) => {
                if m.optional(ast) {
                    if non_optional_member_outer {
                        return true;
                    }
                } else {
                    non_optional_member_outer = true;
                }
                expr = m.object(ast);
            }
            ExprData::CallExpression(c) => {
                if c.optional(ast) && non_optional_member_outer {
                    return true;
                }
                expr = c.callee(ast);
            }
            ExprData::TsNonNullExpression(t) => expr = t.expression(ast),
            ExprData::TsInstantiationExpression(t) => expr = t.expression(ast),
            _ => return false,
        }
    }
}

fn has_unsafe_optional_chain(ast: &Ast) -> bool {
    for (id, &kind) in ast.node_kinds().iter_enumerated() {
        if kind != NodeKind::ChainExpression {
            continue;
        }
        let NodeKindData::ChainExpression(chain) = ast.kind_data(id) else {
            unreachable!()
        };
        if chain_has_unsafe_tail(chain.expression(ast), ast) {
            return true;
        }
    }
    false
}

fn is_sequence_expression(expr: swc_next_ecma_ast::Expr, ast: &Ast) -> bool {
    use swc_next_ecma_ast::ExprData;
    match ast.expr_data(expr) {
        ExprData::SequenceExpression(_) => true,
        ExprData::ParenthesizedExpression(p) => is_sequence_expression(p.expression(ast), ast),
        ExprData::TsAsExpression(t) => is_sequence_expression(t.expression(ast), ast),
        ExprData::TsSatisfiesExpression(t) => is_sequence_expression(t.expression(ast), ast),
        ExprData::TsTypeAssertion(t) => is_sequence_expression(t.expression(ast), ast),
        ExprData::TsNonNullExpression(t) => is_sequence_expression(t.expression(ast), ast),
        ExprData::TsInstantiationExpression(t) => is_sequence_expression(t.expression(ast), ast),
        _ => false,
    }
}

fn is_member_expression(expr: swc_next_ecma_ast::Expr, ast: &Ast) -> bool {
    use swc_next_ecma_ast::ExprData;
    match ast.expr_data(expr) {
        ExprData::MemberExpression(_) | ExprData::ChainExpression(_) => true,
        ExprData::ParenthesizedExpression(p) => is_member_expression(p.expression(ast), ast),
        ExprData::TsAsExpression(t) => is_member_expression(t.expression(ast), ast),
        ExprData::TsSatisfiesExpression(t) => is_member_expression(t.expression(ast), ast),
        ExprData::TsTypeAssertion(t) => is_member_expression(t.expression(ast), ast),
        ExprData::TsNonNullExpression(t) => is_member_expression(t.expression(ast), ast),
        ExprData::TsInstantiationExpression(t) => is_member_expression(t.expression(ast), ast),
        _ => false,
    }
}

fn free_reference_names(
    ast: &Ast,
    semantic: &swc_next_ecma_semantic::Semantic,
) -> rustc_hash::FxHashSet<String> {
    let mut names = rustc_hash::FxHashSet::default();
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        // The compiler's value-only scope omits type-only bindings. A
        // reference resolved by the semantic model is still bound.
        if reference.symbol.is_some() {
            continue;
        }
        let name = match ast.kind_data(reference.node) {
            NodeKindData::IdentifierReference(ident) => ident.name(ast),
            NodeKindData::JsxIdentifier(ident) => ident.name(ast),
            _ => continue,
        };
        names.insert(ast.get_utf8(name).to_string());
    }
    names
}

fn has_cjs_runtime_require(file: &react_compiler_ast::File) -> bool {
    use react_compiler_ast::{expressions::Expression, statements::Statement};
    for stmt in &file.program.body {
        let Statement::VariableDeclaration(var) = stmt else {
            continue;
        };
        for declarator in &var.declarations {
            let Some(init) = &declarator.init else {
                continue;
            };
            let Expression::CallExpression(call) = &**init else {
                continue;
            };
            if call.base.node_id.is_some() {
                continue;
            }
            let Expression::Identifier(callee) = &*call.callee else {
                continue;
            };
            if callee.name == "require" {
                return true;
            }
        }
    }
    false
}

fn top_level_binding_names(file: &react_compiler_ast::File) -> rustc_hash::FxHashSet<String> {
    use react_compiler_ast::{
        declarations::{Declaration, ExportDefaultDecl, ImportSpecifier},
        patterns::PatternLike,
        statements::Statement,
    };
    fn pattern_names(pattern: &PatternLike, names: &mut rustc_hash::FxHashSet<String>) {
        match pattern {
            PatternLike::Identifier(ident) => {
                names.insert(ident.name.clone());
            }
            PatternLike::ObjectPattern(pattern) => {
                for prop in &pattern.properties {
                    match prop {
                        react_compiler_ast::patterns::ObjectPatternProperty::ObjectProperty(p) => {
                            pattern_names(&p.value, names)
                        }
                        react_compiler_ast::patterns::ObjectPatternProperty::RestElement(r) => {
                            pattern_names(&r.argument, names)
                        }
                    }
                }
            }
            PatternLike::ArrayPattern(pattern) => {
                for element in pattern.elements.iter().flatten() {
                    pattern_names(element, names);
                }
            }
            PatternLike::AssignmentPattern(pattern) => pattern_names(&pattern.left, names),
            PatternLike::RestElement(pattern) => pattern_names(&pattern.argument, names),
            _ => {}
        }
    }
    fn declaration_names(decl: &Declaration, names: &mut rustc_hash::FxHashSet<String>) {
        match decl {
            Declaration::FunctionDeclaration(func) => {
                if let Some(id) = &func.id {
                    names.insert(id.name.clone());
                }
            }
            Declaration::ClassDeclaration(class) => {
                if let Some(id) = &class.id {
                    names.insert(id.name.clone());
                }
            }
            Declaration::VariableDeclaration(var) => {
                for declarator in &var.declarations {
                    pattern_names(&declarator.id, names);
                }
            }
            _ => {}
        }
    }
    let mut names = rustc_hash::FxHashSet::default();
    for stmt in &file.program.body {
        match stmt {
            Statement::ImportDeclaration(import) => {
                for specifier in &import.specifiers {
                    let local = match specifier {
                        ImportSpecifier::ImportSpecifier(s) => &s.local,
                        ImportSpecifier::ImportDefaultSpecifier(s) => &s.local,
                        ImportSpecifier::ImportNamespaceSpecifier(s) => &s.local,
                    };
                    names.insert(local.name.clone());
                }
            }
            Statement::VariableDeclaration(var) => {
                for declarator in &var.declarations {
                    pattern_names(&declarator.id, &mut names);
                }
            }
            Statement::FunctionDeclaration(func) => {
                if let Some(id) = &func.id {
                    names.insert(id.name.clone());
                }
            }
            Statement::ClassDeclaration(class) => {
                if let Some(id) = &class.id {
                    names.insert(id.name.clone());
                }
            }
            Statement::ExportNamedDeclaration(export) => {
                if let Some(decl) = &export.declaration {
                    declaration_names(decl, &mut names);
                }
            }
            Statement::ExportDefaultDeclaration(export) => match &*export.declaration {
                ExportDefaultDecl::FunctionDeclaration(func) => {
                    if let Some(id) = &func.id {
                        names.insert(id.name.clone());
                    }
                }
                ExportDefaultDecl::ClassDeclaration(class) => {
                    if let Some(id) = &class.id {
                        names.insert(id.name.clone());
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    names
}

fn has_identifier_name(ast: &Ast, name: &str) -> bool {
    fn jsx_object_root_is(
        ast: &Ast,
        object: swc_next_ecma_ast::JsxMemberExpressionObject,
        name: &str,
    ) -> bool {
        use swc_next_ecma_ast::JsxMemberExpressionObjectData as D;
        match ast.jsx_member_expression_object_data(object) {
            D::JsxIdentifier(ident) => ast.get_utf8(ident.name(ast)) == name,
            D::JsxMemberExpression(member) => jsx_object_root_is(ast, member.object(ast), name),
        }
    }
    fn jsx_tag_root_is(ast: &Ast, tag: swc_next_ecma_ast::JsxElementName, name: &str) -> bool {
        use swc_next_ecma_ast::JsxElementNameData as D;
        match ast.jsx_element_name_data(tag) {
            D::JsxIdentifier(ident) => ast.get_utf8(ident.name(ast)) == name,
            D::JsxMemberExpression(member) => jsx_object_root_is(ast, member.object(ast), name),
            D::JsxNamespacedName(_) => false,
        }
    }
    for (id, &kind) in ast.node_kinds().iter_enumerated() {
        match kind {
            NodeKind::IdentifierReference => {
                if let NodeKindData::IdentifierReference(ident) = ast.kind_data(id)
                    && ast.get_utf8(ident.name(ast)) == name
                {
                    return true;
                }
            }
            NodeKind::BindingIdentifier => {
                if let NodeKindData::BindingIdentifier(ident) = ast.kind_data(id)
                    && ast.get_utf8(ident.name(ast)) == name
                {
                    return true;
                }
            }
            NodeKind::JsxOpeningElement => {
                if let NodeKindData::JsxOpeningElement(element) = ast.kind_data(id)
                    && jsx_tag_root_is(ast, element.name(ast), name)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn rewrite_builtin_symbol(ctx: &mut AstCtx) {
    use swc_next_ecma_ast::{
        DUMMY_SP, Expr, ExprData, PropertyKey, PropertyKeyData, VisitMut, VisitMutWith,
    };
    struct Rewrite<'s, 'a> {
        ast: &'s mut Ast<'a>,
    }
    impl<'a> VisitMut<'a> for Rewrite<'_, 'a> {
        fn ast(&mut self) -> &mut Ast<'a> {
            self.ast
        }
        fn visit_mut_expr(&mut self, expr: Expr) -> Option<Expr> {
            expr.visit_mut_children_with(self);
            let ExprData::MemberExpression(member) = self.ast.expr_data(expr) else {
                return None;
            };
            if member.computed(self.ast) {
                return None;
            }
            let is_for = matches!(
                self.ast.property_key_data(member.property(self.ast)),
                PropertyKeyData::IdentifierName(prop)
                    if self.ast.get_utf8(prop.name(self.ast)) == "for"
            );
            let object = member.object(self.ast);
            let is_symbol = matches!(
                self.ast.expr_data(object),
                ExprData::IdentifierReference(ident)
                    if self.ast.get_utf8(ident.name(self.ast)) == "Symbol"
                        && self.ast.span(ident.node_id()).is_dummy()
            );
            if !is_for || !is_symbol {
                return None;
            }
            let global_this_name = self.ast.add_utf8("globalThis");
            let global_this = self.ast.identifier_reference(DUMMY_SP, global_this_name);
            let symbol_name = self.ast.add_utf8("Symbol");
            let symbol = self.ast.identifier_name(DUMMY_SP, symbol_name);
            let object = self.ast.expr_member_expression(
                DUMMY_SP,
                Expr::IdentifierReference(global_this),
                PropertyKey::IdentifierName(symbol),
                false,
                false,
            );
            member.set_object(self.ast, object);
            None
        }
    }
    // SAFETY: rewrite only appends new identifier/member nodes.
    let ast = unsafe { ctx.ast_mut() };
    ast.root_program().visit_mut_with(&mut Rewrite { ast });
}

fn has_parenthesized_optional_call(ast: &Ast) -> bool {
    for (id, &kind) in ast.node_kinds().iter_enumerated() {
        if kind != NodeKind::CallExpression {
            continue;
        }
        let NodeKindData::CallExpression(call) = ast.kind_data(id) else {
            unreachable!()
        };
        if is_parenthesized_optional_callee(call.callee(ast), ast)
            || (call.optional(ast) && is_sequence_expression(call.callee(ast), ast))
        {
            return true;
        }
    }
    for (id, &kind) in ast.node_kinds().iter_enumerated() {
        if kind != NodeKind::TaggedTemplateExpression {
            continue;
        }
        let NodeKindData::TaggedTemplateExpression(tagged) = ast.kind_data(id) else {
            unreachable!()
        };
        if is_member_expression(tagged.tag(ast), ast)
            || is_sequence_expression(tagged.tag(ast), ast)
        {
            return true;
        }
    }
    false
}

// Earlier plugins may have replaced a `using` declaration, leaving its old
// node in the arena. Only a declaration reachable from the root is a bailout.
fn has_live_using(ast: &Ast) -> bool {
    use swc_next_ecma_ast::{VariableDeclaration, Visit, VisitWith};
    struct Using<'s, 'a> {
        ast: &'s Ast<'a>,
        found: bool,
    }
    impl<'a> Visit<'a> for Using<'_, 'a> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }
        fn visit_variable_declaration(&mut self, v: VariableDeclaration) {
            if matches!(
                v.kind(self.ast),
                VariableKind::Using | VariableKind::AwaitUsing
            ) {
                self.found = true
            } else if !self.found {
                v.visit_children_with(self)
            }
        }
    }
    let mut visitor = Using { ast, found: false };
    ast.root_program().visit_with(&mut visitor);
    visitor.found
}

/// Collect lint diagnostics without changing the program.
pub fn lint(
    ctx: &mut AstCtx,
    mut options: PluginOptions,
) -> Result<Vec<diagnostics::DiagnosticMessage>, &'static str> {
    options.no_emit = true;
    Ok(transform(ctx, options)?.diagnostics)
}

#[cfg(target_arch = "wasm32")]
swc_next_ecma_ast::wasm_plugin!(compile_wasm);

#[cfg(target_arch = "wasm32")]
fn compile_wasm<'a>(
    _: &'a swc_next_allocator::Allocator,
    _: &swc_next_ecma_ast::wasm_plugin::Metadata,
    ctx: &mut AstCtx<'a>,
    _: &mut swc_next_ecma_ast::wasm_plugin::DiagnosticCollector,
) {
    let raw = swc_next_ecma_ast::wasm_plugin::get();
    let options = if raw.is_empty() {
        default_plugin_options()
    } else {
        serde_json::from_str(raw).unwrap_or_else(|_| default_plugin_options())
    };
    // The guest ABI does not surface transform errors. A conversion error
    // leaves the program unchanged; Rust callers can inspect `transform`.
    let _ = transform(ctx, options);
}
