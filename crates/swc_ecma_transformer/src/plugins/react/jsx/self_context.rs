use swc_next_ecma_ast::{Ast, MethodDefinitionKind, NodeId, NodeKindData};

pub(super) struct JsxSelfContext {
    environment: SelfEnvironment,
    environments: Vec<(NodeId, SelfEnvironment)>,
}

#[derive(Clone, Copy)]
struct SelfEnvironment {
    allowed: bool,
    derived_class: bool,
    derived_constructor: Option<NodeId>,
    field_initializer: Option<NodeId>,
}

impl JsxSelfContext {
    pub(super) fn new() -> Self {
        Self {
            environment: SelfEnvironment {
                allowed: true,
                derived_class: false,
                derived_constructor: None,
                field_initializer: None,
            },
            environments: Vec::new(),
        }
    }

    pub(super) fn can_add_self(&self) -> bool {
        self.environment.allowed
    }

    pub(super) fn is_empty(&self) -> bool {
        self.environments.is_empty()
    }

    pub(super) fn enter_node(&mut self, node: NodeKindData, ast: &Ast<'_>) {
        let previous = self.environment;
        let initializer = self.environment.field_initializer == Some(node.node_id());
        if initializer {
            self.environment.allowed = true;
        }
        match node {
            NodeKindData::Class(class) => {
                self.environment.derived_class = class.super_class(ast).is_some();
            }
            NodeKindData::MethodDefinition(method) => {
                self.environment.derived_constructor = (self.environment.derived_class
                    && method.kind(ast) == MethodDefinitionKind::Constructor)
                    .then(|| method.value(ast).node_id());
            }
            NodeKindData::Function(function) => {
                // Reading `this` for JSX metadata before `super()` would throw.
                // Arrows inherit this restriction from the constructor.
                self.environment.allowed =
                    self.environment.derived_constructor != Some(function.node_id());
            }
            // Heritage and computed keys retain the enclosing `this`.
            // Field initializers and static blocks establish their own environment.
            NodeKindData::PropertyDefinition(property) => {
                self.environment.field_initializer =
                    property.value(ast).map(|value| value.node_id());
            }
            NodeKindData::StaticBlock(_) => self.environment.allowed = true,
            _ if initializer => {}
            _ => return,
        }
        self.environments.push((node.node_id(), previous));
    }

    pub(super) fn leave_node(&mut self, node: NodeId) {
        if let Some(&(owner, environment)) = self.environments.last()
            && owner == node
        {
            self.environments.pop();
            self.environment = environment;
        }
    }
}
