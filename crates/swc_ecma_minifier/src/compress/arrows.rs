//! Shortens arrow functions and eligible object methods and IIFEs (`arrows`).
//!
//! ```js
//! // Before
//! const obj = { f(x) { return x + 1; } };
//! (function (a) { return a * 2; })(x);
//!
//! // After
//! const obj = { f: (x) => x + 1 };
//! ((a) => a * 2)(x);
//! ```

use swc_next_ecma_ast::{
    Argument, ArrayPattern, ArrowFunctionBody, ArrowFunctionBodyData, ArrowFunctionExpression,
    AssignmentTarget, Ast, AstUtf8, BindingIdentifier, BindingPattern, BindingPatternData,
    CallExpression, Class, ClassElement, ClassElementData, Decl, Expr, ExprData,
    FormalParameterItem, FormalParameterItemData, FormalParameterPattern,
    FormalParameterPatternData, FormalParameters, Function, GetSpan, IdentifierReference,
    MetaProperty, NodeId, NodeKindData, ObjectPattern, ObjectProperty, ObjectPropertyKind,
    PropertyKey, PropertyKeyData, PropertyKind, Stmt, Super, ThisExpression, Visit, VisitWith,
};

use super::{Compressor, value::skip_parentheses_data};
use crate::id_set::SmallNodeSet;

/// Replaces a method of an object literal that only returns a value with an
/// arrow function, as in `{ a(b) { return b; } }` to `{ a: (b) => b }`, when
/// the method does not read `this`, `arguments`, `super`, or `new.target`,
/// including through direct `eval`. An arrow takes these from its surroundings. The
/// arrow function gets the name of the key too. `__proto__` keeps its
/// method, because `__proto__: a` sets the prototype.
pub(super) fn method_to_arrow(ast: &mut Ast<'_>, property: ObjectProperty, target: u16) {
    if !property.method(ast) || property.kind(ast) != PropertyKind::Init {
        return;
    }
    let key = property.key(ast);
    let proto = match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(name) => ast.get_utf8(name.name(ast)) == "__proto__",
        PropertyKeyData::Expr(expr) if !property.computed(ast) => {
            matches!(ast.expr_data(expr), ExprData::StringLiteral(literal)
                if ast.get_wtf8(literal.value(ast)).as_bytes() == b"__proto__")
        }
        _ => false,
    };
    if proto {
        return;
    }
    let ExprData::Function(function) = ast.expr_data(property.value(ast)) else {
        return;
    };
    if function.generator(ast)
        || function.id(ast).is_some()
        || (function.r#async(ast) && target < 2017)
    {
        return;
    }
    let body = function.body(ast);
    let statements = body.body(ast);
    if !body.directives(ast).is_empty() || statements.len() != 1 {
        return;
    }
    let Some(NodeKindData::ReturnStatement(statement)) = statements
        .get_node(ast, 0)
        .map(|statement| ast.kind_data(statement.node_id()))
    else {
        return;
    };
    let Some(value) = statement.argument(ast) else {
        return;
    };
    let mut finder = FunctionContext { ast, found: false };
    function.visit_with(&mut finder);
    if finder.found {
        return;
    }
    let span = function.span(ast);
    let r#async = function.r#async(ast);
    let params = function.params(ast);
    let arrow = ast.expr_arrow_function_expression(
        span,
        true,
        r#async,
        None,
        params,
        None,
        ArrowFunctionBody::Expr(value),
    );
    property.set_value(ast, arrow);
    property.set_method(ast, false);
}

/// Finds reads of `this`, `arguments`, `super`, `new.target`, and direct `eval` calls,
/// also in nested functions and classes, which is conservative. Also finds
/// the names `await` and `yield`, which are keywords in an arrow function
/// or a returned value in an async function or a generator.
struct FunctionContext<'a, 'b> {
    ast: &'b Ast<'a>,
    found: bool,
}

impl<'a> Visit<'a> for FunctionContext<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_decl(&mut self, node: Decl) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        self.found = true;
    }

    #[inline]
    fn visit_super(&mut self, _node: Super) {
        self.found = true;
    }

    #[inline]
    fn visit_meta_property(&mut self, _node: MetaProperty) {
        self.found = true;
    }

    #[inline]
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.found {
            return;
        }
        if crate::dynamic::direct_eval(self.ast, node).is_some() {
            self.found = true;
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if !self.found {
            let name = node.name(self.ast);
            if matches!(name.len(), 5 | 9)
                && matches!(self.ast.get_utf8(name), "arguments" | "await" | "yield")
            {
                self.found = true;
            }
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.found {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.found = true;
            }
        }
    }
}

/// Finds reads of `this`, `arguments`, `super`, `new.target`, direct `eval`,
/// and the names `await` and `yield` in a function's own context, stopping at
/// nested non-arrow `Function` boundaries, class member bodies, and already
/// verified converted arrows.
struct ArrowContext<'a, 'b> {
    ast: &'b Ast<'a>,
    root: NodeId,
    converted_arrows: &'b SmallNodeSet,
    found: bool,
}

impl<'a> Visit<'a> for ArrowContext<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_decl(&mut self, node: Decl) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
        if !self.found {
            node.visit_children_with(self);
        }
    }
    fn visit_function(&mut self, node: Function) {
        if self.found || node.node_id() != self.root {
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if self.found || self.converted_arrows.contains(node.node_id()) {
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_class(&mut self, node: Class) {
        if self.found {
            return;
        }
        let ast = self.ast;
        for id in node.decorators(ast).iter() {
            ast.get_node_in_sub_range(id).visit_with(self);
            if self.found {
                return;
            }
        }
        if let Some(super_class) = node.super_class(ast) {
            super_class.visit_with(self);
            if self.found {
                return;
            }
        }
        for id in node.body(ast).body(ast).iter() {
            if self.found {
                return;
            }
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    for id in method.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                        if self.found {
                            return;
                        }
                    }
                    if method.computed(ast) {
                        method.key(ast).visit_with(self);
                    }
                }
                ClassElementData::PropertyDefinition(property) => {
                    for id in property.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                        if self.found {
                            return;
                        }
                    }
                    if property.computed(ast) {
                        property.key(ast).visit_with(self);
                    }
                }
                ClassElementData::StaticBlock(_)
                | ClassElementData::TsMethodDefinition(_)
                | ClassElementData::TsIndexSignature(_) => {}
            }
            if self.found {
                return;
            }
        }
    }

    #[inline]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        self.found = true;
    }

    #[inline]
    fn visit_super(&mut self, _node: Super) {
        self.found = true;
    }

    #[inline]
    fn visit_meta_property(&mut self, _node: MetaProperty) {
        self.found = true;
    }

    #[inline]
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.found {
            return;
        }
        if crate::dynamic::direct_eval(self.ast, node).is_some() {
            self.found = true;
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if !self.found {
            let name = node.name(self.ast);
            if matches!(name.len(), 5 | 9)
                && matches!(self.ast.get_utf8(name), "arguments" | "await" | "yield")
            {
                self.found = true;
            }
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.found {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.found = true;
            }
        }
    }
}

/// Whether `params` binds any parameter name more than once (allowed in
/// non-strict `function`, but an early `SyntaxError` in arrow functions).
fn has_duplicate_params(ast: &Ast<'_>, params: FormalParameters) -> bool {
    let items = params.items(ast);
    let rest = params.rest(ast);
    if rest.is_none() {
        let len = items.len();
        if len == 0 {
            return false;
        }
        if len == 1
            && let Some(item) = items.get_node(ast, 0)
            && matches!(
                ast.formal_parameter_item_data(item),
                FormalParameterItemData::FormalParameter(param)
                    if matches!(
                        ast.formal_parameter_pattern_data(param.pattern(ast)),
                        FormalParameterPatternData::BindingIdentifier(_)
                    )
            )
        {
            return false;
        }
        if len == 2
            && let (Some(a), Some(b)) = (items.get_node(ast, 0), items.get_node(ast, 1))
            && let (
                FormalParameterItemData::FormalParameter(pa),
                FormalParameterItemData::FormalParameter(pb),
            ) = (
                ast.formal_parameter_item_data(a),
                ast.formal_parameter_item_data(b),
            )
            && let (
                FormalParameterPatternData::BindingIdentifier(ba),
                FormalParameterPatternData::BindingIdentifier(bb),
            ) = (
                ast.formal_parameter_pattern_data(pa.pattern(ast)),
                ast.formal_parameter_pattern_data(pb.pattern(ast)),
            )
        {
            let na = ba.name(ast);
            let nb = bb.name(ast);
            return na == nb || (na.len() == nb.len() && ast.get_utf8(na) == ast.get_utf8(nb));
        }
    }
    let mut names = ParamNames::new(ast.empty_utf8());
    for id in items.iter() {
        if let FormalParameterItemData::FormalParameter(param) =
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(id))
            && collect_formal_param_names(ast, param.pattern(ast), &mut names)
        {
            return true;
        }
    }
    if let Some(rest) = rest
        && collect_formal_param_names(ast, rest.argument(ast), &mut names)
    {
        return true;
    }
    false
}

struct ParamNames {
    inline: [AstUtf8; 8],
    len: usize,
    spill: Vec<AstUtf8>,
}

impl ParamNames {
    #[inline]
    fn new(empty: AstUtf8) -> Self {
        Self {
            inline: [empty; 8],
            len: 0,
            spill: Vec::new(),
        }
    }

    #[inline]
    fn push(&mut self, ast: &Ast<'_>, id: AstUtf8) -> bool {
        let slice = if self.spill.is_empty() {
            &self.inline[..self.len]
        } else {
            &self.spill
        };
        let len = id.len();
        for &existing in slice {
            if existing == id
                || (existing.len() == len && ast.get_utf8(existing) == ast.get_utf8(id))
            {
                return true;
            }
        }
        if self.spill.is_empty() {
            if self.len < self.inline.len() {
                self.inline[self.len] = id;
                self.len += 1;
                return false;
            }
            self.spill.reserve(16);
            self.spill.extend_from_slice(&self.inline);
        }
        self.spill.push(id);
        false
    }
}

fn collect_formal_param_names(
    ast: &Ast<'_>,
    pattern: FormalParameterPattern,
    names: &mut ParamNames,
) -> bool {
    match ast.formal_parameter_pattern_data(pattern) {
        FormalParameterPatternData::BindingIdentifier(binding) => {
            names.push(ast, binding.name(ast))
        }
        FormalParameterPatternData::ArrayPattern(pattern) => {
            collect_array_pattern_names(ast, pattern, names)
        }
        FormalParameterPatternData::ObjectPattern(pattern) => {
            collect_object_pattern_names(ast, pattern, names)
        }
    }
}

fn collect_binding_pattern_names(
    ast: &Ast<'_>,
    pattern: BindingPattern,
    names: &mut ParamNames,
) -> bool {
    match ast.binding_pattern_data(pattern) {
        BindingPatternData::BindingIdentifier(binding) => names.push(ast, binding.name(ast)),
        BindingPatternData::AssignmentPattern(pattern) => {
            collect_binding_pattern_names(ast, pattern.left(ast), names)
        }
        BindingPatternData::BindingRestElement(rest) => {
            collect_binding_pattern_names(ast, rest.argument(ast), names)
        }
        BindingPatternData::ArrayPattern(pattern) => {
            collect_array_pattern_names(ast, pattern, names)
        }
        BindingPatternData::ObjectPattern(pattern) => {
            collect_object_pattern_names(ast, pattern, names)
        }
        BindingPatternData::SimpleAssignmentTarget(_) => false,
    }
}

fn collect_array_pattern_names(
    ast: &Ast<'_>,
    pattern: ArrayPattern,
    names: &mut ParamNames,
) -> bool {
    for id in pattern.elements(ast).iter() {
        if let Some(element) = ast.get_node_in_sub_range(id)
            && collect_binding_pattern_names(ast, element, names)
        {
            return true;
        }
    }
    if let Some(rest) = pattern.rest(ast)
        && collect_binding_pattern_names(ast, rest.argument(ast), names)
    {
        return true;
    }
    false
}

fn collect_object_pattern_names(
    ast: &Ast<'_>,
    pattern: ObjectPattern,
    names: &mut ParamNames,
) -> bool {
    for id in pattern.properties(ast).iter() {
        let property = ast.get_node_in_sub_range(id);
        if collect_binding_pattern_names(ast, property.value(ast), names) {
            return true;
        }
    }
    if let Some(rest) = pattern.rest(ast)
        && collect_binding_pattern_names(ast, rest.argument(ast), names)
    {
        return true;
    }
    false
}

/// Replaces the block body of an arrow function that only returns a value
/// with the value, as in `() => { return a; }` to `() => a`.
pub(super) fn concise_arrow_body(ast: &mut Ast<'_>, node: ArrowFunctionExpression) {
    if node.expression(ast) {
        return;
    }
    let ArrowFunctionBodyData::FunctionBody(body) = ast.arrow_function_body_data(node.body(ast))
    else {
        return;
    };
    let statements = body.body(ast);
    if !body.directives(ast).is_empty() || statements.len() != 1 {
        return;
    }
    let Some(statement) = statements.get_node(ast, 0) else {
        return;
    };
    let NodeKindData::ReturnStatement(statement) = ast.kind_data(statement.node_id()) else {
        return;
    };
    let Some(value) = statement.argument(ast) else {
        return;
    };
    node.set_expression(ast, true);
    node.set_body(ast, ArrowFunctionBody::Expr(value));
}

impl Compressor {
    /// Shortens a non-escaping immediately invoked function expression to arrow
    /// syntax when its body does not depend on `this`, `arguments`, `super`,
    /// `new.target`, direct `eval`, `await`/`yield` names, or duplicate
    /// parameter names (`#1349`).
    pub(super) fn iife_to_arrow(
        &mut self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        known_clean: bool,
    ) {
        let (_, callee_data) = skip_parentheses_data(ast, call.callee(ast));
        let ExprData::Function(function) = callee_data else {
            return;
        };
        if function.id(ast).is_some()
            || function.generator(ast)
            || (function.r#async(ast) && self.options.target < 2017)
        {
            return;
        }
        let params = function.params(ast);
        if has_duplicate_params(ast, params) {
            return;
        }
        if known_clean {
            debug_assert!({
                let mut finder = ArrowContext {
                    ast,
                    root: function.node_id(),
                    converted_arrows: &self.converted_arrows,
                    found: false,
                };
                function.visit_with(&mut finder);
                !finder.found
            });
        } else {
            let mut finder = ArrowContext {
                ast,
                root: function.node_id(),
                converted_arrows: &self.converted_arrows,
                found: false,
            };
            function.visit_with(&mut finder);
            if finder.found {
                return;
            }
        }
        let span = function.span(ast);
        let r#async = function.r#async(ast);
        let body = function.body(ast);
        let arrow = ast.arrow_function_expression(
            span,
            false,
            r#async,
            None,
            params,
            None,
            ArrowFunctionBody::FunctionBody(body),
        );
        concise_arrow_body(ast, arrow);
        self.converted_arrows.insert(arrow.node_id());
        call.set_callee(ast, Expr::ArrowFunctionExpression(arrow));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_stable, no_mangle};
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn arrow_iife_conversion() {
        let opts = no_mangle();
        let es5 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 5,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let es2016 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2016,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let es2017 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2017,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let out = minify_stable(
            "function f(value){return function(x){try{return read(x)}catch(error){return recover(error)}}(value)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(value){return(x=>{try{return read(x)}catch(error){return recover(error)}})(value)}"
        );

        let out = minify_stable(
            "function f(value){return function(x){try{return read(x)}catch(error){return recover(error)}}(value)}",
            &es5,
        );
        assert_eq!(
            out,
            "function f(value){return function(x){try{return read(x)}catch(error){return recover(error)}}(value)}"
        );

        let out = minify_stable("!function(){try{a()}catch(e){b(e)}}();", &opts);
        assert_eq!(out, "(()=>{try{a()}catch(e){b(e)}})();");

        let out = minify_stable(
            "function f(){return function(x){return this.v+x}(get())}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable(
            "function f(){return function(x){return arguments[0]+x}(get())}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable(
            "function f(){return function(){return new.target}()}",
            &opts,
        );
        assert!(out.contains("function()"));

        let out = minify_stable(
            "function f(){return function(x){return eval(x)}(get())}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable("function f(){return function*(x){yield x}(get())}", &opts);
        assert!(out.contains("function*(x)"));

        let out = minify_stable(
            "function f(){return function g(x){return g(x)}(get())}",
            &opts,
        );
        assert!(out.contains("function g(x)"));

        let out = minify_stable(
            "function f(){return new(function(x){return{x}})(get())}",
            &opts,
        );
        assert!(out.contains("function(x)") && !out.contains("=>"));

        let out = minify_stable(
            "function f(){return function(a,a){try{return a}catch(e){return e}}(first(),second())}",
            &opts,
        );
        assert!(out.contains("function(a,a)"));

        let out = minify_stable(
            "function f(v){return async function(x){return await read(x)}(v)}",
            &es2016,
        );
        assert!(out.contains("async function(x)"));

        let out = minify_stable(
            "function f(v){return async function(x){return await read(x)}(v)}",
            &es2017,
        );
        assert_eq!(out, "function f(v){return(async x=>await read(x))(v)}");

        let out = minify_stable(
            "function f(v){return function(x){try{return function(){return this.a}}catch(e){return x}}(v)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(v){return(x=>{try{return function(){return this.a}}catch{return x}})(v)}"
        );

        let out = minify_stable(
            "function f(c){return c?(function g(){return{m:function(){return this.a}}})():null}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(c){return c?{m:function(){return this.a}}:null}"
        );

        let out = minify_stable(
            "function f(v){function g(x){try{return()=>this.a+x}catch(e){return e}}return g(v)}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable(
            "function f(v){function g(x){try{return read(this,x)}catch(e){return e}}return g(v)}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable(
            "function f(v){function g(x){try{return read(x)}catch(e){return e}}return g(v)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(v){return(x=>{try{return read(x)}catch(e){return e}})(v)}"
        );

        let out = minify_stable(
            "function f(o){return function(){try{for(var arguments in o)use(arguments)}catch(e){return e}}()}",
            &opts,
        );
        assert!(out.contains("function()"));
    }
}
