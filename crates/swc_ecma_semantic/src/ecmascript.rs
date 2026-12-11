use swc_next_ecma_ast::{
    Ast, FormalParameterItemData, FormalParameters, NodeId, NodeKind, NodeKindData,
    TsImportEqualsDeclaration, TsModuleReferenceData, TsTypeNameData,
};

pub(crate) fn import_equals_reference_node(
    tree: &Ast<'_>,
    declaration: TsImportEqualsDeclaration,
) -> Option<NodeId> {
    let target = declaration.module_reference(tree);
    let TsModuleReferenceData::TsTypeName(name) = tree.ts_module_reference_data(target) else {
        return None;
    };
    let mut root = name.node_id();
    while let NodeKindData::TsQualifiedName(qualified) = tree.kind_data(root) {
        root = qualified.left(tree).node_id();
    }
    Some(root)
}

pub(crate) fn import_equals_target_node(
    tree: &Ast<'_>,
    declaration: TsImportEqualsDeclaration,
) -> Option<NodeId> {
    let target = declaration.module_reference(tree);
    let TsModuleReferenceData::TsTypeName(name) = tree.ts_module_reference_data(target) else {
        return None;
    };
    Some(match tree.ts_type_name_data(name) {
        TsTypeNameData::IdentifierReference(ident) => ident.node_id(),
        TsTypeNameData::TsQualifiedName(qualified) => qualified.right(tree).node_id(),
    })
}

pub(crate) fn unwrap_parentheses(tree: &Ast<'_>, mut node: NodeId) -> NodeId {
    while let NodeKindData::ParenthesizedExpression(parenthesized) = tree.kind_data(node) {
        node = parenthesized.expression(tree).node_id();
    }
    node
}

/// <https://tc39.es/ecma262/#sec-static-semantics-containsexpression>
///
/// The first expression contained in the parameter list, a default
/// initializer or a computed property key. Plain destructuring without
/// either contains no expression.
pub(crate) fn find_parameter_expression(
    tree: &Ast<'_>,
    params: FormalParameters,
) -> Option<NodeId> {
    for parameter in params.items(tree).iter() {
        let item = tree.get_node_in_sub_range(parameter);
        let parameter = match tree.formal_parameter_item_data(item) {
            FormalParameterItemData::FormalParameter(parameter) => parameter,
            FormalParameterItemData::TsParameterProperty(property) => property.parameter(tree),
        };
        if let Some(initializer) = parameter.initializer(tree) {
            return Some(initializer.node_id());
        }
        let pattern = parameter.pattern(tree).node_id();
        if let Some(found) = find_pattern_expression(tree, Some(pattern)) {
            return Some(found);
        }
    }
    params
        .rest(tree)
        .and_then(|rest| find_pattern_expression(tree, Some(rest.argument(tree).node_id())))
}

/// <https://tc39.es/ecma262/#sec-static-semantics-containsexpression>
///
/// The first expression contained in one binding pattern, see
/// [`find_parameter_expression`]. Safe to call with `None`.
pub(crate) fn find_pattern_expression(tree: &Ast<'_>, pattern: Option<NodeId>) -> Option<NodeId> {
    let pattern = pattern?;
    match tree.kind_data(pattern) {
        NodeKindData::AssignmentPattern(_) => Some(pattern),
        NodeKindData::BindingRestElement(rest) => {
            find_pattern_expression(tree, Some(rest.argument(tree).node_id()))
        }
        NodeKindData::ArrayPattern(array) => {
            for element in array.elements(tree).iter() {
                let element = tree.get_node_in_sub_range(element);
                if let Some(found) = element
                    .and_then(|element| find_pattern_expression(tree, Some(element.node_id())))
                {
                    return Some(found);
                }
            }
            array
                .rest(tree)
                .and_then(|rest| find_pattern_expression(tree, Some(rest.node_id())))
        }
        NodeKindData::ObjectPattern(object) => {
            for property in object.properties(tree).iter() {
                let property = tree.get_node_in_sub_range(property);
                if property.computed(tree) {
                    return Some(property.key(tree).node_id());
                }
                if let Some(found) =
                    find_pattern_expression(tree, Some(property.value(tree).node_id()))
                {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// <https://tc39.es/ecma262/#sec-static-semantics-issimpleparameterlist>
pub(crate) fn find_non_simple_parameter(
    tree: &Ast<'_>,
    params: FormalParameters,
) -> Option<NodeId> {
    if let Some(rest) = params.rest(tree) {
        return Some(rest.node_id());
    }

    for parameter in params.items(tree).iter() {
        let item = tree.get_node_in_sub_range(parameter);
        let parameter = match tree.formal_parameter_item_data(item) {
            FormalParameterItemData::FormalParameter(parameter) => parameter,
            FormalParameterItemData::TsParameterProperty(property) => property.parameter(tree),
        };
        if parameter.initializer(tree).is_some() {
            return Some(parameter.node_id());
        }
        let pattern = parameter.pattern(tree).node_id();
        if !matches!(tree.node_kind(pattern), NodeKind::BindingIdentifier) {
            return Some(pattern);
        }
    }

    None
}
