/// SWC's `class_properties::Config`. All flags default to `false`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Config {
    /// Represent private members as ordinary properties instead of WeakMaps
    /// and WeakSets.
    pub private_as_properties: bool,
    /// Assign public fields rather than defining them.
    pub set_public_fields: bool,
    /// Assume a class's superclass does not change.
    pub constant_super: bool,
    /// Assume values cannot be the special `document.all` object.
    pub no_document_all: bool,
    /// Assume property getters have no side effects.
    ///
    /// The singular spelling follows SWC's class-properties configuration.
    pub pure_getter: bool,
}

use crate::common::{
    TraverseCtx, build as b, constructor, resolver::context::Resolver,
    super_field::SuperFieldAccessFolder,
};
use crate::es2022::temporary_vars::{
    ScopedVisitor, TempScope, visit_arrow_body, visit_mut_temp_scopes,
};
use class_name_tdz::ClassNameTdzFolder;
use member_init::{MemberInit, MemberInitRecord, PrivAccessor, PrivMethod, PrivProp, PubProp};
use private_field::{Private, PrivateKind, PrivateRecord};
use rustc_hash::FxHashMap;
use std::mem;
use swc_next_ecma_ast::*;
use this_in_static::{NewTargetInProp, ThisInStaticFolder};
use used_name::UsedNameCollector;

mod class_name_tdz;
mod member_init;
mod private_field;
mod this_in_static;
mod used_name;

#[derive(Default)]
struct ClassExtra {
    vars: Vec<VariableDeclarator>,
    lets: Vec<VariableDeclarator>,
    stmts: Vec<Stmt>,
}
impl ClassExtra {
    fn is_empty(&self) -> bool {
        self.vars.is_empty() && self.lets.is_empty() && self.stmts.is_empty()
    }

    fn prepend_with(self, ast: &mut Ast<'_>, stmts: Vec<Stmt>) -> Vec<Stmt> {
        let mut output = Vec::new();
        if !self.lets.is_empty() {
            output.push(b::declaration(ast, VariableKind::Let, self.lets));
        }
        if !self.vars.is_empty() {
            output.push(b::declaration(ast, VariableKind::Var, self.vars));
        }
        output.extend(stmts);
        output.extend(self.stmts);
        output
    }

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L121>.
    fn merge_with(self, ast: &mut Ast<'_>, output: &mut Vec<Stmt>, class: Stmt) {
        if !self.vars.is_empty() {
            output.push(b::declaration(ast, VariableKind::Var, self.vars));
        }
        if !self.lets.is_empty() {
            output.push(b::declaration(ast, VariableKind::Let, self.lets));
        }
        output.push(class);
        output.extend(self.stmts);
    }
}
struct ClassProperties<'a, 'ast, 'r> {
    ast: &'a mut Ast<'ast>,
    ctx: &'a mut TraverseCtx<'r>,
    options: Config,
    private: PrivateRecord,
    extra: ClassExtra,
    temp_scope: TempScope,
    in_loop: bool,
    diagnostics: Vec<Diagnostic>,
}

impl<'ast> ScopedVisitor<'ast> for ClassProperties<'_, 'ast, '_> {
    fn temp_scope(&mut self) -> &mut TempScope {
        &mut self.temp_scope
    }
}
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L45>.
pub(crate) fn class_properties(
    ast: &mut Ast<'_>,
    ctx: &mut TraverseCtx<'_>,
    options: Config,
) -> Vec<Diagnostic> {
    struct ShouldWork<'a, 'ast> {
        ast: &'a Ast<'ast>,
        found: bool,
    }
    impl<'ast> Visit<'ast> for ShouldWork<'_, 'ast> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'ast> {
            self.ast
        }
        fn visit_method_definition(&mut self, _: MethodDefinition) {
            self.found = true;
        }
        fn visit_property_definition(&mut self, node: PropertyDefinition) {
            if !node.accessor(self.ast) {
                self.found = true;
            }
        }
    }
    let program = ast.root_program();
    let mut finder = ShouldWork { ast, found: false };
    program.visit_with(&mut finder);
    if !finder.found {
        return Vec::new();
    }
    let mut pass = ClassProperties {
        ast,
        ctx,
        options,
        private: PrivateRecord::default(),
        extra: ClassExtra::default(),
        temp_scope: TempScope::default(),
        in_loop: false,
        diagnostics: Vec::new(),
    };
    program.visit_mut_with(&mut pass);
    pass.diagnostics
}
impl<'ast, 'r> ClassProperties<'_, 'ast, 'r> {
    fn accessor(
        &mut self,
        temp_scope: TempScope,
    ) -> private_field::PrivateAccessVisitor<'_, 'ast, 'r> {
        private_field::PrivateAccessVisitor {
            ast: self.ast,
            ctx: self.ctx,
            private: &self.private,
            options: self.options,
            vars: Vec::new(),
            temp_scope,
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L401>.
    fn visit_mut_loop_body(&mut self, body: Stmt) -> Stmt {
        let old_in_loop = mem::replace(&mut self.in_loop, true);
        let body = if body.is_block_statement(self.ast) {
            body.visit_mut_with(self).unwrap_or(body)
        } else {
            let outer = mem::take(&mut self.extra);
            let body = body.visit_mut_with(self).unwrap_or(body);
            let extra = mem::replace(&mut self.extra, outer);
            if !extra.is_empty() {
                let stmts = extra.prepend_with(self.ast, vec![body]);
                let stmts = self.ast.add_sub_range(stmts);
                self.ast.stmt_block_statement(DUMMY_SP, stmts)
            } else {
                body
            }
        };
        self.in_loop = old_in_loop;
        body
    }

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L432>.
    fn push_class_storage(
        &self,
        vars: &mut Vec<VariableDeclarator>,
        storage_lets: &mut Vec<VariableDeclarator>,
        decl: VariableDeclarator,
    ) {
        if self.in_loop {
            storage_lets.push(decl);
        } else {
            vars.push(decl);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L445>.
    fn lowered_field_scope(&self, is_static: bool) -> TempScope {
        // Static initializers run during class evaluation. An instance
        // initializer runs later, once for each construction.
        if is_static {
            self.temp_scope
        } else {
            TempScope::Inline
        }
    }
    fn super_fields(
        &mut self,
        class: BindingIdentifier,
        static_: bool,
        superclass: Option<BindingIdentifier>,
    ) -> SuperFieldAccessFolder<'_, 'ast, 'r> {
        SuperFieldAccessFolder::new(
            self.ast,
            self.ctx,
            class,
            static_,
            self.options.constant_super,
            superclass,
        )
    }
    fn binding(&mut self, name: &str) -> BindingIdentifier {
        self.private.curr_class().binding(self.ast, self.ctx, name)
    }
    fn weak(&mut self, binding: BindingIdentifier, collection: &str) -> VariableDeclarator {
        let init = if self.options.private_as_properties {
            let helper = self.ctx.helper(self.ast, "class_private_field_loose_key");
            let name = self.ast.get_utf8(binding.name(self.ast)).to_owned();
            let name = b::string(self.ast, &name);
            b::call(self.ast, helper, [name], true)
        } else {
            let callee = self
                .ctx
                .resolver
                .marked_reference(self.ast, collection, true);
            Expr::NewExpression(self.ast.new_expression(
                DUMMY_SP,
                callee,
                None,
                SubRange::empty(),
                false,
            ))
        };
        b::declarator(self.ast, binding, Some(init))
    }
    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L566>.
    fn visit_mut_class_as_decl(&mut self, class: Class, class_id: BindingIdentifier) -> ClassExtra {
        self.visit_mut_class_with_name(class, class_id, None)
    }

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L579>.
    fn visit_mut_class_with_name(
        &mut self,
        class: Class,
        class_id: BindingIdentifier,
        class_expr_name: Option<BindingIdentifier>,
    ) -> ClassExtra {
        let mut names: FxHashMap<String, PrivateKind> = FxHashMap::default();
        for slot in class.body(self.ast).body(self.ast).iter() {
            let member = self.ast.get_node_in_sub_range(slot);
            let (key, kind) = match self.ast.class_element_data(member) {
                ClassElementData::MethodDefinition(method) => (
                    method.key(self.ast),
                    PrivateKind {
                        is_method: true,
                        is_static: method.r#static(self.ast),
                        has_getter: method.kind(self.ast) == MethodDefinitionKind::Get,
                        has_setter: method.kind(self.ast) == MethodDefinitionKind::Set,
                    },
                ),
                ClassElementData::PropertyDefinition(prop) if !prop.accessor(self.ast) => (
                    prop.key(self.ast),
                    PrivateKind {
                        is_static: prop.r#static(self.ast),
                        ..Default::default()
                    },
                ),
                _ => continue,
            };
            if let Some(name) = b::private_name(self.ast, key) {
                if let Some(previous) = names.get_mut(&name) {
                    let pair = previous.is_method
                        && kind.is_method
                        && previous.is_static == kind.is_static
                        && ((kind.has_getter && !previous.has_getter && previous.has_setter)
                            || (kind.has_setter && !previous.has_setter && previous.has_getter));
                    if pair {
                        previous.has_getter |= kind.has_getter;
                        previous.has_setter |= kind.has_setter;
                    } else {
                        let mut diagnostic =
                            Diagnostic::error("duplicate private name", key.span(self.ast));
                        diagnostic.help = Some(name.into());
                        self.diagnostics.push(diagnostic);
                    }
                } else {
                    names.insert(name, kind);
                }
            }
        }
        let scope = self.ctx.resolver.fresh_scope();
        self.private.push(Private {
            class_name: class_id,
            scope,
            ident: names,
        });
        class.visit_mut_children_with(self);
        let body = class.body(self.ast);
        body.visit_mut_with(&mut private_field::BrandCheckHandler {
            ast: self.ast,
            ctx: self.ctx,
            private: &self.private,
            private_as_properties: self.options.private_as_properties,
        });
        let members: Vec<_> = body
            .body(self.ast)
            .iter()
            .map(|slot| self.ast.get_node_in_sub_range(slot))
            .collect();
        let cache_method_names =
            members
                .iter()
                .any(|member| match self.ast.class_element_data(*member) {
                    ClassElementData::PropertyDefinition(prop) => !prop.accessor(self.ast),
                    ClassElementData::StaticBlock(_) => true,
                    ClassElementData::MethodDefinition(method)
                        if method.kind(self.ast) != MethodDefinitionKind::Constructor
                            && b::private_name(self.ast, method.key(self.ast)).is_none() =>
                    {
                        contains_super(self.ast, method.key(self.ast))
                    }
                    _ => false,
                });
        let mut extra = ClassExtra::default();
        let mut storage_lets = Vec::new();
        let mut constructor_inits = MemberInitRecord::default();
        let mut static_inits = MemberInitRecord::default();
        let mut functions = Vec::new();
        let mut output = Vec::new();
        let mut constructor = None;
        let mut used_keys = Vec::new();
        let mut superclass = None;
        let mut has_hoisted_key = false;
        for member in members {
            match self.ast.class_element_data(member) {
                ClassElementData::MethodDefinition(method)
                    if method.kind(self.ast) == MethodDefinitionKind::Constructor =>
                {
                    constructor = Some(method);
                }
                ClassElementData::MethodDefinition(method) => {
                    if let Some(name) = b::private_name(self.ast, method.key(self.ast)) {
                        let fn_name = match method.kind(self.ast) {
                            MethodDefinitionKind::Get => format!("get_{name}"),
                            MethodDefinitionKind::Set => format!("set_{name}"),
                            _ if private_field::is_reserved(&name) => format!("__{name}"),
                            _ => name.clone(),
                        };
                        let function_id = self.binding(&fn_name);
                        let binding = self.binding(&format!("_{name}"));
                        let static_ = method.r#static(self.ast);
                        let record = if static_ {
                            &mut static_inits
                        } else {
                            &mut constructor_inits
                        };
                        let collection = match method.kind(self.ast) {
                            MethodDefinitionKind::Get | MethodDefinitionKind::Set => {
                                let getter = method.kind(self.ast) == MethodDefinitionKind::Get;
                                let inserted = record.push(
                                    self.ast,
                                    MemberInit::PrivAccessor(PrivAccessor {
                                        name: binding,
                                        getter: getter.then_some(function_id),
                                        setter: (!getter).then_some(function_id),
                                    }),
                                );
                                (inserted && (!static_ || self.options.private_as_properties))
                                    .then_some("WeakMap")
                            }
                            _ => {
                                if !static_ || self.options.private_as_properties {
                                    record.push(
                                        self.ast,
                                        MemberInit::PrivMethod(PrivMethod {
                                            name: binding,
                                            fn_name: function_id,
                                        }),
                                    );
                                    Some("WeakSet")
                                } else {
                                    None
                                }
                            }
                        };
                        if let Some(collection) = collection {
                            let decl = self.weak(binding, collection);
                            self.push_class_storage(&mut extra.vars, &mut storage_lets, decl);
                        }
                        let function = method.value(self.ast);
                        function
                            .visit_mut_with(&mut self.super_fields(class_id, static_, superclass));
                        function.set_id(self.ast, Some(function_id));
                        function.set_function_type(self.ast, FunctionType::FunctionDeclaration);
                        functions.push(Stmt::Declaration(Decl::Function(function)));
                    } else {
                        if method.computed(self.ast) && cache_method_names {
                            let mut key = method.key(self.ast).as_expr(self.ast).unwrap();
                            if !b::is_literal(self.ast, key) {
                                let scope = self.temp_scope;
                                let (expression, vars) = private_field::visit_private_accesses(
                                    key,
                                    self.accessor(scope),
                                );
                                key = expression;
                                extra.vars.extend(vars);
                                key = key
                                    .visit_mut_with(&mut ClassNameTdzFolder {
                                        ast: self.ast,
                                        ctx: self.ctx,
                                        class_name: class_id,
                                    })
                                    .unwrap_or(key);
                                let name = b::alias_ident_for(self.ast, key, "tmp");
                                let binding = self.ctx.resolver.private_binding(self.ast, &name);
                                has_hoisted_key = true;
                                extra.lets.push(b::declarator(self.ast, binding, Some(key)));
                                let reference = self.ctx.resolver.reference(self.ast, binding);
                                method.set_key(self.ast, PropertyKey::Expr(reference));
                            }
                        }
                        output.push(member);
                    }
                }
                ClassElementData::PropertyDefinition(prop) if !prop.accessor(self.ast) => {
                    let private = b::private_name(self.ast, prop.key(self.ast));
                    if private.is_none() {
                        let key = prop
                            .key(self.ast)
                            .visit_mut_with(&mut ClassNameTdzFolder {
                                ast: self.ast,
                                ctx: self.ctx,
                                class_name: class_id,
                            })
                            .unwrap_or(prop.key(self.ast));
                        prop.set_key(self.ast, key);
                        if !prop.r#static(self.ast) {
                            let mut collector = UsedNameCollector {
                                ast: self.ast,
                                used_names: Vec::new(),
                            };
                            key.visit_with(&mut collector);
                            used_keys.extend(collector.used_names);
                        }
                        if prop.computed(self.ast) {
                            let key = prop.key(self.ast).as_expr(self.ast).unwrap();
                            if !b::is_literal(self.ast, key) {
                                let scope = self.temp_scope;
                                let (key, vars) = private_field::visit_private_accesses(
                                    key,
                                    self.accessor(scope),
                                );
                                extra.vars.extend(vars);
                                let aliased = !key.is_identifier_reference(self.ast)
                                    || key.as_identifier_reference(self.ast).is_some_and(|id| {
                                        used_keys.iter().any(|name| {
                                            name == self.ast.get_utf8(id.name(self.ast))
                                        })
                                    });
                                let key = if aliased {
                                    has_hoisted_key = true;
                                    let name = b::alias_ident_for(self.ast, key, "_ref");
                                    let binding =
                                        self.ctx.resolver.private_binding(self.ast, &name);
                                    extra.lets.push(b::declarator(self.ast, binding, Some(key)));
                                    self.ctx.resolver.reference(self.ast, binding)
                                } else {
                                    key
                                };
                                prop.set_key(self.ast, PropertyKey::Expr(key));
                            }
                        }
                    }
                    let mut value = prop
                        .value(self.ast)
                        .unwrap_or_else(|| b::undefined(self.ast));
                    value = value
                        .visit_mut_with(&mut NewTargetInProp { ast: self.ast })
                        .unwrap_or(value);
                    if private.is_none() {
                        let scope = self.lowered_field_scope(prop.r#static(self.ast));
                        let (expression, vars) =
                            private_field::visit_private_accesses(value, self.accessor(scope));
                        value = expression;
                        extra.vars.extend(vars);
                    }
                    if prop.r#static(self.ast) {
                        if private.is_none()
                            && superclass.is_none()
                            && let Some(super_) = class.super_class(self.ast)
                        {
                            let binding = if let Some(id) = super_.as_identifier_reference(self.ast)
                            {
                                self.ctx
                                    .resolver
                                    .binding(self.ast, self.ctx.resolver.symbol_of(id.node_id()))
                            } else {
                                let name = b::alias_ident_for(self.ast, super_, "_ref");
                                let binding = self.ctx.resolver.private_binding(self.ast, &name);
                                let decl = b::declarator(self.ast, binding, None);
                                self.push_class_storage(&mut extra.vars, &mut storage_lets, decl);
                                let reference = self.ctx.resolver.reference(self.ast, binding);
                                let assignment = b::assign(self.ast, reference, super_);
                                class.set_super_class(self.ast, Some(assignment));
                                binding
                            };
                            superclass = Some(binding);
                        }
                        value = value
                            .visit_mut_with(&mut self.super_fields(class_id, true, superclass))
                            .unwrap_or(value);
                    }
                    if private.is_some() {
                        let scope = self.lowered_field_scope(prop.r#static(self.ast));
                        let (expression, vars) =
                            private_field::visit_private_accesses(value, self.accessor(scope));
                        value = expression;
                        extra.vars.extend(vars);
                    }
                    if prop.r#static(self.ast) {
                        value = value
                            .visit_mut_with(&mut ThisInStaticFolder {
                                ast: self.ast,
                                resolver: self.ctx.resolver,
                                ident: class_id,
                            })
                            .unwrap_or(value);
                    }
                    let init = if let Some(name) = private {
                        if prop.r#static(self.ast)
                            && self.ctx.static_blocks.contains(&prop.node_id())
                        {
                            static_inits.push(self.ast, MemberInit::StaticBlock(value));
                            continue;
                        }
                        let binding = self.binding(&format!("_{name}"));
                        if self.options.private_as_properties || !prop.r#static(self.ast) {
                            let decl = self.weak(binding, "WeakMap");
                            self.push_class_storage(&mut extra.vars, &mut storage_lets, decl);
                        }
                        MemberInit::PrivProp(PrivProp {
                            name: binding,
                            value,
                        })
                    } else {
                        MemberInit::PubProp(PubProp {
                            name: prop.key(self.ast),
                            computed: prop.computed(self.ast),
                            value,
                        })
                    };
                    if prop.r#static(self.ast) {
                        static_inits.push(self.ast, init);
                    } else {
                        constructor_inits.push(self.ast, init);
                    }
                }
                _ => output.push(member),
            }
        }
        if has_hoisted_key
            && let Some(super_class) = class.super_class(self.ast)
            && let Some(hoisted) = hoist_super_class(
                self.ast,
                self.ctx.resolver,
                super_class,
                class_id,
                class_expr_name,
                &mut extra.lets,
            )
        {
            class.set_super_class(self.ast, Some(hoisted));
        }
        extra.lets.splice(0..0, storage_lets);

        if !constructor_inits.is_empty() && constructor.is_none() {
            constructor = Some(constructor::default_constructor(
                self.ast,
                self.ctx.resolver,
                class.super_class(self.ast).is_some(),
            ));
        }
        if let Some(constructor) = constructor {
            let expressions = constructor_inits.into_init(self.ast, self.ctx, self.options);
            constructor::inject_after_super(
                self.ast,
                self.ctx.resolver,
                constructor.value(self.ast).body(self.ast),
                expressions,
            );
            output.push(ClassElement::MethodDefinition(constructor));
        }
        let scope = self.temp_scope;
        for statement in &mut functions {
            let (updated, vars) =
                private_field::visit_private_accesses(*statement, self.accessor(scope));
            *statement = updated;
            extra.vars.extend(vars);
        }
        extra.stmts = static_inits.into_init_static(
            self.ast,
            self.ctx,
            self.options,
            class_id,
            self.in_loop.then_some(&mut extra.lets),
        );
        extra.stmts.extend(functions);
        for member in &mut output {
            let (updated, vars) =
                private_field::visit_private_accesses(*member, self.accessor(scope));
            *member = updated;
            extra.vars.extend(vars);
        }
        let output = self.ast.add_sub_range(output);
        body.set_body(self.ast, output);
        self.private.pop();
        extra
    }

    fn take_initializer(&mut self, declarator: VariableDeclarator) -> Option<Expr> {
        let init = declarator.init(self.ast)?;
        let pattern = declarator.id(self.ast);
        let binding = pattern.as_binding_identifier(self.ast).unwrap();
        let reference = self.ctx.resolver.reference(self.ast, binding);
        let assignment = b::assign(self.ast, reference, init);
        declarator.set_init(self.ast, None);
        Some(assignment)
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L338>.
    fn visit_mut_stmt_like(&mut self, body: SubRange<Stmt>) -> SubRange<Stmt> {
        let old = mem::take(&mut self.extra);
        let mut output = Vec::new();
        for slot in body.iter() {
            let statement = self.ast.get_node_in_sub_range(slot);
            let (class, default_export) = match self.ast.stmt_data(statement) {
                StmtData::Declaration(decl) => (decl.as_class(self.ast), false),
                StmtData::ExportNamedDeclaration(export) => {
                    let class = export
                        .declaration(self.ast)
                        .and_then(|decl| decl.as_class(self.ast));
                    (class, false)
                }
                StmtData::ExportDefaultDeclaration(export) => {
                    (export.declaration(self.ast).as_class(self.ast), true)
                }
                _ => (None, false),
            };
            let Some(class) = class else {
                output.push(statement.visit_mut_with(self).unwrap_or(statement));
                continue;
            };
            if class.declare(self.ast) {
                output.push(statement);
                continue;
            }
            let id = class
                .id(self.ast)
                .unwrap_or_else(|| self.ctx.resolver.private_binding(self.ast, "_class"));
            let extra = self.visit_mut_class_as_decl(class, id);
            if default_export {
                class.set_id(self.ast, Some(id));
                class.set_class_type(self.ast, ClassType::ClassDeclaration);
                extra.merge_with(self.ast, &mut output, Stmt::Declaration(Decl::Class(class)));

                let local = self.ast.identifier_name(DUMMY_SP, id.name(self.ast));
                self.ctx
                    .resolver
                    .copy_context(id.node_id(), local.node_id());
                let default = self.ast.add_utf8("default");
                let default = self.ast.identifier_name(DUMMY_SP, default);
                let specifier = self.ast.export_specifier(
                    DUMMY_SP,
                    ModuleExportName::IdentifierName(local),
                    ModuleExportName::IdentifierName(default),
                    ImportOrExportKind::Value,
                );
                let specifiers = self.ast.add_sub_range([specifier]);
                output.push(Stmt::ExportNamedDeclaration(
                    self.ast.export_named_declaration(
                        DUMMY_SP,
                        None,
                        specifiers,
                        None,
                        SubRange::empty(),
                        ImportOrExportKind::Value,
                    ),
                ));
            } else {
                extra.merge_with(self.ast, &mut output, statement);
            }
        }
        let extra = mem::replace(&mut self.extra, old);
        let prefix = extra.prepend_with(self.ast, output);
        self.ast.add_sub_range(prefix)
    }
}
/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L162>.
impl<'ast> VisitMut<'ast> for ClassProperties<'_, 'ast, '_> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    visit_mut_temp_scopes!();

    fn visit_mut_program(&mut self, node: Program) -> Option<Program> {
        let body = self.with_temp_scope(TempScope::StatementList, |visitor| {
            visitor.visit_mut_stmt_like(node.body(visitor.ast))
        });
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_block_statement(&mut self, node: BlockStatement) -> Option<BlockStatement> {
        let body = self.with_temp_scope(TempScope::StatementList, |visitor| {
            visitor.visit_mut_stmt_like(node.body(visitor.ast))
        });
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_function_body(&mut self, node: FunctionBody) -> Option<FunctionBody> {
        let body = self.with_temp_scope(TempScope::StatementList, |visitor| {
            visitor.visit_mut_stmt_like(node.body(visitor.ast))
        });
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_static_block(&mut self, node: StaticBlock) -> Option<StaticBlock> {
        let body = self.with_temp_scope(TempScope::StatementList, |visitor| {
            visitor.visit_mut_stmt_like(node.body(visitor.ast))
        });
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_switch_case(&mut self, node: SwitchCase) -> Option<SwitchCase> {
        if let Some(test) = node.test(self.ast) {
            let test = test.visit_mut_with(self).unwrap_or(test);
            node.set_test(self.ast, Some(test));
        }
        let body = self.with_temp_scope(TempScope::StatementList, |visitor| {
            visitor.visit_mut_stmt_like(node.consequent(visitor.ast))
        });
        node.set_consequent(self.ast, body);
        None
    }
    fn visit_mut_function(&mut self, node: Function) -> Option<Function> {
        let old = mem::replace(&mut self.in_loop, false);
        node.visit_mut_children_with(self);
        self.in_loop = old;
        None
    }
    fn visit_mut_for_statement(&mut self, node: ForStatement) -> Option<ForStatement> {
        if let Some(init) = node.init(self.ast)
            && let Some(init) = init.visit_mut_with(self)
        {
            node.set_init(self.ast, Some(init));
        }
        if let Some(test) = node.test(self.ast)
            && let Some(test) = test.visit_mut_with(self)
        {
            node.set_test(self.ast, Some(test));
        }
        if let Some(update) = node.update(self.ast)
            && let Some(update) = update.visit_mut_with(self)
        {
            node.set_update(self.ast, Some(update));
        }
        let body = self.visit_mut_loop_body(node.body(self.ast));
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_for_in_statement(&mut self, node: ForInStatement) -> Option<ForInStatement> {
        if let Some(left) = node.left(self.ast).visit_mut_with(self) {
            node.set_left(self.ast, left);
        }
        if let Some(right) = node.right(self.ast).visit_mut_with(self) {
            node.set_right(self.ast, right);
        }
        let body = self.visit_mut_loop_body(node.body(self.ast));
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_for_of_statement(&mut self, node: ForOfStatement) -> Option<ForOfStatement> {
        if let Some(left) = node.left(self.ast).visit_mut_with(self) {
            node.set_left(self.ast, left);
        }
        if let Some(right) = node.right(self.ast).visit_mut_with(self) {
            node.set_right(self.ast, right);
        }
        let body = self.visit_mut_loop_body(node.body(self.ast));
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_while_statement(&mut self, node: WhileStatement) -> Option<WhileStatement> {
        if let Some(test) = node.test(self.ast).visit_mut_with(self) {
            node.set_test(self.ast, test);
        }
        let body = self.visit_mut_loop_body(node.body(self.ast));
        node.set_body(self.ast, body);
        None
    }
    fn visit_mut_do_while_statement(&mut self, node: DoWhileStatement) -> Option<DoWhileStatement> {
        let body = self.visit_mut_loop_body(node.body(self.ast));
        node.set_body(self.ast, body);
        if let Some(test) = node.test(self.ast).visit_mut_with(self) {
            node.set_test(self.ast, test);
        }
        None
    }
    fn visit_mut_arrow_function_body(
        &mut self,
        node: ArrowFunctionBody,
    ) -> Option<ArrowFunctionBody> {
        let old_in_loop = mem::replace(&mut self.in_loop, false);
        let result = if let Some(class) = node
            .as_expr(self.ast)
            .and_then(|expr| expr.as_class(self.ast))
        {
            let id = class
                .id(self.ast)
                .unwrap_or_else(|| self.ctx.resolver.private_binding(self.ast, "_class"));
            let extra = self.visit_mut_class_as_decl(class, id);
            class.set_id(self.ast, Some(id));
            class.set_class_type(self.ast, ClassType::ClassDeclaration);
            let mut body = Vec::new();
            extra.merge_with(self.ast, &mut body, Stmt::Declaration(Decl::Class(class)));
            let reference = self.ctx.resolver.reference(self.ast, id);
            body.push(self.ast.stmt_return_statement(DUMMY_SP, Some(reference)));
            Some(ArrowFunctionBody::FunctionBody(b::function_body(
                self.ast, body,
            )))
        } else {
            visit_arrow_body(node, self, |visitor, expr| {
                let outer = mem::take(&mut visitor.extra);
                let expr = expr.visit_mut_with(visitor).unwrap_or(expr);
                let extra = mem::replace(&mut visitor.extra, outer);
                let stmts = extra.prepend_with(visitor.ast, Vec::new());
                (expr, stmts)
            })
        };
        self.in_loop = old_in_loop;
        result
    }
    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L265>.
    fn visit_mut_expr(&mut self, node: Expr) -> Option<Expr> {
        let Some(class) = node.as_class(self.ast) else {
            node.visit_mut_children_with(self);
            return None;
        };
        let original = class.id(self.ast);
        let name = original.map_or_else(
            || "_class".to_owned(),
            |id| format!("_{}", self.ast.get_utf8(id.name(self.ast))),
        );
        let id = self.ctx.resolver.private_binding(self.ast, &name);
        let extra = self.visit_mut_class_with_name(class, id, original);
        let mut expressions = Vec::new();
        for (kind, declarations) in [
            (VariableKind::Var, extra.vars),
            (VariableKind::Let, extra.lets),
        ] {
            for declaration in declarations {
                expressions.extend(self.take_initializer(declaration));
                if kind == VariableKind::Var {
                    self.extra.vars.push(declaration);
                } else {
                    self.extra.lets.push(declaration);
                }
            }
        }
        if extra.stmts.is_empty() {
            expressions.push(node);
        } else {
            let decl = b::declarator(self.ast, id, None);
            if self.in_loop {
                self.extra.lets.push(decl);
            } else {
                self.extra.vars.push(decl);
            }
            let reference = self.ctx.resolver.reference(self.ast, id);
            expressions.push(b::assign(self.ast, reference, node));
            for statement in extra.stmts {
                if let Some(original) = original {
                    replace_class(self.ast, self.ctx.resolver, statement, original, id);
                }
                if let Some(expression) = statement.as_expression_statement(self.ast) {
                    expressions.push(expression.expression(self.ast));
                } else if let Some(declaration) = statement
                    .as_declaration(self.ast)
                    .and_then(|decl| decl.as_variable_declaration(self.ast))
                {
                    let is_let = declaration.kind(self.ast) == VariableKind::Let;
                    for slot in declaration.declarators(self.ast).iter() {
                        let declarator = self.ast.get_node_in_sub_range(slot);
                        expressions.extend(self.take_initializer(declarator));
                        if is_let {
                            self.extra.lets.push(declarator);
                        } else {
                            self.extra.vars.push(declarator);
                        }
                    }
                } else {
                    self.extra.stmts.push(statement);
                }
            }
            expressions.push(self.ctx.resolver.reference(self.ast, id));
        }
        Some(b::sequence(self.ast, expressions))
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L1285>.
fn hoist_super_class(
    ast: &mut Ast<'_>,
    resolver: &mut Resolver,
    super_class: Expr,
    class_ident: BindingIdentifier,
    class_expr_name: Option<BindingIdentifier>,
    lets: &mut Vec<VariableDeclarator>,
) -> Option<Expr> {
    if super_class.is_identifier_reference(ast)
        || b::is_literal(ast, super_class)
        || contains_ident(ast, resolver, super_class, class_ident)
        || class_expr_name
            .is_some_and(|name| contains_ident_sym(ast, super_class, ast.get_utf8(name.name(ast))))
    {
        return None;
    }
    let name = b::alias_ident_for(ast, super_class, "_super");
    let ident = resolver.private_binding(ast, &name);
    lets.insert(0, b::declarator(ast, ident, Some(super_class)));
    Some(resolver.reference(ast, ident))
}

fn contains_ident(
    ast: &Ast<'_>,
    resolver: &Resolver,
    expr: Expr,
    target: BindingIdentifier,
) -> bool {
    struct Finder<'a, 'ast> {
        ast: &'a Ast<'ast>,
        resolver: &'a Resolver,
        target: BindingIdentifier,
        found: bool,
    }
    impl<'ast> Visit<'ast> for Finder<'_, 'ast> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'ast> {
            self.ast
        }
        fn visit_identifier_reference(&mut self, id: IdentifierReference) {
            if self
                .resolver
                .same_symbol(id.node_id(), self.target.node_id())
            {
                self.found = true;
            }
        }
    }
    let mut finder = Finder {
        ast,
        resolver,
        target,
        found: false,
    };
    expr.visit_with(&mut finder);
    finder.found
}

/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L1326>.
fn contains_ident_sym(ast: &Ast<'_>, expr: Expr, sym: &str) -> bool {
    struct Finder<'a, 'ast> {
        ast: &'a Ast<'ast>,
        sym: &'a str,
        found: bool,
    }
    impl<'ast> Visit<'ast> for Finder<'_, 'ast> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'ast> {
            self.ast
        }
        fn visit_identifier_reference(&mut self, id: IdentifierReference) {
            if self.ast.get_utf8(id.name(self.ast)) == self.sym {
                self.found = true;
            }
        }
        fn visit_binding_identifier(&mut self, id: BindingIdentifier) {
            if self.ast.get_utf8(id.name(self.ast)) == self.sym {
                self.found = true;
            }
        }
    }
    let mut finder = Finder {
        ast,
        sym,
        found: false,
    };
    expr.visit_with(&mut finder);
    finder.found
}
fn contains_super<'a, 'ast>(ast: &'a Ast<'ast>, key: PropertyKey) -> bool {
    struct SuperVisitor<'a, 'ast> {
        ast: &'a Ast<'ast>,
        found: bool,
    }
    impl<'ast> Visit<'ast> for SuperVisitor<'_, 'ast> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'ast> {
            self.ast
        }
        fn visit_super(&mut self, _: Super) {
            self.found = true;
        }
    }
    let mut finder = SuperVisitor { ast, found: false };
    key.visit_with(&mut finder);
    finder.found
}
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/class_properties/mod.rs#L267>.
fn replace_class(
    ast: &mut Ast<'_>,
    resolver: &mut Resolver,
    statement: Stmt,
    original: BindingIdentifier,
    replacement: BindingIdentifier,
) {
    struct Replacer<'a, 'ast> {
        ast: &'a mut Ast<'ast>,
        resolver: &'a mut Resolver,
        original: BindingIdentifier,
        replacement: BindingIdentifier,
    }
    impl<'ast> VisitMut<'ast> for Replacer<'_, 'ast> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&mut self) -> &mut Ast<'ast> {
            self.ast
        }
        fn visit_mut_identifier_reference(
            &mut self,
            id: IdentifierReference,
        ) -> Option<IdentifierReference> {
            if self
                .resolver
                .same_symbol(id.node_id(), self.original.node_id())
            {
                return self
                    .resolver
                    .reference(self.ast, self.replacement)
                    .as_identifier_reference(self.ast);
            }
            None
        }
    }
    statement.visit_mut_with(&mut Replacer {
        ast,
        resolver,
        original,
        replacement,
    });
}
