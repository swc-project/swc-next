use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, AstCtx, AstUtf8, BindingIdentifier, IdentifierName, IdentifierReference, JsxAttributeItem,
    JsxAttributeItemData, JsxAttributeNameData, JsxOpeningElement, LabelIdentifier, VisitMut,
    VisitMutWith,
};

#[cfg(all(
    target_arch = "wasm32",
    not(feature = "react-remove-properties"),
    not(feature = "provider-walker")
))]
swc_next_ecma_ast::wasm_plugin!(rename);

#[cfg(all(
    target_arch = "wasm32",
    not(feature = "react-remove-properties"),
    feature = "provider-walker"
))]
swc_next_ecma_ast::wasm_plugin!(walk_rename);

#[cfg(all(
    target_arch = "wasm32",
    feature = "react-remove-properties",
    not(feature = "provider-walker")
))]
swc_next_ecma_ast::wasm_plugin!(remove_react_properties);

#[cfg(all(
    target_arch = "wasm32",
    feature = "react-remove-properties",
    feature = "provider-walker"
))]
swc_next_ecma_ast::wasm_plugin!(walk_remove_react_properties);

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

#[cfg(all(
    target_arch = "wasm32",
    feature = "provider-walker",
    not(feature = "react-remove-properties")
))]
fn walk_rename<'a>(_allocator: &'a Allocator, ctx: &mut AstCtx<'a>) {
    use swc_next_ecma_ast::{AstNode, NodeKind};

    const KINDS: [NodeKind; 4] = [
        NodeKind::BindingIdentifier,
        NodeKind::IdentifierName,
        NodeKind::IdentifierReference,
        NodeKind::LabelIdentifier,
    ];
    // SAFETY: The walk filters by concrete node kind and only changes names.
    let ast = unsafe { ctx.ast_mut() };
    let name = ast.add_utf8("a");
    for (kind, node) in ast.walk_nodes(KINDS) {
        unsafe {
            match kind {
                NodeKind::BindingIdentifier => {
                    BindingIdentifier::from_node_id_unchecked(node).set_name(ast, name)
                }
                NodeKind::IdentifierName => {
                    IdentifierName::from_node_id_unchecked(node).set_name(ast, name)
                }
                NodeKind::IdentifierReference => {
                    IdentifierReference::from_node_id_unchecked(node).set_name(ast, name)
                }
                NodeKind::LabelIdentifier => {
                    LabelIdentifier::from_node_id_unchecked(node).set_name(ast, name)
                }
                _ => unreachable!(),
            }
        }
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

#[cfg(all(
    target_arch = "wasm32",
    feature = "provider-walker",
    feature = "react-remove-properties"
))]
fn walk_remove_react_properties<'a>(_allocator: &'a Allocator, ctx: &mut AstCtx<'a>) {
    use swc_next_ecma_ast::{AstNode, NodeKind};

    // SAFETY: The visitor retains valid handles and only edits attribute lists.
    let ast = unsafe { ctx.ast_mut() };
    let mut visitor = PropertyRemover {
        ast,
        retained: Vec::new(),
    };
    for (_, node) in visitor.ast.walk_nodes([NodeKind::JsxOpeningElement]) {
        // SAFETY: The walk selected only JSX opening elements.
        visitor.remove_properties(unsafe { JsxOpeningElement::from_node_id_unchecked(node) });
    }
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
