//! `core-js@3` usage-mode polyfill collector.
//!
//! SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L16>.

use indexmap::IndexSet;
use rustc_hash::FxBuildHasher;
use swc_next_ecma_ast::*;

use super::data;
use crate::{env::Version, polyfill::PolyfillTargets};

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L16>.
pub(crate) struct UsageVisitor<'a, 'ast> {
    ast: &'a Ast<'ast>,
    shipped_proposals: bool,
    targets: &'a PolyfillTargets,
    corejs_version: Version,
    pub(crate) required: IndexSet<&'static str, FxBuildHasher>,
}

impl<'a, 'ast> UsageVisitor<'a, 'ast> {
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L25>.
    pub(crate) fn new(
        ast: &'a Ast<'ast>,
        targets: &'a PolyfillTargets,
        shipped_proposals: bool,
        corejs_version: Version,
    ) -> Self {
        Self {
            ast,
            shipped_proposals,
            targets,
            corejs_version,
            required: Default::default(),
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L62>.
    fn may_inject_global(&mut self, features: impl ExactSizeIterator<Item = &'static str>) {
        for f in features {
            if !self.shipped_proposals && f.starts_with("esnext.") {
                continue;
            }

            if let PolyfillTargets::Engines(engines) = self.targets
                && !engines.is_empty()
                && let Some(feature) = data::compat_get(f)
                && !data::should_enable(engines, feature, true)
            {
                continue;
            }

            if let Some(version) = data::modules_by_version(f)
                && version > self.corejs_version
            {
                if self.shipped_proposals
                    && let Some(esnext_module) = data::esnext_fallback(f)
                    && let Some(esnext_version) = data::modules_by_version(esnext_module)
                    && esnext_version <= self.corejs_version
                {
                    self.required.insert(esnext_module);
                }
                continue;
            }

            self.required.insert(f);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L106>.
    fn add_builtin(&mut self, built_in: &str) {
        if let Some(features) = data::builtin_types_get(built_in) {
            self.may_inject_global(features);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L112>.
    fn add_property_deps(&mut self, obj: Expr, prop: &str) {
        let obj_name = match self.ast.expr_data(obj) {
            ExprData::IdentifierReference(ident) => Some(self.ast.get_utf8(ident.name(self.ast))),
            _ => None,
        };
        self.add_property_deps_inner(obj_name, prop);
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L124>.
    fn add_property_deps_inner(&mut self, obj: Option<&str>, prop: &str) {
        if let Some(obj) = obj {
            if data::POSSIBLE_GLOBAL_OBJECTS.contains(&obj) {
                self.add_builtin(prop);
            }

            if let Some(features) = data::static_property_get(obj, prop) {
                self.may_inject_global(features);
                return;
            }
        }

        if let Some(features) = data::instance_properties_get(prop) {
            self.may_inject_global(features);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L142>.
    fn visit_object_pattern_props(&mut self, obj: Option<Expr>, pattern: ObjectPattern) {
        let obj_name = obj.and_then(|expr| match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(ident) => Some(self.ast.get_utf8(ident.name(self.ast))),
            _ => None,
        });

        for slot in pattern.properties(self.ast).iter() {
            let prop = self.ast.get_node_in_sub_range(slot);
            if prop.computed(self.ast) {
                continue;
            }
            if let PropertyKeyData::IdentifierName(ident) =
                self.ast.property_key_data(prop.key(self.ast))
            {
                let name = self.ast.get_utf8(ident.name(self.ast));
                self.add_property_deps_inner(obj_name, name);
            }
        }
    }
}

impl<'ast> Visit<'ast> for UsageVisitor<'_, 'ast> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }

    /// `[a, b] = c`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L166>.
    fn visit_array_pattern(&mut self, node: ArrayPattern) {
        node.visit_children_with(self);
        self.may_inject_global(data::common_iterators());
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L172>.
    fn visit_assignment_expression(&mut self, node: AssignmentExpression) {
        node.visit_children_with(self);
        if let AssignmentTargetData::ObjectAssignmentTarget(target) =
            self.ast.assignment_target_data(node.left(self.ast))
        {
            self.visit_object_pattern_props(Some(node.right(self.ast)), target);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L180>.
    fn visit_binary_expression(&mut self, node: BinaryExpression) {
        node.visit_children_with(self);
        if node.operator(self.ast) == BinaryOperator::In
            && let ExprData::StringLiteral(string) = self.ast.expr_data(node.left(self.ast))
        {
            let prop = self.ast.get_wtf8(string.value(self.ast)).to_string_lossy();
            self.add_property_deps(node.right(self.ast), prop.as_ref());
        }
    }

    /// `import('something').then(...)`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L198>.
    fn visit_import_expression(&mut self, node: ImportExpression) {
        node.visit_children_with(self);
        self.may_inject_global(data::promise_dependencies());
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L206>.
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        let name = self.ast.get_utf8(node.name(self.ast));
        self.add_builtin(name);
    }

    /// `[...spread]`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L215>.
    fn visit_array_expression(&mut self, node: ArrayExpression) {
        node.visit_children_with(self);
        for slot in node.elements(self.ast).iter() {
            if let Some(elem) = self.ast.get_node_in_sub_range(slot)
                && matches!(self.ast.argument_data(elem), ArgumentData::SpreadElement(_))
            {
                self.may_inject_global(data::common_iterators());
                break;
            }
        }
    }

    /// `fn(...spread)`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L215>.
    fn visit_call_expression(&mut self, node: CallExpression) {
        node.visit_children_with(self);
        for slot in node.arguments(self.ast).iter() {
            let arg = self.ast.get_node_in_sub_range(slot);
            if matches!(self.ast.argument_data(arg), ArgumentData::SpreadElement(_)) {
                self.may_inject_global(data::common_iterators());
                break;
            }
        }
    }

    /// `new Foo(...spread)`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L215>.
    fn visit_new_expression(&mut self, node: NewExpression) {
        node.visit_children_with(self);
        for slot in node.arguments(self.ast).iter() {
            let arg = self.ast.get_node_in_sub_range(slot);
            if matches!(self.ast.argument_data(arg), ArgumentData::SpreadElement(_)) {
                self.may_inject_global(data::common_iterators());
                break;
            }
        }
    }

    /// `for-of`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L223>.
    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        node.visit_children_with(self);
        self.may_inject_global(data::common_iterators());
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L229>.
    fn visit_function(&mut self, node: Function) {
        node.visit_children_with(self);
        if node.r#async(self.ast) {
            self.may_inject_global(data::promise_dependencies());
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L237>.
    fn visit_member_expression(&mut self, node: MemberExpression) {
        let object = node.object(self.ast);
        let is_super = matches!(self.ast.expr_data(object), ExprData::Super(_));
        object.visit_with(self);

        let property = node.property(self.ast);
        if node.computed(self.ast) {
            if !is_super
                && let PropertyKeyData::Expr(expr) = self.ast.property_key_data(property)
                && let ExprData::StringLiteral(string) = self.ast.expr_data(expr)
            {
                let prop = self.ast.get_wtf8(string.value(self.ast)).to_string_lossy();
                self.add_property_deps(object, prop.as_ref());
            }
            property.visit_with(self);
        } else if !is_super
            && let PropertyKeyData::IdentifierName(ident) = self.ast.property_key_data(property)
        {
            let name = self.ast.get_utf8(ident.name(self.ast));
            self.add_property_deps(object, name);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L260>.
    fn visit_variable_declarator(&mut self, node: VariableDeclarator) {
        node.visit_children_with(self);
        if let BindingPatternData::ObjectPattern(pattern) =
            self.ast.binding_pattern_data(node.id(self.ast))
        {
            self.visit_object_pattern_props(node.init(self.ast), pattern);
        }
    }

    /// `yield*`
    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_preset_env/src/corejs3/usage.rs#L273>.
    fn visit_yield_expression(&mut self, node: YieldExpression) {
        node.visit_children_with(self);
        if node.delegate(self.ast) {
            self.may_inject_global(data::common_iterators());
        }
    }
}
