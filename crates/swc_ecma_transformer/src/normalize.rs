//! Prepare parsed trees before semantic analysis so bindings describe the
//! same nodes that lowering will visit.

use swc_next_ecma_ast::{
    ArrayPattern, ArrowFunctionExpression, AssignmentOperator, Ast, AstCtx, BigIntLiteral,
    BinaryOperator, CatchClause, Decorator, Directive, ExportAllDeclaration, Expr, ExprData,
    ForOfStatement, FormalParameters, Function, GetSpan, LogicalOperator, MethodDefinition,
    NumericLiteral, ObjectPattern, ObjectPropertyKind, PropertyDefinition, SequenceExpression,
    Span, StaticBlock, SubRange, TemplateElement, TsInterfaceDeclaration, TsIntersectionType,
    TsType, TsTypeAliasDeclaration, TsTypeData, TsUnionType, VariableDeclaration, VariableKind,
    VisitMut, VisitMutWith,
};

use crate::{
    Feature, FeatureSet, TransformerOptions,
    context::CommentState,
    plugins::{json_strings, nested_rest_binding, numeric_separator},
};

/// Use [`Self::prepare`] when the transform options are known.
pub struct Normalizer {}

impl Normalizer {
    /// Normalize expressions and TypeScript types, including nested unions
    /// and intersections. Use [`Self::normalize_runtime`] before type erasure.
    pub fn normalize(ast: &mut AstCtx<'_>) {
        Self::run::<true>(ast, FeatureSet::empty());
    }

    /// Normalize runtime expressions while retaining TypeScript declaration shapes.
    pub fn normalize_runtime(ast: &mut AstCtx<'_>) {
        Self::run::<false>(ast, FeatureSet::empty());
    }

    /// Normalize in place and return whether lowering needs a bound tree.
    ///
    /// This walk can finish rewrites that only change literal spelling.
    /// A negative result lets the caller skip the driver for this tree and
    /// these options. Run analysis independently if diagnostics are needed.
    /// Changing the tree or options invalidates the decision.
    pub fn prepare(ast: &mut AstCtx<'_>, options: &TransformerOptions) -> bool {
        if options.typescript.is_some() {
            Self::normalize_runtime(ast);
            return true;
        }
        if options.jsx.is_some()
            || options.polyfill.is_some()
            || options
                .define
                .as_ref()
                .is_some_and(|defines| !defines.is_empty())
            || (options.module.format != crate::ModuleFormat::Preserve && ast.is_module())
        {
            Self::normalize(ast);
            return true;
        }

        let lowering = options.features.lowering(options.supported);
        let facts = Self::run::<true>(ast, lowering);
        (options.decorators.is_some() && facts.decorators)
            || lowering.intersection(facts.present) != FeatureSet::empty()
    }

    fn run<const NORMALIZE_TYPES: bool>(ast: &mut AstCtx<'_>, lowering: FeatureSet) -> SyntaxFacts {
        let program = ast.root_program();
        // SAFETY: The root and all visited handles belong to this AST.
        let ast = unsafe { ast.ast_mut() };
        let mut pass = NormalizePass::<NORMALIZE_TYPES> {
            ast,
            comments: CommentState::default(),
            facts: SyntaxFacts::default(),
            lowering,
        };
        program.visit_mut_children_with(&mut pass);
        pass.comments.flush(pass.ast);
        pass.facts
    }
}

/// Collected on the existing normalization walk and consumed before lowering.
#[derive(Default)]
struct SyntaxFacts {
    present: FeatureSet,
    decorators: bool,
}

struct NormalizePass<'visit, 'ast, const NORMALIZE_TYPES: bool> {
    ast: &'visit mut Ast<'ast>,
    comments: CommentState,
    facts: SyntaxFacts,
    lowering: FeatureSet,
}

#[derive(Clone, Copy)]
enum AssociativeType {
    Union(TsUnionType),
    Intersection(TsIntersectionType),
}

impl AssociativeType {
    fn types(self, ast: &Ast<'_>) -> SubRange<TsType> {
        match self {
            Self::Union(node) => node.types(ast),
            Self::Intersection(node) => node.types(ast),
        }
    }

    fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Union(node) => node.span(ast),
            Self::Intersection(node) => node.span(ast),
        }
    }

    fn nested_types(self, node: TsType, ast: &Ast<'_>) -> Option<SubRange<TsType>> {
        match (self, ast.ts_type_data(node)) {
            (Self::Union(_), TsTypeData::TsUnionType(node)) => Some(node.types(ast)),
            (Self::Intersection(_), TsTypeData::TsIntersectionType(node)) => Some(node.types(ast)),
            (_, TsTypeData::TsUnionType(node)) if node.types(ast).len() == 1 => {
                Some(node.types(ast))
            }
            (_, TsTypeData::TsIntersectionType(node)) if node.types(ast).len() == 1 => {
                Some(node.types(ast))
            }
            _ => None,
        }
    }

    fn set_types(self, ast: &mut Ast<'_>, types: SubRange<TsType>) {
        match self {
            Self::Union(node) => node.set_types(ast, types),
            Self::Intersection(node) => node.set_types(ast, types),
        }
    }
}

impl<const NORMALIZE_TYPES: bool> NormalizePass<'_, '_, NORMALIZE_TYPES> {
    fn record_replacement(&mut self, removed: Span, replacement: Span) {
        if !self.ast.comments().is_empty() {
            self.comments.inherit(replacement, removed);
        }
    }

    fn replacement_span(&self, flattened: &[Expr], start: usize) -> Option<Span> {
        let first = *flattened.get(start)?;
        let last = *flattened.last()?;
        let first_span = first.span(self.ast);
        let last_span = last.span(self.ast);
        Some(Span::new(first_span.start, last_span.end))
    }

    fn append_sequence_elements(&mut self, expression: Expr, flattened: &mut Vec<Expr>) {
        let start = flattened.len();
        match self.ast.expr_data(expression) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                let inner = parenthesized.expression(self.ast);
                self.append_sequence_elements(inner, flattened);
            }
            ExprData::SequenceExpression(sequence) => {
                for expression_id in sequence.expressions(self.ast).iter() {
                    let expression = self.ast.get_node_in_sub_range(expression_id);
                    self.append_sequence_elements(expression, flattened);
                }
            }
            _ => {
                flattened.push(expression);
                return;
            }
        }

        if !self.ast.comments().is_empty()
            && let Some(replacement) = self.replacement_span(flattened, start)
        {
            self.record_replacement(expression.span(self.ast), replacement);
        }
    }

    fn normalize_sequence(&mut self, sequence: SequenceExpression) -> Option<Expr> {
        let expressions = sequence.expressions(self.ast);
        // The parser already stores ordinary comma chains as a flat range.
        if expressions.len() > 1
            && !expressions.iter().any(|id| {
                let expr = self.ast.get_node_in_sub_range(id);
                expr.is_parenthesized_expression(self.ast) || expr.is_sequence_expression(self.ast)
            })
        {
            return None;
        }

        let mut flattened = Vec::with_capacity(expressions.len());
        for expression_id in expressions.iter() {
            let expression = self.ast.get_node_in_sub_range(expression_id);
            self.append_sequence_elements(expression, &mut flattened);
        }

        if flattened.len() == 1 {
            let replacement = flattened.pop().unwrap();
            self.record_replacement(sequence.span(self.ast), replacement.span(self.ast));
            return Some(replacement);
        }

        let expressions = self.ast.add_sub_range(flattened);
        sequence.set_expressions(self.ast, expressions);
        None
    }

    fn append_type_members(
        &mut self,
        outer: AssociativeType,
        node: TsType,
        flattened: &mut Vec<TsType>,
    ) -> Span {
        let removed = node.span(self.ast);
        if let TsTypeData::TsParenthesizedType(parenthesized) = self.ast.ts_type_data(node) {
            let inner = parenthesized.type_annotation(self.ast);
            let replacement = self.append_type_members(outer, inner, flattened);
            self.record_replacement(removed, replacement);
            return replacement;
        }
        let Some(members) = outer.nested_types(node, self.ast) else {
            let member = node.visit_mut_with(self).unwrap_or(node);
            flattened.push(member);
            return member.span(self.ast);
        };
        if members.len() == 1
            && let Some(member) = members.get_node(self.ast, 0)
        {
            let replacement = self.append_type_members(outer, member, flattened);
            self.record_replacement(removed, replacement);
            return replacement;
        }
        let start = flattened.len();
        for id in members.iter() {
            let member = self.ast.get_node_in_sub_range(id);
            self.append_type_members(outer, member, flattened);
        }
        if let (Some(first), Some(last)) = (flattened.get(start), flattened.last()) {
            let replacement = Span::new(first.span(self.ast).start, last.span(self.ast).end);
            self.record_replacement(removed, replacement);
            return replacement;
        }
        removed
    }

    fn normalize_type_list(&mut self, node: AssociativeType) -> Option<TsType> {
        let types = node.types(self.ast);
        if types.len() == 1 {
            let member = types.get_node(self.ast, 0)?;
            let replacement = member.visit_mut_with(self).unwrap_or(member);
            self.record_replacement(node.span(self.ast), replacement.span(self.ast));
            return Some(replacement);
        }

        // Keep flat lists in place. Collect nested members directly into the
        // outer list instead of allocating and copying a list at every level.
        let needs_flattening = types.iter().any(|id| {
            let member = self.ast.get_node_in_sub_range(id);
            matches!(
                self.ast.ts_type_data(member),
                TsTypeData::TsParenthesizedType(_)
            ) || node.nested_types(member, self.ast).is_some()
        });
        if !needs_flattening {
            types.visit_mut_with(self);
            return None;
        }

        let mut flattened = Vec::with_capacity(types.len());
        for id in types.iter() {
            let member = self.ast.get_node_in_sub_range(id);
            self.append_type_members(node, member, &mut flattened);
        }
        if flattened.len() == 1 {
            let replacement = flattened[0];
            self.record_replacement(node.span(self.ast), replacement.span(self.ast));
            return Some(replacement);
        }
        let types = self.ast.add_sub_range(flattened);
        node.set_types(self.ast, types);
        None
    }
}

impl<'ast, const NORMALIZE_TYPES: bool> VisitMut<'ast>
    for NormalizePass<'_, 'ast, NORMALIZE_TYPES>
{
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    fn visit_mut_catch_clause(&mut self, node: CatchClause) -> Option<CatchClause> {
        if node.param(self.ast).is_none() {
            self.facts.present.insert(Feature::OptionalCatchBinding);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_decorator(&mut self, node: Decorator) -> Option<Decorator> {
        self.facts.decorators = true;
        node.visit_mut_children_with(self)
    }

    fn visit_mut_property_definition(
        &mut self,
        node: PropertyDefinition,
    ) -> Option<PropertyDefinition> {
        self.facts.present.insert(Feature::ClassFields);
        // Auto-accessors share decorator lowering even without an @ expression.
        self.facts.decorators |= node.accessor(self.ast);
        node.visit_mut_children_with(self)
    }

    fn visit_mut_method_definition(&mut self, node: MethodDefinition) -> Option<MethodDefinition> {
        if node
            .key(self.ast)
            .as_expr(self.ast)
            .is_some_and(|key| key.is_private_identifier(self.ast))
        {
            self.facts.present.insert(Feature::PrivateMethods);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_static_block(&mut self, node: StaticBlock) -> Option<StaticBlock> {
        self.facts.present.insert(Feature::StaticBlocks);
        node.visit_mut_children_with(self)
    }

    fn visit_mut_function(&mut self, node: Function) -> Option<Function> {
        if node.r#async(self.ast) {
            self.facts.present.insert(if node.generator(self.ast) {
                Feature::AsyncGenerators
            } else {
                Feature::AsyncFunctions
            });
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_arrow_function_expression(
        &mut self,
        node: ArrowFunctionExpression,
    ) -> Option<ArrowFunctionExpression> {
        if node.r#async(self.ast) {
            self.facts.present.insert(Feature::AsyncFunctions);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_variable_declaration(
        &mut self,
        node: VariableDeclaration,
    ) -> Option<VariableDeclaration> {
        if matches!(
            node.kind(self.ast),
            VariableKind::Using | VariableKind::AwaitUsing
        ) {
            self.facts
                .present
                .insert(Feature::ExplicitResourceManagement);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_for_of_statement(&mut self, node: ForOfStatement) -> Option<ForOfStatement> {
        if node.r#await(self.ast) {
            self.facts.present.insert(Feature::AsyncGenerators);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_export_all_declaration(
        &mut self,
        node: ExportAllDeclaration,
    ) -> Option<ExportAllDeclaration> {
        if node.exported(self.ast).is_some() {
            self.facts.present.insert(Feature::ExportNamespaceFrom);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_object_property_kind(
        &mut self,
        node: ObjectPropertyKind,
    ) -> Option<ObjectPropertyKind> {
        if node.is_spread_element(self.ast) {
            self.facts.present.insert(Feature::ObjectRestSpread);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_template_element(&mut self, node: TemplateElement) -> Option<TemplateElement> {
        if node.is_cooked_undefined(self.ast) {
            self.facts.present.insert(Feature::TemplateLiteralRevision);
        }
        None
    }

    // If the driver is already required, leave these hooks to it. They also
    // cover nodes introduced after preparation, such as define replacements.
    fn visit_mut_directive(&mut self, node: Directive) -> Option<Directive> {
        if self.lowering.contains(Feature::JsonStrings) {
            json_strings::lower(node, self.ast);
        }
        None
    }

    fn visit_mut_numeric_literal(&mut self, node: NumericLiteral) -> Option<NumericLiteral> {
        if self.lowering.contains(Feature::NumericSeparator) {
            numeric_separator::number(node, self.ast);
        }
        None
    }

    fn visit_mut_big_int_literal(&mut self, node: BigIntLiteral) -> Option<BigIntLiteral> {
        self.facts.present.insert(Feature::BigInt);
        if self.lowering.contains(Feature::NumericSeparator)
            && !self.lowering.contains(Feature::BigInt)
        {
            numeric_separator::bigint(node, self.ast);
        }
        None
    }

    fn visit_mut_array_pattern(&mut self, node: ArrayPattern) -> Option<ArrayPattern> {
        if nested_rest_binding::in_array(node, self.ast) {
            self.facts.present.insert(Feature::NestedRestBinding);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_formal_parameters(&mut self, node: FormalParameters) -> Option<FormalParameters> {
        if nested_rest_binding::in_parameters(node, self.ast) {
            self.facts.present.insert(Feature::NestedRestBinding);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_object_pattern(&mut self, node: ObjectPattern) -> Option<ObjectPattern> {
        if node.rest(self.ast).is_some() {
            self.facts.present.insert(Feature::ObjectRestSpread);
        }
        node.visit_mut_children_with(self)
    }

    fn visit_mut_expr(&mut self, node: Expr) -> Option<Expr> {
        let data = self.ast.expr_data(node);
        match data {
            ExprData::AssignmentExpression(assignment) => match assignment.operator(self.ast) {
                AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::NullishAssign => {
                    self.facts.present.insert(Feature::LogicalAssignment)
                }
                AssignmentOperator::ExponentAssign => {
                    self.facts.present.insert(Feature::Exponentiation)
                }
                _ => {}
            },
            ExprData::BinaryExpression(binary) => match binary.operator(self.ast) {
                BinaryOperator::Exponent => self.facts.present.insert(Feature::Exponentiation),
                BinaryOperator::In if binary.left(self.ast).is_private_identifier(self.ast) => {
                    self.facts.present.insert(Feature::PrivateInObject)
                }
                _ => {}
            },
            ExprData::LogicalExpression(logical)
                if logical.operator(self.ast) == LogicalOperator::NullishCoalescing =>
            {
                self.facts.present.insert(Feature::NullishCoalescing)
            }
            ExprData::ChainExpression(_) => self.facts.present.insert(Feature::OptionalChaining),
            ExprData::RegExpLiteral(regex) if self.lowering != FeatureSet::empty() => {
                crate::plugins::regexp::record(regex, self.ast, &mut self.facts.present);
            }
            _ => {}
        }
        match data {
            ExprData::ParenthesizedExpression(parenthesized) => {
                let expression = parenthesized.expression(self.ast);
                let replacement = expression.visit_mut_with(self).unwrap_or(expression);
                self.record_replacement(node.span(self.ast), replacement.span(self.ast));
                Some(replacement)
            }
            ExprData::SequenceExpression(sequence) => {
                if let Some(expression) = self.normalize_sequence(sequence) {
                    Some(expression.visit_mut_with(self).unwrap_or(expression))
                } else {
                    sequence.visit_mut_children_with(self);
                    None
                }
            }
            _ => node.visit_mut_children_with(self),
        }
    }

    fn visit_mut_ts_type_alias_declaration(
        &mut self,
        node: TsTypeAliasDeclaration,
    ) -> Option<TsTypeAliasDeclaration> {
        if NORMALIZE_TYPES {
            node.visit_mut_children_with(self);
        }
        None
    }

    fn visit_mut_ts_interface_declaration(
        &mut self,
        node: TsInterfaceDeclaration,
    ) -> Option<TsInterfaceDeclaration> {
        if NORMALIZE_TYPES {
            node.visit_mut_children_with(self);
        }
        None
    }

    fn visit_mut_ts_type(&mut self, node: TsType) -> Option<TsType> {
        if !NORMALIZE_TYPES {
            return None;
        }
        match self.ast.ts_type_data(node) {
            TsTypeData::TsParenthesizedType(parenthesized) => {
                let type_annotation = parenthesized.type_annotation(self.ast);
                let replacement = type_annotation
                    .visit_mut_with(self)
                    .unwrap_or(type_annotation);
                self.record_replacement(node.span(self.ast), replacement.span(self.ast));
                Some(replacement)
            }
            TsTypeData::TsUnionType(union) => {
                self.normalize_type_list(AssociativeType::Union(union))
            }
            TsTypeData::TsIntersectionType(intersection) => {
                self.normalize_type_list(AssociativeType::Intersection(intersection))
            }
            _ => node.visit_mut_children_with(self),
        }
    }
}
