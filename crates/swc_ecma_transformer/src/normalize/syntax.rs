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
    pub(crate) jsx: bool,
    pub(crate) typescript: TsSyntax,
    pub(crate) object_rest: bool,
    pub(crate) for_await: bool,
    pub(crate) lower_regexp: bool,
}

// Most rows need no field reads. Build the quick check from the same
// match arms so a new detector cannot be left out of the scan.
// #[once] stops field reads for this kind after the first successful
// match, including its guard. Keep checking kinds that can report several
// features or require edits at each occurrence.
macro_rules! matching_nodes {
    (@once $pending:ident) => { *$pending = false };
    (fn record(&mut $state:ident, $ast:ident, $lowering:ident) {
        $($(#[$mode:ident])? $($kind:ident($value:pat_param))|+ $(if $guard:expr)? => $body:expr,)*
    }) => {
        pub(super) const VISIT: [bool; NodeKind::COUNT as usize] = {
            let mut kinds = [false; NodeKind::COUNT as usize];
            $($(kinds[NodeKind::$kind as usize] = true;)+)*
            kinds
        };
        #[inline(always)]
        pub(super) fn record(
            &mut $state,
            $ast: &mut Ast<'_>,
            node: NodeKindData,
            $lowering: FeatureSet,
            pending: &mut bool,
        ) {
            let feature = match node {
                $($(NodeKindData::$kind($value))|+ $(if $guard)? => {
                    $(matching_nodes!(@$mode pending);)?
                    $body
                },)*
                _ => return,
            };
            $state.syntax.present.insert(feature);
        }
    };
}

impl super::State {
    matching_nodes! {
        fn record(&mut self, ast, lowering) {
            ParenthesizedExpression(paren) => {
                self.unwrap(ast, paren.node_id(), paren.expression(ast).node_id());
                return;
            },
            TsNonNullExpression(assertion) => {
                self.unwrap(ast, assertion.node_id(), assertion.expression(ast).node_id());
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
            #[once]
            Decorator(_) => {
                self.syntax.decorators = true;
                return;
            },
            #[once]
            JsxElement(_) | JsxFragment(_) => {
                self.syntax.jsx = true;
                return;
            },
            TsEnumDeclaration(decl) => {
                self.syntax.typescript.insert(if decl.is_const(ast) {
                    TsSyntax::CONST_ENUM
                } else {
                    TsSyntax::ENUM
                });
                return;
            },
            #[once]
            TsModuleDeclaration(_) => {
                self.syntax.typescript.insert(TsSyntax::NAMESPACE);
                return;
            },
            #[once]
            TsImportEqualsDeclaration(_) => {
                self.syntax.typescript.insert(TsSyntax::IMPORT_EQUALS);
                return;
            },
            // Recovered imports and exports can also appear in a block
            // or as the sole statement of a branch.
            #[once]
            TsFunction(_) | TsTypeAliasDeclaration(_) | TsInterfaceDeclaration(_)
            | TsGlobalDeclaration(_) | TsNamespaceExportDeclaration(_) | TsExportAssignment(_)
            | ImportDeclaration(_) | ExportNamedDeclaration(_) | ExportDefaultDeclaration(_) => {
                self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                return;
            },
            #[once]
            Class(class) if class.declare(ast) => {
                self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                return;
            },
            #[once]
            TsAsExpression(_) | TsTypeAssertion(_) | TsSatisfiesExpression(_)
            | TsInstantiationExpression(_) => {
                self.syntax.typescript.insert(TsSyntax::EXPRESSION_WRAPPER);
                return;
            },
            #[once]
            TsTypeParameterInstantiation(_) => {
                self.syntax.typescript.insert(TsSyntax::TYPE_ARGUMENTS);
                return;
            },
            #[once]
            TsParameterProperty(_) => {
                self.syntax.typescript.insert(TsSyntax::PARAMETER_PROPERTY);
                return;
            },
            PropertyDefinition(field) => {
                // Auto-accessors share decorator lowering even without an @.
                self.syntax.decorators |= field.accessor(ast);
                Feature::ClassFields
            },
            #[once]
            MethodDefinition(method)
                if method
                    .key(ast)
                    .as_expr(ast)
                    .is_some_and(|key| key.is_private_identifier(ast)) =>
            {
                Feature::PrivateMethods
            },
            #[once]
            StaticBlock(_) => Feature::StaticBlocks,
            #[once]
            CatchClause(clause) if clause.param(ast).is_none() => Feature::OptionalCatchBinding,
            Function(function) if function.r#async(ast) => {
                if function.generator(ast) {
                    Feature::AsyncGenerators
                } else {
                    Feature::AsyncFunctions
                }
            },
            #[once]
            ArrowFunctionExpression(arrow) if arrow.r#async(ast) => Feature::AsyncFunctions,
            #[once]
            ForOfStatement(statement) if statement.r#await(ast) => {
                self.syntax.for_await = true;
                Feature::AsyncGenerators
            },
            VariableDeclaration(decl) => {
                if decl.declare(ast) {
                    self.syntax.typescript.insert(TsSyntax::ERASABLE_DECLARATION);
                }
                match decl.kind(ast) {
                    VariableKind::Using | VariableKind::AwaitUsing => {
                        Feature::ExplicitResourceManagement
                    }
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
            #[once]
            ObjectExpression(object) if object_rest_spread::has_spread(object, ast) => {
                Feature::ObjectRestSpread
            },
            #[once]
            ObjectPattern(pattern) if pattern.rest(ast).is_some() => {
                self.syntax.object_rest = true;
                Feature::ObjectRestSpread
            },
            #[once]
            BindingRestElement(rest) if nested_rest_binding::nested(rest, ast) => {
                Feature::NestedRestBinding
            },
            #[once]
            FormalParameterRest(rest) if nested_rest_binding::parameter(rest, ast) => {
                Feature::NestedRestBinding
            },
            #[once]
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
            #[once]
            LogicalExpression(logical)
                if logical.operator(ast) == LogicalOperator::NullishCoalescing =>
            {
                Feature::NullishCoalescing
            },
            #[once]
            ChainExpression(_) => Feature::OptionalChaining,
            RegExpLiteral(regex) => {
                let features = regexp::features(regex, ast);
                self.syntax.lower_regexp |= lowering.intersects(features);
                self.syntax.present = self.syntax.present.union(features);
                return;
            },
        }
    }
}
