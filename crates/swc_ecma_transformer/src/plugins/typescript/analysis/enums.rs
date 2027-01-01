use rustc_hash::{FxHashMap, FxHashSet};

use swc_next_ecma_ast::{
    Ast, BindingPatternData, Expr, MemberExpression, NodeId, NodeKindData, SymbolId,
    TsEnumDeclaration, TsEnumMember, UnaryOperator, VariableDeclarator,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags};

use super::super::TypeScriptOptions;
use super::availability::AvailabilityBuilder;
use super::constants::{
    ConstBinding, ConstBindings, EnumDeclaration, EnumMemberDeclaration, EnumMemberValue,
    TsEnumConstantValue, evaluate, resolve_constant_member,
};

pub(super) struct EnumCollector {
    pub(super) collect_const_enum_uses: bool,
    remove_const_enums: bool,
    assignment_target: Option<NodeId>,
    enum_declarations: Vec<EnumDeclaration>,
    member_declarations: FxHashMap<SymbolId, EnumMemberDeclaration>,
    pub(super) availability: AvailabilityBuilder,
    removal_candidates: Vec<ConstEnumRemovalCandidate>,
    const_bindings: ConstBindings,
    pub(super) collect_const_bindings: bool,
    inline_candidates: Vec<MemberExpression>,
}

impl EnumCollector {
    pub(super) fn new(ast: &Ast<'_>, semantic: &Semantic<'_>, options: &TypeScriptOptions) -> Self {
        let inline_const_enum_uses = !options.verbatim_module_syntax;
        let remove_const_enums = inline_const_enum_uses && !options.preserve_const_enums;
        let mut collect_const_bindings = false;
        let mut collect_const_enum_uses = false;
        for (id, &flags) in semantic.symbol_flags_slice().iter_enumerated() {
            if !collect_const_bindings && flags.contains(SymbolFlags::ENUM_MEMBER) {
                collect_const_bindings = semantic.declarations(id).any(|declaration| {
                    let NodeKindData::TsEnumMember(member) = ast.kind_data(declaration.node) else {
                        return false;
                    };
                    member.initializer(ast).is_some_and(|initializer| {
                        may_evaluate_const_binding(ast, semantic, initializer)
                    })
                });
            }
            if inline_const_enum_uses && flags.contains(SymbolFlags::CONST_ENUM) {
                collect_const_enum_uses = true;
            }
        }
        Self {
            collect_const_enum_uses,
            remove_const_enums,
            assignment_target: None,
            enum_declarations: Vec::new(),
            member_declarations: FxHashMap::default(),
            availability: AvailabilityBuilder::default(),
            removal_candidates: Vec::new(),
            const_bindings: FxHashMap::default(),
            collect_const_bindings,
            inline_candidates: Vec::new(),
        }
    }

    pub(super) fn set_assignment_target(
        &mut self,
        target: Option<NodeId>,
        ast: &Ast<'_>,
    ) -> Option<NodeId> {
        if !self.collect_const_enum_uses {
            return None;
        }
        let target = target.map(|mut node| {
            loop {
                node = match ast.kind_data(node) {
                    NodeKindData::ParenthesizedExpression(it) => it.expression(ast).node_id(),
                    NodeKindData::TsAsExpression(it) => it.expression(ast).node_id(),
                    NodeKindData::TsSatisfiesExpression(it) => it.expression(ast).node_id(),
                    NodeKindData::TsTypeAssertion(it) => it.expression(ast).node_id(),
                    NodeKindData::TsNonNullExpression(it) => it.expression(ast).node_id(),
                    _ => break,
                };
            }
            node
        });
        std::mem::replace(&mut self.assignment_target, target)
    }

    pub(super) fn record_enum_declaration(
        &mut self,
        declaration: TsEnumDeclaration,
        ambient: bool,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
    ) -> Option<usize> {
        let binding = declaration.id(ast);
        let symbol = semantic.symbol_of(binding.node_id())?;
        let flags = semantic.symbol_flags(symbol);
        if !flags.intersects(SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM) {
            return None;
        }
        let index = self.enum_declarations.len();
        self.enum_declarations.push(EnumDeclaration {
            auto_increment: declaration.is_const(ast) || !(ambient || declaration.declare(ast)),
            members: Vec::with_capacity(declaration.body(ast).members(ast).len()),
        });
        if self.remove_const_enums
            && flags.contains(SymbolFlags::CONST_ENUM)
            && declaration.is_const(ast)
            && !declaration.declare(ast)
            && !flags.contains(SymbolFlags::EXPORTED)
        {
            let primary_decl = semantic.declaration(semantic.symbol_declaration(symbol));
            self.removal_candidates.push(ConstEnumRemovalCandidate {
                symbol,
                syntax: declaration,
                primary: primary_decl.node == binding.node_id(),
            });
        }
        Some(index)
    }

    pub(super) fn record_member_declaration(
        &mut self,
        member: TsEnumMember,
        owner: Option<usize>,
        semantic: &Semantic<'_>,
    ) {
        let initialization = self.availability.initialization();
        let Some(owner) = owner else {
            return;
        };
        let declaration = EnumMemberDeclaration {
            syntax: member,
            owner,
            initialization,
        };
        self.enum_declarations[owner].members.push(declaration);
        if let Some(symbol) = semantic.symbol_of(member.node_id())
            && semantic.declarations(symbol).len() == 1
        {
            // Ambiguous members still emit each initializer, but cannot supply
            // a single constant value for references to the shared symbol.
            self.member_declarations.insert(symbol, declaration);
        }
    }

    pub(super) fn record_variable_declarator(
        &mut self,
        declarator: VariableDeclarator,
        constant: bool,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
    ) {
        if !self.collect_const_bindings || !constant {
            return;
        }
        let BindingPatternData::BindingIdentifier(identifier) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            return;
        };
        if declarator.type_annotation(ast).is_some() || declarator.init(ast).is_none() {
            return;
        }
        let Some(symbol) = semantic.symbol_of(identifier.node_id()) else {
            return;
        };
        if semantic.symbol_flags(symbol).contains(SymbolFlags::AMBIENT) {
            return;
        }
        let initialization = self.availability.initialization();
        self.const_bindings.entry(symbol).or_insert(ConstBinding {
            syntax: declarator,
            initialization,
        });
    }

    pub(super) fn record_member_expression(
        &mut self,
        member: MemberExpression,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
    ) {
        if !self.collect_const_enum_uses
            || self.assignment_target == Some(member.node_id())
            || member.optional(ast)
        {
            return;
        }
        // Ordinary property reads dominate the input. A direct base must be
        // a const enum or an alias. Resolve aliases and qualified names once
        // all import-equals declarations have been collected.
        if let NodeKindData::IdentifierReference(id) = ast.kind_data(member.object(ast).node_id()) {
            let Some(symbol) = semantic
                .reference_of(id.node_id())
                .and_then(|id| semantic.reference(id).symbol)
            else {
                return;
            };
            if !semantic
                .symbol_flags(symbol)
                .intersects(SymbolFlags::CONST_ENUM | SymbolFlags::IMPORT_EQUALS)
            {
                return;
            }
        }
        self.inline_candidates.push(member);
    }
}

struct ConstEnumRemovalCandidate {
    symbol: SymbolId,
    syntax: TsEnumDeclaration,
    primary: bool,
}

#[derive(Default)]
pub(super) struct EnumAnalysis<'ast> {
    member_values: FxHashMap<TsEnumMember, EnumMemberValue<'ast>>,
    removable: FxHashSet<SymbolId>,
    inline_uses: FxHashMap<NodeId, TsEnumConstantValue<'ast>>,
}

impl<'ast> EnumAnalysis<'ast> {
    pub(super) fn finish(
        ast: &Ast<'ast>,
        semantic: &Semantic<'ast>,
        collector: EnumCollector,
        alias_targets: &FxHashMap<SymbolId, Option<SymbolId>>,
    ) -> (Self, FxHashSet<NodeId>) {
        let availability = collector.availability.finish();
        let member_values = evaluate(
            ast,
            &collector.enum_declarations,
            &collector.member_declarations,
            &collector.const_bindings,
            &availability,
            semantic,
            alias_targets,
        );
        if !collector.collect_const_enum_uses {
            return (
                Self {
                    member_values,
                    ..Self::default()
                },
                FxHashSet::default(),
            );
        }

        let capacity = collector.inline_candidates.len();
        let mut safe_references = FxHashSet::with_capacity_and_hasher(capacity, Default::default());
        let mut inline_uses = FxHashMap::with_capacity_and_hasher(capacity, Default::default());
        for &member_expr in &collector.inline_candidates {
            let Some((reference, owner, member)) =
                super::constants::resolve_enum_member(ast, semantic, alias_targets, member_expr)
            else {
                continue;
            };
            if !semantic
                .symbol_flags(owner)
                .contains(SymbolFlags::CONST_ENUM)
            {
                continue;
            }
            if let Some(value) = collector
                .member_declarations
                .get(&member)
                .and_then(|declaration| member_values.get(&declaration.syntax))
                .and_then(|value| value.constant())
            {
                inline_uses.insert(member_expr.node_id(), value);
                safe_references.insert(reference);
            }
        }

        let mut removable = FxHashSet::default();
        for candidate in &collector.removal_candidates {
            let symbol = candidate.symbol;
            if candidate.primary {
                if Self::can_remove_const_enum(
                    candidate,
                    ast,
                    semantic,
                    &member_values,
                    &safe_references,
                ) {
                    removable.insert(symbol);
                }
                continue;
            }
            // Candidates are in declaration order. Later bodies may reject the
            // whole group, but only its primary declaration can make it eligible.
            if removable.contains(&symbol)
                && !Self::all_members_constant(candidate.syntax, ast, semantic, &member_values)
            {
                removable.remove(&symbol);
            }
        }

        (
            Self {
                member_values,
                removable,
                inline_uses,
            },
            safe_references,
        )
    }

    pub(super) fn is_removable(&self, symbol: SymbolId) -> bool {
        self.removable.contains(&symbol)
    }

    pub(super) fn inline_use(&self, node: NodeId) -> Option<TsEnumConstantValue<'ast>> {
        self.inline_uses.get(&node).copied()
    }

    pub(super) fn member_value(&self, member: TsEnumMember) -> EnumMemberValue<'ast> {
        self.member_values.get(&member).copied().unwrap_or_default()
    }

    fn can_remove_const_enum(
        candidate: &ConstEnumRemovalCandidate,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        member_values: &FxHashMap<TsEnumMember, EnumMemberValue<'_>>,
        safe_references: &FxHashSet<NodeId>,
    ) -> bool {
        let symbol = candidate.symbol;
        // Lowering erases every declaration of a removable symbol, so reject
        // mixed declarations before validating the individual enum bodies.
        if !semantic.declarations(symbol).all(|declaration| {
            declaration.flags.contains(SymbolFlags::CONST_ENUM)
                && !declaration.flags.contains(SymbolFlags::AMBIENT)
        }) {
            return false;
        }
        if !Self::all_members_constant(candidate.syntax, ast, semantic, member_values) {
            return false;
        }
        semantic
            .uses(symbol)
            .iter()
            .filter_map(|&reference_id| {
                let reference = semantic.reference(reference_id);
                (reference.flags.is_read() || reference.flags.is_write()).then_some(reference.node)
            })
            .all(|node| safe_references.contains(&node))
    }

    fn all_members_constant(
        declaration: TsEnumDeclaration,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        member_values: &FxHashMap<TsEnumMember, EnumMemberValue<'_>>,
    ) -> bool {
        declaration.body(ast).members(ast).iter().all(|member_id| {
            let member = ast.get_node_in_sub_range(member_id);
            let Some(symbol) = semantic.symbol_of(member.node_id()) else {
                return false;
            };
            // Conflicting declarations cannot be inlined through their shared symbol.
            semantic.declarations(symbol).len() == 1
                && member_values
                    .get(&member)
                    .is_some_and(|value| value.constant().is_some())
        })
    }
}

// Check only expression forms supported by constant evaluation. A direct const
// dependency enables the index for its transitive dependencies too, allowing the
// existing collection walk to retain declarator handles without a second AST walk.
fn may_evaluate_const_binding(ast: &Ast<'_>, semantic: &Semantic<'_>, expression: Expr) -> bool {
    let symbol = match ast.kind_data(expression.node_id()) {
        NodeKindData::IdentifierReference(identifier) => semantic
            .reference_of(identifier.node_id())
            .and_then(|reference| semantic.reference(reference).symbol),
        NodeKindData::MemberExpression(member) => {
            if member_root_is_import_equals(ast, semantic, member) {
                return true;
            }
            resolve_constant_member(ast, semantic, &FxHashMap::default(), member)
        }
        NodeKindData::ParenthesizedExpression(parenthesized) => {
            return may_evaluate_const_binding(ast, semantic, parenthesized.expression(ast));
        }
        NodeKindData::ChainExpression(chain) => {
            return may_evaluate_const_binding(ast, semantic, chain.expression(ast));
        }
        NodeKindData::UnaryExpression(unary) => {
            return matches!(
                unary.operator(ast),
                UnaryOperator::Positive | UnaryOperator::Negate | UnaryOperator::BitwiseNot
            ) && may_evaluate_const_binding(ast, semantic, unary.argument(ast));
        }
        NodeKindData::BinaryExpression(binary) => {
            return may_evaluate_const_binding(ast, semantic, binary.left(ast))
                || may_evaluate_const_binding(ast, semantic, binary.right(ast));
        }
        NodeKindData::TemplateLiteral(template) => {
            return template.expressions(ast).iter().any(|id| {
                may_evaluate_const_binding(ast, semantic, ast.get_node_in_sub_range(id))
            });
        }
        _ => return false,
    };
    let Some(symbol) = symbol else {
        return false;
    };
    let flags = semantic.symbol_flags(symbol);
    flags.contains(SymbolFlags::IMPORT_EQUALS)
        || (flags.contains(SymbolFlags::CONST_VAR) && !flags.contains(SymbolFlags::AMBIENT))
}

fn member_root_is_import_equals(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    mut member: MemberExpression,
) -> bool {
    loop {
        let mut object = member.object(ast);
        while let NodeKindData::ParenthesizedExpression(p) = ast.kind_data(object.node_id()) {
            object = p.expression(ast);
        }
        match ast.kind_data(object.node_id()) {
            NodeKindData::MemberExpression(inner) => member = inner,
            NodeKindData::IdentifierReference(ident) => {
                let Some(reference) = semantic.reference_of(ident.node_id()) else {
                    return false;
                };
                let Some(symbol) = semantic.reference(reference).symbol else {
                    return false;
                };
                return semantic
                    .symbol_flags(symbol)
                    .contains(SymbolFlags::IMPORT_EQUALS);
            }
            _ => return false,
        }
    }
}
