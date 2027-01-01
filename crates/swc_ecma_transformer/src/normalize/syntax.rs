use swc_next_ecma_ast::{
    AssignmentOperator, Ast, BinaryOperator, LogicalOperator, NodeKind, NodeKindData, VariableKind,
};

use crate::plugins::typescript::Syntax as TsSyntax;
use crate::{
    Feature, FeatureSet,
    plugins::{json_strings, nested_rest_binding, numeric_separator, object_rest_spread, regexp},
};

/// Syntax present after preparation. Detached parser nodes can enable an
/// extra hook, so each hook still verifies the current node before rewriting.
#[derive(Default)]
pub(crate) struct Syntax {
    pub(crate) present: FeatureSet,
    pub(crate) decorators: bool,
    pub(crate) typescript: TsSyntax,
    pub(crate) object_rest: bool,
    pub(crate) for_await: bool,
    pub(crate) lower_regexp: bool,
}

// Most rows need no field reads. Build the quick check from the same
// match arms so a new detector cannot be left out of the scan.
macro_rules! matching_nodes {
    ($node:ident, $($($kind:ident($value:pat_param))|+ $(if $guard:expr)? => $body:expr,)*) => {{
        const VISIT: [bool; NodeKind::COUNT as usize] = {
            let mut kinds = [false; NodeKind::COUNT as usize];
            $($(kinds[NodeKind::$kind as usize] = true;)+)*
            kinds
        };
        if !VISIT[$node.kind() as usize] {
            return;
        }
        match $node {
            $($(NodeKindData::$kind($value))|+ $(if $guard)? => $body,)*
            _ => return,
        }
    }};
}

impl super::State {
    #[inline(always)]
    pub(super) fn record(&mut self, ast: &mut Ast<'_>, node: NodeKindData, lowering: FeatureSet) {
        let feature = matching_nodes! { node,
            ParenthesizedExpression(paren) => {
                self.unwrap(ast, paren.node_id(), paren.expression(ast).node_id());
                return;
            },
            SequenceExpression(sequence) => {
                self.sequence(ast, sequence);
                return;
            },
            // Finish spelling edits here, including literals in retained types.
            // They alone never require a bound tree.
            NumericLiteral(n) => {
                if lowering.contains(Feature::NumericSeparator) {
                    numeric_separator::number(n, ast);
                } else if n
                    .raw(ast)
                    .is_some_and(|raw| raw.len() >= 3 && ast.get_utf8(raw).contains('_'))
                {
                    self.syntax.present.insert(Feature::NumericSeparator);
                }
                return;
            },
            BigIntLiteral(n) => {
                if lowering.contains(Feature::NumericSeparator) {
                    if !lowering.contains(Feature::BigInt) {
                        numeric_separator::bigint(n, ast);
                    }
                } else if ast.get_utf8(n.raw(ast)).contains('_') {
                    self.syntax.present.insert(Feature::NumericSeparator);
                }
                Feature::BigInt
            },
            Directive(directive) => {
                if lowering.contains(Feature::JsonStrings) {
                    json_strings::lower(directive, ast);
                } else if json_strings::needs_escape(directive, ast) {
                    self.syntax.present.insert(Feature::JsonStrings);
                }
                return;
            },
            Decorator(_) => {
                self.syntax.decorators = true;
                return;
            },
            TsEnumDeclaration(_) | TsModuleDeclaration(_) | TsImportEqualsDeclaration(_) => {
                self.syntax.typescript.insert(TsSyntax::RUNTIME_DECLARATION);
                return;
            },
            // Recovered imports and exports can also appear in a block
            // or as the sole statement of a branch.
            TsFunction(_) | TsTypeAliasDeclaration(_) | TsInterfaceDeclaration(_)
            | TsGlobalDeclaration(_) | TsNamespaceExportDeclaration(_) | TsExportAssignment(_)
            | ImportDeclaration(_) | ExportNamedDeclaration(_) | ExportDefaultDeclaration(_) => {
                self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                return;
            },
            Class(class) if class.declare(ast) => {
                self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                return;
            },
            TsAsExpression(_) | TsTypeAssertion(_) | TsSatisfiesExpression(_)
            | TsNonNullExpression(_) | TsInstantiationExpression(_) => {
                self.syntax.typescript.insert(TsSyntax::EXPRESSION_WRAPPER);
                return;
            },
            TsTypeParameterInstantiation(_) => {
                self.syntax.typescript.insert(TsSyntax::TYPE_ARGUMENTS);
                return;
            },
            TsParameterProperty(_) => {
                self.syntax.typescript.insert(TsSyntax::PARAMETER_PROPERTY);
                return;
            },
            PropertyDefinition(field) => {
                // Auto-accessors share decorator lowering even without an @.
                self.syntax.decorators |= field.accessor(ast);
                Feature::ClassFields
            },
            MethodDefinition(method)
                if method
                    .key(ast)
                    .as_expr(ast)
                    .is_some_and(|key| key.is_private_identifier(ast)) =>
            {
                Feature::PrivateMethods
            },
            StaticBlock(_) => Feature::StaticBlocks,
            CatchClause(clause) if clause.param(ast).is_none() => Feature::OptionalCatchBinding,
            Function(function) if function.r#async(ast) => {
                if function.generator(ast) {
                    Feature::AsyncGenerators
                } else {
                    Feature::AsyncFunctions
                }
            },
            ArrowFunctionExpression(arrow) if arrow.r#async(ast) => Feature::AsyncFunctions,
            ForOfStatement(statement) if statement.r#await(ast) => {
                self.syntax.for_await = true;
                Feature::AsyncGenerators
            },
            VariableDeclaration(decl) => {
                if decl.declare(ast) {
                    self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                }
                match decl.kind(ast) {
                    VariableKind::Using | VariableKind::AwaitUsing => Feature::ExplicitResourceManagement,
                    _ => return,
                }
            },
            ExportAllDeclaration(export) => {
                self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                if export.exported(ast).is_none() {
                    return;
                }
                Feature::ExportNamespaceFrom
            },
            ObjectExpression(object)
                if !self.syntax.present.contains(Feature::ObjectRestSpread)
                    && object_rest_spread::has_spread(object, ast) =>
            {
                Feature::ObjectRestSpread
            },
            ObjectPattern(pattern) if pattern.rest(ast).is_some() => {
                self.syntax.object_rest = true;
                Feature::ObjectRestSpread
            },
            BindingRestElement(rest) if nested_rest_binding::nested(rest, ast) => Feature::NestedRestBinding,
            FormalParameterRest(rest) if nested_rest_binding::parameter(rest, ast) => Feature::NestedRestBinding,
            TemplateElement(element) if element.is_cooked_undefined(ast) => {
                Feature::TemplateLiteralRevision
            },
            AssignmentExpression(assignment) => match assignment.operator(ast) {
                AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::NullishAssign => Feature::LogicalAssignment,
                AssignmentOperator::ExponentAssign => Feature::Exponentiation,
                _ => return,
            },
            BinaryExpression(binary) => match binary.operator(ast) {
                BinaryOperator::Exponent => Feature::Exponentiation,
                BinaryOperator::In if binary.left(ast).is_private_identifier(ast) => {
                    Feature::PrivateInObject
                }
                _ => return,
            },
            LogicalExpression(logical)
                if logical.operator(ast) == LogicalOperator::NullishCoalescing =>
            {
                Feature::NullishCoalescing
            },
            ChainExpression(_) => Feature::OptionalChaining,
            RegExpLiteral(regex) => {
                let features = regexp::features(regex, ast);
                self.syntax.lower_regexp |= lowering.intersects(features);
                self.syntax.present = self.syntax.present.union(features);
                return;
            },
        };
        self.syntax.present.insert(feature);
    }
}
