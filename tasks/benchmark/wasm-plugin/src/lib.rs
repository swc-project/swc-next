use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, AstCtx, AstUtf8, BindingIdentifier, IdentifierName, IdentifierReference, JsxAttributeItem,
    JsxAttributeItemData, JsxAttributeNameData, JsxOpeningElement, LabelIdentifier, VisitMut,
    VisitMutWith,
};

#[cfg(all(target_arch = "wasm32", not(feature = "react-remove-properties")))]
swc_next_ecma_ast::wasm_plugin!(rename_wasm);

#[cfg(all(target_arch = "wasm32", feature = "react-remove-properties"))]
swc_next_ecma_ast::wasm_plugin!(remove_react_properties_wasm);

#[cfg(all(target_arch = "wasm32", not(feature = "react-remove-properties")))]
fn rename_wasm<'a>(
    allocator: &'a Allocator,
    _: &swc_next_ecma_ast::wasm_plugin::Metadata,
    ctx: &mut AstCtx<'a>,
    _: &mut swc_next_ecma_ast::wasm_plugin::DiagnosticCollector,
) {
    rename(allocator, ctx);
}

#[cfg(all(target_arch = "wasm32", feature = "react-remove-properties"))]
fn remove_react_properties_wasm<'a>(
    allocator: &'a Allocator,
    _: &swc_next_ecma_ast::wasm_plugin::Metadata,
    ctx: &mut AstCtx<'a>,
    _: &mut swc_next_ecma_ast::wasm_plugin::DiagnosticCollector,
) {
    remove_react_properties(allocator, ctx);
}

pub fn rename<'a>(_allocator: &'a Allocator, ctx: &mut AstCtx<'a>) {
    let program = ctx.root_program();
    // SAFETY: The visitor only changes names using a handle from this AST.
    let ast = unsafe { ctx.ast_mut() };
    let name = ast.add_utf8("a");
    program.visit_mut_with(&mut Renamer { ast, name });
}

struct Renamer<'a, 'ast> {
    ast: &'a mut Ast<'ast>,
    name: AstUtf8,
}

impl<'ast> VisitMut<'ast> for Renamer<'_, 'ast> {
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    fn visit_mut_binding_identifier(
        &mut self,
        node: BindingIdentifier,
    ) -> Option<BindingIdentifier> {
        node.set_name(self.ast, self.name);
        None
    }

    fn visit_mut_identifier_name(&mut self, node: IdentifierName) -> Option<IdentifierName> {
        node.set_name(self.ast, self.name);
        None
    }

    fn visit_mut_identifier_reference(
        &mut self,
        node: IdentifierReference,
    ) -> Option<IdentifierReference> {
        node.set_name(self.ast, self.name);
        None
    }

    fn visit_mut_label_identifier(&mut self, node: LabelIdentifier) -> Option<LabelIdentifier> {
        node.set_name(self.ast, self.name);
        None
    }
}

pub fn remove_react_properties<'a>(_allocator: &'a Allocator, ctx: &mut AstCtx<'a>) {
    let program = ctx.root_program();
    // SAFETY: The visitor rebuilds attribute lists from this AST's existing handles.
    let ast = unsafe { ctx.ast_mut() };
    program.visit_mut_with(&mut PropertyRemover {
        ast,
        retained: Vec::new(),
    });
}

struct PropertyRemover<'a, 'ast> {
    ast: &'a mut Ast<'ast>,
    retained: Vec<JsxAttributeItem>,
}

impl<'ast> VisitMut<'ast> for PropertyRemover<'_, 'ast> {
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    fn visit_mut_jsx_opening_element(
        &mut self,
        node: JsxOpeningElement,
    ) -> Option<JsxOpeningElement> {
        self.remove_properties(node);
        node.visit_mut_children_with(self)
    }
}

impl PropertyRemover<'_, '_> {
    fn remove_properties(&mut self, node: JsxOpeningElement) {
        let attributes = node.attributes(self.ast);
        self.retained.clear();
        for slot in attributes.iter() {
            let item = self.ast.get_node_in_sub_range(slot);
            if !is_test_property(self.ast, item) {
                self.retained.push(item);
            }
        }
        if self.retained.len() != attributes.len() {
            let attributes = self.ast.add_sub_range(self.retained.iter().copied());
            node.set_attributes(self.ast, attributes);
        }
    }
}

fn is_test_property(ast: &Ast<'_>, item: JsxAttributeItem) -> bool {
    let JsxAttributeItemData::JsxAttribute(attribute) = ast.jsx_attribute_item_data(item) else {
        return false;
    };
    let JsxAttributeNameData::JsxIdentifier(name) =
        ast.jsx_attribute_name_data(attribute.name(ast))
    else {
        return false;
    };
    // The existing JS benchmark uses the single default pattern /^data-test/u.
    ast.get_utf8(name.name(ast)).starts_with("data-test")
}
