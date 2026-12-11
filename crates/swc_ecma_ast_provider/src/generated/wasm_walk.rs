use swc_next_ecma_ast::{ffi::raw as storage, *};
pub(crate) fn walk(ast: &Ast<'_>, visit: &mut impl FnMut(NodeKind, NodeId)) {
    /// Dispatch on concrete nodes so each edge uses the same recursive loop.
    #[inline(never)]
    fn walk(ast: &Ast<'_>, id: NodeId, visit: &mut impl FnMut(NodeKind, NodeId)) {
        let kind = unsafe { storage::node_kind_unchecked(ast, id) };
        visit(kind, id);
        match kind {
            NodeKind::Program => {
                let node = unsafe { Program::from_node_id_unchecked(id) };
                for slot in node.directives(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.hashbang(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::Super => {}
            NodeKind::ThisExpression => {}
            NodeKind::StringLiteral => {}
            NodeKind::NumericLiteral => {}
            NodeKind::BigIntLiteral => {}
            NodeKind::BooleanLiteral => {}
            NodeKind::NullLiteral => {}
            NodeKind::RegExpLiteral => {}
            NodeKind::TemplateLiteral => {
                let node = unsafe { TemplateLiteral::from_node_id_unchecked(id) };
                for slot in node.quasis(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.expressions(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TemplateElement => {}
            NodeKind::IdentifierReference => {}
            NodeKind::PrivateIdentifier => {}
            NodeKind::BindingIdentifier => {}
            NodeKind::IdentifierName => {}
            NodeKind::LabelIdentifier => {}
            NodeKind::AssignmentPattern => {
                let node = unsafe { AssignmentPattern::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
            }
            NodeKind::BindingRestElement => {
                let node = unsafe { BindingRestElement::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::ArrayPattern => {
                let node = unsafe { ArrayPattern::from_node_id_unchecked(id) };
                for slot in node.elements(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    if let Some(child) = child {
                        walk(ast, child.node_id(), visit);
                    }
                }
                if let Some(child) = node.rest(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ObjectPattern => {
                let node = unsafe { ObjectPattern::from_node_id_unchecked(id) };
                for slot in node.properties(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.rest(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::BindingProperty => {
                let node = unsafe { BindingProperty::from_node_id_unchecked(id) };
                walk(ast, node.key(ast).node_id(), visit);
                walk(ast, node.value(ast).node_id(), visit);
            }
            NodeKind::BinaryExpression => {
                let node = unsafe { BinaryExpression::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
            }
            NodeKind::LogicalExpression => {
                let node = unsafe { LogicalExpression::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
            }
            NodeKind::ConditionalExpression => {
                let node = unsafe { ConditionalExpression::from_node_id_unchecked(id) };
                walk(ast, node.test(ast).node_id(), visit);
                walk(ast, node.consequent(ast).node_id(), visit);
                walk(ast, node.alternate(ast).node_id(), visit);
            }
            NodeKind::UnaryExpression => {
                let node = unsafe { UnaryExpression::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::UpdateExpression => {
                let node = unsafe { UpdateExpression::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::AssignmentExpression => {
                let node = unsafe { AssignmentExpression::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
            }
            NodeKind::VariableDeclaration => {
                let node = unsafe { VariableDeclaration::from_node_id_unchecked(id) };
                for slot in node.declarators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::VariableDeclarator => {
                let node = unsafe { VariableDeclarator::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.init(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::IfStatement => {
                let node = unsafe { IfStatement::from_node_id_unchecked(id) };
                walk(ast, node.test(ast).node_id(), visit);
                walk(ast, node.consequent(ast).node_id(), visit);
                if let Some(child) = node.alternate(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::SwitchStatement => {
                let node = unsafe { SwitchStatement::from_node_id_unchecked(id) };
                walk(ast, node.discriminant(ast).node_id(), visit);
                for slot in node.cases(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::SwitchCase => {
                let node = unsafe { SwitchCase::from_node_id_unchecked(id) };
                if let Some(child) = node.test(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.consequent(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ForStatement => {
                let node = unsafe { ForStatement::from_node_id_unchecked(id) };
                if let Some(child) = node.init(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.test(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.update(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::ForInStatement => {
                let node = unsafe { ForInStatement::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::ForOfStatement => {
                let node = unsafe { ForOfStatement::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::TryStatement => {
                let node = unsafe { TryStatement::from_node_id_unchecked(id) };
                walk(ast, node.block(ast).node_id(), visit);
                if let Some(child) = node.handler(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.finalizer(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::CatchClause => {
                let node = unsafe { CatchClause::from_node_id_unchecked(id) };
                if let Some(child) = node.param(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::BreakStatement => {
                let node = unsafe { BreakStatement::from_node_id_unchecked(id) };
                if let Some(child) = node.label(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ContinueStatement => {
                let node = unsafe { ContinueStatement::from_node_id_unchecked(id) };
                if let Some(child) = node.label(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::LabeledStatement => {
                let node = unsafe { LabeledStatement::from_node_id_unchecked(id) };
                walk(ast, node.label(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::ExpressionStatement => {
                let node = unsafe { ExpressionStatement::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::ReturnStatement => {
                let node = unsafe { ReturnStatement::from_node_id_unchecked(id) };
                if let Some(child) = node.argument(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ThrowStatement => {
                let node = unsafe { ThrowStatement::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::DebuggerStatement => {}
            NodeKind::EmptyStatement => {}
            NodeKind::Directive => {
                let node = unsafe { Directive::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::Decorator => {
                let node = unsafe { Decorator::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::Class => {
                let node = unsafe { Class::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.id(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.super_class(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.super_type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.implements(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::ClassBody => {
                let node = unsafe { ClassBody::from_node_id_unchecked(id) };
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::MethodDefinition => {
                let node = unsafe { MethodDefinition::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.key(ast).node_id(), visit);
                walk(ast, node.value(ast).node_id(), visit);
            }
            NodeKind::PropertyDefinition => {
                let node = unsafe { PropertyDefinition::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.key(ast).node_id(), visit);
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.value(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::StaticBlock => {
                let node = unsafe { StaticBlock::from_node_id_unchecked(id) };
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::Function => {
                let node = unsafe { Function::from_node_id_unchecked(id) };
                if let Some(child) = node.id(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.this_param(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                if let Some(child) = node.return_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::FunctionBody => {
                let node = unsafe { FunctionBody::from_node_id_unchecked(id) };
                for slot in node.directives(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::BlockStatement => {
                let node = unsafe { BlockStatement::from_node_id_unchecked(id) };
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::WhileStatement => {
                let node = unsafe { WhileStatement::from_node_id_unchecked(id) };
                walk(ast, node.test(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::DoWhileStatement => {
                let node = unsafe { DoWhileStatement::from_node_id_unchecked(id) };
                walk(ast, node.body(ast).node_id(), visit);
                walk(ast, node.test(ast).node_id(), visit);
            }
            NodeKind::WithStatement => {
                let node = unsafe { WithStatement::from_node_id_unchecked(id) };
                walk(ast, node.object(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::FormalParameters => {
                let node = unsafe { FormalParameters::from_node_id_unchecked(id) };
                for slot in node.items(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.rest(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::FormalParameter => {
                let node = unsafe { FormalParameter::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.pattern(ast).node_id(), visit);
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.initializer(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::FormalParameterRest => {
                let node = unsafe { FormalParameterRest::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.argument(ast).node_id(), visit);
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ArrayExpression => {
                let node = unsafe { ArrayExpression::from_node_id_unchecked(id) };
                for slot in node.elements(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    if let Some(child) = child {
                        walk(ast, child.node_id(), visit);
                    }
                }
            }
            NodeKind::ObjectExpression => {
                let node = unsafe { ObjectExpression::from_node_id_unchecked(id) };
                for slot in node.properties(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::SpreadElement => {
                let node = unsafe { SpreadElement::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::ObjectProperty => {
                let node = unsafe { ObjectProperty::from_node_id_unchecked(id) };
                walk(ast, node.key(ast).node_id(), visit);
                walk(ast, node.value(ast).node_id(), visit);
            }
            NodeKind::ParenthesizedExpression => {
                let node = unsafe { ParenthesizedExpression::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::ArrowFunctionExpression => {
                let node = unsafe { ArrowFunctionExpression::from_node_id_unchecked(id) };
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                if let Some(child) = node.return_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::SequenceExpression => {
                let node = unsafe { SequenceExpression::from_node_id_unchecked(id) };
                for slot in node.expressions(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::MemberExpression => {
                let node = unsafe { MemberExpression::from_node_id_unchecked(id) };
                walk(ast, node.object(ast).node_id(), visit);
                walk(ast, node.property(ast).node_id(), visit);
            }
            NodeKind::CallExpression => {
                let node = unsafe { CallExpression::from_node_id_unchecked(id) };
                walk(ast, node.callee(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.arguments(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ChainExpression => {
                let node = unsafe { ChainExpression::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::TaggedTemplateExpression => {
                let node = unsafe { TaggedTemplateExpression::from_node_id_unchecked(id) };
                walk(ast, node.tag(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.quasi(ast).node_id(), visit);
            }
            NodeKind::NewExpression => {
                let node = unsafe { NewExpression::from_node_id_unchecked(id) };
                walk(ast, node.callee(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.arguments(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::AwaitExpression => {
                let node = unsafe { AwaitExpression::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::YieldExpression => {
                let node = unsafe { YieldExpression::from_node_id_unchecked(id) };
                if let Some(child) = node.argument(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::MetaProperty => {
                let node = unsafe { MetaProperty::from_node_id_unchecked(id) };
                walk(ast, node.meta(ast).node_id(), visit);
                walk(ast, node.property(ast).node_id(), visit);
            }
            NodeKind::ImportExpression => {
                let node = unsafe { ImportExpression::from_node_id_unchecked(id) };
                walk(ast, node.source(ast).node_id(), visit);
                if let Some(child) = node.options(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ImportDeclaration => {
                let node = unsafe { ImportDeclaration::from_node_id_unchecked(id) };
                for slot in node.specifiers(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.source(ast).node_id(), visit);
                for slot in node.attributes(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ImportSpecifier => {
                let node = unsafe { ImportSpecifier::from_node_id_unchecked(id) };
                walk(ast, node.imported(ast).node_id(), visit);
                walk(ast, node.local(ast).node_id(), visit);
            }
            NodeKind::ImportDefaultSpecifier => {
                let node = unsafe { ImportDefaultSpecifier::from_node_id_unchecked(id) };
                walk(ast, node.local(ast).node_id(), visit);
            }
            NodeKind::ImportNamespaceSpecifier => {
                let node = unsafe { ImportNamespaceSpecifier::from_node_id_unchecked(id) };
                walk(ast, node.local(ast).node_id(), visit);
            }
            NodeKind::ImportAttribute => {
                let node = unsafe { ImportAttribute::from_node_id_unchecked(id) };
                walk(ast, node.key(ast).node_id(), visit);
                walk(ast, node.value(ast).node_id(), visit);
            }
            NodeKind::ExportNamedDeclaration => {
                let node = unsafe { ExportNamedDeclaration::from_node_id_unchecked(id) };
                if let Some(child) = node.declaration(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.specifiers(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.source(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.attributes(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ExportDefaultDeclaration => {
                let node = unsafe { ExportDefaultDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.declaration(ast).node_id(), visit);
            }
            NodeKind::ExportAllDeclaration => {
                let node = unsafe { ExportAllDeclaration::from_node_id_unchecked(id) };
                if let Some(child) = node.exported(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.source(ast).node_id(), visit);
                for slot in node.attributes(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::ExportSpecifier => {
                let node = unsafe { ExportSpecifier::from_node_id_unchecked(id) };
                walk(ast, node.local(ast).node_id(), visit);
                walk(ast, node.exported(ast).node_id(), visit);
            }
            NodeKind::Hashbang => {}
            NodeKind::TsFunction => {
                let node = unsafe { TsFunction::from_node_id_unchecked(id) };
                if let Some(child) = node.id(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.this_param(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                if let Some(child) = node.return_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsMethodDefinition => {
                let node = unsafe { TsMethodDefinition::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.key(ast).node_id(), visit);
                walk(ast, node.value(ast).node_id(), visit);
            }
            NodeKind::TsTypeAnnotation => {
                let node = unsafe { TsTypeAnnotation::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsAnyKeyword => {}
            NodeKind::TsUnknownKeyword => {}
            NodeKind::TsNeverKeyword => {}
            NodeKind::TsVoidKeyword => {}
            NodeKind::TsNullKeyword => {}
            NodeKind::TsUndefinedKeyword => {}
            NodeKind::TsStringKeyword => {}
            NodeKind::TsNumberKeyword => {}
            NodeKind::TsBigIntKeyword => {}
            NodeKind::TsBooleanKeyword => {}
            NodeKind::TsSymbolKeyword => {}
            NodeKind::TsObjectKeyword => {}
            NodeKind::TsIntrinsicKeyword => {}
            NodeKind::TsThisType => {}
            NodeKind::TsTypeReference => {
                let node = unsafe { TsTypeReference::from_node_id_unchecked(id) };
                walk(ast, node.type_name(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsQualifiedName => {
                let node = unsafe { TsQualifiedName::from_node_id_unchecked(id) };
                walk(ast, node.left(ast).node_id(), visit);
                walk(ast, node.right(ast).node_id(), visit);
            }
            NodeKind::TsTypeQuery => {
                let node = unsafe { TsTypeQuery::from_node_id_unchecked(id) };
                walk(ast, node.expr_name(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsImportType => {
                let node = unsafe { TsImportType::from_node_id_unchecked(id) };
                walk(ast, node.source(ast).node_id(), visit);
                if let Some(child) = node.options(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.qualifier(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsTypeParameter => {
                let node = unsafe { TsTypeParameter::from_node_id_unchecked(id) };
                walk(ast, node.name(ast).node_id(), visit);
                if let Some(child) = node.constraint(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.default(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsTypeParameterDeclaration => {
                let node = unsafe { TsTypeParameterDeclaration::from_node_id_unchecked(id) };
                for slot in node.params(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsTypeParameterInstantiation => {
                let node = unsafe { TsTypeParameterInstantiation::from_node_id_unchecked(id) };
                for slot in node.params(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsLiteralType => {
                let node = unsafe { TsLiteralType::from_node_id_unchecked(id) };
                walk(ast, node.literal(ast).node_id(), visit);
            }
            NodeKind::TsTemplateLiteralType => {
                let node = unsafe { TsTemplateLiteralType::from_node_id_unchecked(id) };
                for slot in node.quasis(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.types(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsArrayType => {
                let node = unsafe { TsArrayType::from_node_id_unchecked(id) };
                walk(ast, node.element_type(ast).node_id(), visit);
            }
            NodeKind::TsIndexedAccessType => {
                let node = unsafe { TsIndexedAccessType::from_node_id_unchecked(id) };
                walk(ast, node.object_type(ast).node_id(), visit);
                walk(ast, node.index_type(ast).node_id(), visit);
            }
            NodeKind::TsTupleType => {
                let node = unsafe { TsTupleType::from_node_id_unchecked(id) };
                for slot in node.element_types(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsNamedTupleMember => {
                let node = unsafe { TsNamedTupleMember::from_node_id_unchecked(id) };
                walk(ast, node.label(ast).node_id(), visit);
                walk(ast, node.element_type(ast).node_id(), visit);
            }
            NodeKind::TsOptionalType => {
                let node = unsafe { TsOptionalType::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsRestType => {
                let node = unsafe { TsRestType::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsJsDocNullableType => {
                let node = unsafe { TsJsDocNullableType::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsJsDocNonNullableType => {
                let node = unsafe { TsJsDocNonNullableType::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsJsDocUnknownType => {}
            NodeKind::TsUnionType => {
                let node = unsafe { TsUnionType::from_node_id_unchecked(id) };
                for slot in node.types(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsIntersectionType => {
                let node = unsafe { TsIntersectionType::from_node_id_unchecked(id) };
                for slot in node.types(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsConditionalType => {
                let node = unsafe { TsConditionalType::from_node_id_unchecked(id) };
                walk(ast, node.check_type(ast).node_id(), visit);
                walk(ast, node.extends_type(ast).node_id(), visit);
                walk(ast, node.true_type(ast).node_id(), visit);
                walk(ast, node.false_type(ast).node_id(), visit);
            }
            NodeKind::TsInferType => {
                let node = unsafe { TsInferType::from_node_id_unchecked(id) };
                walk(ast, node.type_parameter(ast).node_id(), visit);
            }
            NodeKind::TsTypeOperator => {
                let node = unsafe { TsTypeOperator::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsParenthesizedType => {
                let node = unsafe { TsParenthesizedType::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsFunctionType => {
                let node = unsafe { TsFunctionType::from_node_id_unchecked(id) };
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.this_param(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                walk(ast, node.return_type(ast).node_id(), visit);
            }
            NodeKind::TsConstructorType => {
                let node = unsafe { TsConstructorType::from_node_id_unchecked(id) };
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                walk(ast, node.return_type(ast).node_id(), visit);
            }
            NodeKind::TsTypePredicate => {
                let node = unsafe { TsTypePredicate::from_node_id_unchecked(id) };
                walk(ast, node.parameter_name(ast).node_id(), visit);
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsTypeLiteral => {
                let node = unsafe { TsTypeLiteral::from_node_id_unchecked(id) };
                for slot in node.members(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsMappedType => {
                let node = unsafe { TsMappedType::from_node_id_unchecked(id) };
                walk(ast, node.key(ast).node_id(), visit);
                walk(ast, node.constraint(ast).node_id(), visit);
                if let Some(child) = node.name_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsPropertySignature => {
                let node = unsafe { TsPropertySignature::from_node_id_unchecked(id) };
                walk(ast, node.key(ast).node_id(), visit);
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsMethodSignature => {
                let node = unsafe { TsMethodSignature::from_node_id_unchecked(id) };
                walk(ast, node.key(ast).node_id(), visit);
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.this_param(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                if let Some(child) = node.return_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsCallSignatureDeclaration => {
                let node = unsafe { TsCallSignatureDeclaration::from_node_id_unchecked(id) };
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.this_param(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                if let Some(child) = node.return_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsConstructSignatureDeclaration => {
                let node = unsafe { TsConstructSignatureDeclaration::from_node_id_unchecked(id) };
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.params(ast).node_id(), visit);
                if let Some(child) = node.return_type(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsIndexSignature => {
                let node = unsafe { TsIndexSignature::from_node_id_unchecked(id) };
                for slot in node.parameters(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsTypeAliasDeclaration => {
                let node = unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsInterfaceDeclaration => {
                let node = unsafe { TsInterfaceDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                if let Some(child) = node.type_parameters(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.extends(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::TsInterfaceBody => {
                let node = unsafe { TsInterfaceBody::from_node_id_unchecked(id) };
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsInterfaceHeritage => {
                let node = unsafe { TsInterfaceHeritage::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsClassImplements => {
                let node = unsafe { TsClassImplements::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsEnumDeclaration => {
                let node = unsafe { TsEnumDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::TsEnumBody => {
                let node = unsafe { TsEnumBody::from_node_id_unchecked(id) };
                for slot in node.members(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsEnumMember => {
                let node = unsafe { TsEnumMember::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                if let Some(child) = node.initializer(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsModuleDeclaration => {
                let node = unsafe { TsModuleDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                if let Some(child) = node.attributes(ast) {
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.body(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsModuleBlock => {
                let node = unsafe { TsModuleBlock::from_node_id_unchecked(id) };
                for slot in node.directives(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.body(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsGlobalDeclaration => {
                let node = unsafe { TsGlobalDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                walk(ast, node.body(ast).node_id(), visit);
            }
            NodeKind::TsParameterProperty => {
                let node = unsafe { TsParameterProperty::from_node_id_unchecked(id) };
                for slot in node.decorators(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.parameter(ast).node_id(), visit);
            }
            NodeKind::TsThisParameter => {
                let node = unsafe { TsThisParameter::from_node_id_unchecked(id) };
                if let Some(child) = node.type_annotation(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::TsAsExpression => {
                let node = unsafe { TsAsExpression::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsSatisfiesExpression => {
                let node = unsafe { TsSatisfiesExpression::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::TsTypeAssertion => {
                let node = unsafe { TsTypeAssertion::from_node_id_unchecked(id) };
                walk(ast, node.type_annotation(ast).node_id(), visit);
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::TsNonNullExpression => {
                let node = unsafe { TsNonNullExpression::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::TsInstantiationExpression => {
                let node = unsafe { TsInstantiationExpression::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
                walk(ast, node.type_arguments(ast).node_id(), visit);
            }
            NodeKind::TsExportAssignment => {
                let node = unsafe { TsExportAssignment::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::TsNamespaceExportDeclaration => {
                let node = unsafe { TsNamespaceExportDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
            }
            NodeKind::TsImportEqualsDeclaration => {
                let node = unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(id) };
                walk(ast, node.id(ast).node_id(), visit);
                walk(ast, node.module_reference(ast).node_id(), visit);
            }
            NodeKind::TsExternalModuleReference => {
                let node = unsafe { TsExternalModuleReference::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::TsIndexSignatureParameter => {
                let node = unsafe { TsIndexSignatureParameter::from_node_id_unchecked(id) };
                walk(ast, node.name(ast).node_id(), visit);
                walk(ast, node.type_annotation(ast).node_id(), visit);
            }
            NodeKind::JsxElement => {
                let node = unsafe { JsxElement::from_node_id_unchecked(id) };
                walk(ast, node.opening_element(ast).node_id(), visit);
                for slot in node.children(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                if let Some(child) = node.closing_element(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::JsxOpeningElement => {
                let node = unsafe { JsxOpeningElement::from_node_id_unchecked(id) };
                walk(ast, node.name(ast).node_id(), visit);
                if let Some(child) = node.type_arguments(ast) {
                    walk(ast, child.node_id(), visit);
                }
                for slot in node.attributes(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::JsxClosingElement => {
                let node = unsafe { JsxClosingElement::from_node_id_unchecked(id) };
                walk(ast, node.name(ast).node_id(), visit);
            }
            NodeKind::JsxFragment => {
                let node = unsafe { JsxFragment::from_node_id_unchecked(id) };
                walk(ast, node.opening_fragment(ast).node_id(), visit);
                for slot in node.children(ast).iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    walk(ast, child.node_id(), visit);
                }
                walk(ast, node.closing_fragment(ast).node_id(), visit);
            }
            NodeKind::JsxOpeningFragment => {}
            NodeKind::JsxClosingFragment => {}
            NodeKind::JsxIdentifier => {}
            NodeKind::JsxNamespacedName => {
                let node = unsafe { JsxNamespacedName::from_node_id_unchecked(id) };
                walk(ast, node.namespace(ast).node_id(), visit);
                walk(ast, node.name(ast).node_id(), visit);
            }
            NodeKind::JsxMemberExpression => {
                let node = unsafe { JsxMemberExpression::from_node_id_unchecked(id) };
                walk(ast, node.object(ast).node_id(), visit);
                walk(ast, node.property(ast).node_id(), visit);
            }
            NodeKind::JsxAttribute => {
                let node = unsafe { JsxAttribute::from_node_id_unchecked(id) };
                walk(ast, node.name(ast).node_id(), visit);
                if let Some(child) = node.value(ast) {
                    walk(ast, child.node_id(), visit);
                }
            }
            NodeKind::JsxSpreadAttribute => {
                let node = unsafe { JsxSpreadAttribute::from_node_id_unchecked(id) };
                walk(ast, node.argument(ast).node_id(), visit);
            }
            NodeKind::JsxExpressionContainer => {
                let node = unsafe { JsxExpressionContainer::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
            NodeKind::JsxEmptyExpression => {}
            NodeKind::JsxText => {}
            NodeKind::JsxSpreadChild => {
                let node = unsafe { JsxSpreadChild::from_node_id_unchecked(id) };
                walk(ast, node.expression(ast).node_id(), visit);
            }
        }
    }
    walk(ast, storage::root(ast).expect("AST has no root"), visit);
}
