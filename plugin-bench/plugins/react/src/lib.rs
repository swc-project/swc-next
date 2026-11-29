use swc_next_plugin::{
    PluginContext, TransformPlugin,
    ast::{Ast, JsxAttributeItem, JsxOpeningElement, Visit, VisitWith},
};

struct ReactPlugin;

fn is_test_attr(ast: &Ast<'_>, item: JsxAttributeItem) -> bool {
    let Some(attr) = item.as_jsx_attribute(ast) else {
        return false;
    };
    let Some(ident) = attr.name(ast).as_jsx_identifier(ast) else {
        return false;
    };
    let name = ast.get_utf8(ident.name(ast));
    name.starts_with("data-test-") || name == "data-testid"
}

struct Finder<'ast, 'arena> {
    ast: &'ast Ast<'arena>,
    owners: Vec<JsxOpeningElement>,
    removed: u64,
}

impl<'arena> Visit<'arena> for Finder<'_, 'arena> {
    fn ast(&self) -> &Ast<'arena> {
        self.ast
    }

    fn visit_jsx_opening_element(&mut self, node: JsxOpeningElement) {
        let mut matched = 0_u64;
        for id in node.attributes(self.ast).iter() {
            let item = self.ast.get_node_in_sub_range(id);
            if is_test_attr(self.ast, item) {
                matched += 1;
            }
        }
        if matched != 0 {
            self.owners.push(node);
            self.removed += matched;
        }
        node.visit_children_with(self);
    }
}

impl TransformPlugin for ReactPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String> {
        let (owners, removed) = {
            let ast = ctx.ast();
            let mut finder = Finder {
                ast,
                owners: Vec::new(),
                removed: 0,
            };
            finder.visit_program(ast.root_program());
            (finder.owners, finder.removed)
        };

        if owners.is_empty() {
            return Ok(());
        }

        let ast = ctx.ast_mut();
        let mut kept = Vec::new();
        for owner in owners {
            kept.clear();
            for id in owner.attributes(ast).iter() {
                let item = ast.get_node_in_sub_range(id);
                if !is_test_attr(ast, item) {
                    kept.push(item);
                }
            }
            let attributes = ast.add_sub_range(kept.iter().copied());
            owner.set_attributes(ast, attributes);
        }
        ctx.record_edits(removed);
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
swc_next_plugin::export_native_plugin!(ReactPlugin);

#[cfg(target_family = "wasm")]
swc_next_plugin::export_wasm_plugin!(ReactPlugin);
