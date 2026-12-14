//! Single-pass AST walker that populates [`Declarations`] and [`TreeOrder`].

use swc_next_ecma_ast::{
    Argument, ArrayPattern, ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentExpression,
    AssignmentOperator, AssignmentPattern, AssignmentTarget, Ast, BinaryOperator,
    BindingIdentifier, BindingPattern, BindingProperty, BindingRestElement, BlockStatement,
    CallExpression, CatchClause, Class, ClassBody, ClassElementData, ClassType, CommentKind,
    ConditionalExpression, Decl, Decorator, ExportDefaultDeclarationKind, ExportSpecifier, Expr,
    ExprData, FormalParameter, FormalParameterItemData, FormalParameters, Function, FunctionBody,
    FunctionType, IdentifierReference, ImportDeclarationSpecifierData, JsxIdentifier,
    LogicalExpression, MemberExpression, NodeId, NodeKind, NodeKindData, ObjectPropertyKindData,
    PrivateIdentifier, Program, PropertyKeyData, SequenceExpression, SimpleAssignmentTarget,
    StaticBlock, Stmt, SubRange, TsMethodDefinition, UnaryOperator, VariableDeclaration,
    VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags};

use super::declarations::{
    CalleeCall, DECL_EMPTY, DECL_TAG_DECLARATOR, DECL_TAG_FUNC_DECLARATOR,
    DECL_TAG_MAYBE_FUNC_DECLARATOR, Declarations, Declarator, StatementListInfo, Write,
    collect_callable,
};
use crate::{
    CompressOptions,
    compress::{
        inline::noinline,
        order::{Extent, TreeOrder},
        parameters,
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

/// Statement position within the current function body or program, for
/// collecting `Declarations::top_level`, `top_level_ifs`, and `joinable` in the
/// same DFS walk without a second pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TopLevelState {
    /// Inside a loop, `try`, `switch`, `with`, labeled statement, export, etc.
    None,
    /// Directly in a `Program` or `FunctionBody` (or an unlabeled block in one).
    TopLevel,
    /// Inside an `if` branch of a `TopLevel` statement (or blocks/`if`s in it).
    Joinable,
}

const SCAN_STATEMENT_LISTS: u32 = 1 << 0;
const SCAN_BRANCHES: u32 = 1 << 1;
const SCAN_CONDITIONALS: u32 = 1 << 2;
const SCAN_REDUCE_FUNCS: u32 = 1 << 3;
const SCAN_INLINE: u32 = 1 << 4;
const SCAN_WRITES: u32 = 1 << 5;
const SCAN_PROPERTY_WRITES: u32 = 1 << 6;
const SCAN_UNUSED_ASSIGNMENTS: u32 = 1 << 7;
const SCAN_NOINLINE: u32 = 1 << 8;
const SCAN_PURE: u32 = 1 << 9;
const SCAN_TRACK_GLOBALS: u32 = 1 << 10;
const SCAN_LOOPS: u32 = 1 << 11;
const SCAN_RETURN_GUARDS: u32 = 1 << 12;
const SCAN_TYPEOFS: u32 = 1 << 13;
const SCAN_CALLEES: u32 = 1 << 14;
const SCAN_EQ_BINARIES: u32 = 1 << 15;
const SCAN_DIRECTIVES: u32 = 1 << 16;
const SCAN_GENERATORS: u32 = 1 << 17;
const SCAN_HAS_DEFINES: u32 = 1 << 18;

/// Whether a statement can cause `always_jumps` to return `true`.
const JUMP_NONE: u8 = 0;
/// Only if an `if` statement within the statement is decided.
const JUMP_IF_DECIDED: u8 = 1;
/// Even when no `if` statement has been decided.
const JUMP_ALWAYS: u8 = 2;

const NAMESPACE_GLOBAL_MASK: u32 = (1 << crate::compress::collapse::STABLE_NAMESPACES) - 1;
const PROTO_GLOBAL_MASK: u32 =
    (1 << crate::compress::collapse::STRING_INDEX) | (1 << crate::compress::collapse::ARRAY_INDEX);

/// Walks the tree for `Declarations::scan`.
struct Scan<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    order: TreeOrder,
    flags: u32,
    top_level_state: TopLevelState,
    async_generator: bool,
    enclosing_fn: Option<NodeId>,
    /// Assignments whose values are unused, pushed in reverse child order on
    /// entering the enclosing expression statement or sequence so each sits on
    /// top when its assignment exits.
    unused_assignments: Vec<NodeId>,
    declarations: Declarations,
}

/// Whether a `var` declarator initializer can evaluate to a primitive in
/// `primitive_initializer` when `enter_var_declaration_stmt` inspects it.
#[inline]
fn may_have_primitive_init(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    init: Option<Expr>,
    allow_param_subst: bool,
) -> bool {
    let Some(init) = init else {
        return true;
    };
    let init = unwrap_parens(ast, init);
    match ast.node_kind(init.node_id()) {
        NodeKind::StringLiteral
        | NodeKind::NumericLiteral
        | NodeKind::BigIntLiteral
        | NodeKind::BooleanLiteral
        | NodeKind::NullLiteral => true,
        NodeKind::TemplateLiteral => Value::of(ast, init).is_some(),
        NodeKind::UnaryExpression | NodeKind::BinaryExpression => {
            allow_param_subst || Value::of(ast, init).is_some()
        }
        NodeKind::IdentifierReference => {
            allow_param_subst
                && semantic
                    .reference_of(init.node_id())
                    .and_then(|id| semantic.reference(id).symbol)
                    .is_some_and(|sym| semantic.symbol(sym).flags.contains(SymbolFlags::PARAMETER))
        }
        _ => false,
    }
}

#[inline]
fn unwrap_parens(ast: &Ast<'_>, expr: Expr) -> Expr {
    if ast.node_kind(expr.node_id()) == NodeKind::ParenthesizedExpression {
        skip_parentheses(ast, expr)
    } else {
        expr
    }
}

/// Conservative syntactic check for whether `inline::folded` can fold `expr` to
/// a constant value (either via `Value::of` or `context.globals`).
fn may_fold_to_constant(ast: &Ast<'_>, expr: Expr, has_defines: bool, depth: u8) -> bool {
    if depth >= 16 {
        return true;
    }
    let expr = unwrap_parens(ast, expr);
    match ast.expr_data(expr) {
        ExprData::StringLiteral(_)
        | ExprData::NumericLiteral(_)
        | ExprData::BigIntLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_) => true,
        ExprData::UnaryExpression(_)
        | ExprData::BinaryExpression(_)
        | ExprData::TemplateLiteral(_) => Value::of(ast, expr).is_some(),
        ExprData::IdentifierReference(ident) => {
            if has_defines {
                return true;
            }
            let name = ident.name(ast);
            matches!(name.len(), 3 | 8 | 9)
                && matches!(ast.get_utf8(name), "NaN" | "Infinity" | "undefined")
        }
        ExprData::MemberExpression(_) => has_defines,
        ExprData::LogicalExpression(logical) => {
            may_fold_to_constant(ast, logical.left(ast), has_defines, depth + 1)
        }
        ExprData::ConditionalExpression(conditional) => {
            may_fold_to_constant(ast, conditional.test(ast), has_defines, depth + 1)
                && (may_fold_to_constant(ast, conditional.consequent(ast), has_defines, depth + 1)
                    || may_fold_to_constant(
                        ast,
                        conditional.alternate(ast),
                        has_defines,
                        depth + 1,
                    ))
        }
        _ => false,
    }
}

/// Conservative syntactic check for whether `inline::folded` can fold `expr` to
/// a `Function`, `ArrowFunctionExpression`, or `IdentifierReference`.
#[inline(never)]
fn may_fold_to_function_or_ident(ast: &Ast<'_>, expr: Expr, has_defines: bool, depth: u8) -> bool {
    if depth >= 16 {
        return true;
    }
    let expr = unwrap_parens(ast, expr);
    match ast.expr_data(expr) {
        ExprData::Function(_)
        | ExprData::ArrowFunctionExpression(_)
        | ExprData::IdentifierReference(_) => true,
        ExprData::LogicalExpression(logical) => {
            let left = logical.left(ast);
            may_fold_to_constant(ast, left, has_defines, depth + 1)
                && (may_fold_to_function_or_ident(ast, left, has_defines, depth + 1)
                    || may_fold_to_function_or_ident(
                        ast,
                        logical.right(ast),
                        has_defines,
                        depth + 1,
                    ))
        }
        ExprData::ConditionalExpression(conditional) => {
            may_fold_to_constant(ast, conditional.test(ast), has_defines, depth + 1)
                && (may_fold_to_function_or_ident(
                    ast,
                    conditional.consequent(ast),
                    has_defines,
                    depth + 1,
                ) || may_fold_to_function_or_ident(
                    ast,
                    conditional.alternate(ast),
                    has_defines,
                    depth + 1,
                ))
        }
        _ => false,
    }
}

#[inline]
fn maybe_collect_callable(ast: &Ast<'_>, expr: Expr, out: &mut Vec<NodeId>) {
    if matches!(
        ast.node_kind(expr.node_id()),
        NodeKind::Function
            | NodeKind::ArrowFunctionExpression
            | NodeKind::ParenthesizedExpression
            | NodeKind::ConditionalExpression
            | NodeKind::LogicalExpression
            | NodeKind::SequenceExpression
            | NodeKind::AssignmentExpression
            | NodeKind::ChainExpression
    ) {
        collect_callable(ast, expr, out);
    }
}

impl Scan<'_, '_> {
    #[inline]
    fn flag(&self, bit: u32) -> bool {
        self.flags & bit != 0
    }

    /// Records the value of `parameters_end` for `function`, after the walk
    /// numbered its parameters. Without parameters, nothing asks for the end.
    /// A separate body scope exists only when the parameters contain
    /// expressions, so a function or block-body arrow without one records `0`.
    /// An expression-body arrow without one is left for `parameters_end`, which
    /// checks its parameters for expressions.
    #[inline]
    fn record_parameters_end(&mut self, function: NodeId, extent: Extent, expression_body: bool) {
        if extent.end - extent.start <= 1 {
            return;
        }
        let Some(scope) = self.semantic.scope_of(function) else {
            return;
        };
        let end = if self.semantic.scope(scope).function_body.is_some() {
            extent.end
        } else if expression_body {
            return;
        } else {
            0
        };
        self.declarations.parameter_ends.push((scope, end));
    }

    /// Pushes the target assignment of an unused expression onto
    /// `unused_assignments`, following parentheses and the last item of
    /// sequences.
    #[inline]
    fn push_unused(&mut self, mut expr: Expr) {
        let ast = self.ast;
        loop {
            match ast.node_kind(expr.node_id()) {
                NodeKind::AssignmentExpression => {
                    self.unused_assignments.push(expr.node_id());
                    return;
                }
                NodeKind::ParenthesizedExpression => {
                    expr = skip_parentheses(ast, expr);
                }
                NodeKind::SequenceExpression => {
                    let ExprData::SequenceExpression(sequence) = ast.expr_data(expr) else {
                        unreachable!();
                    };
                    let Some(id) = sequence.expressions(ast).iter().next_back() else {
                        return;
                    };
                    expr = ast.get_node_in_sub_range(id);
                }
                _ => return,
            }
        }
    }

    #[inline]
    fn is_property_write_candidate(&self, receiver: NodeId) -> bool {
        let Some(id) = self.semantic.reference_of(receiver) else {
            return false;
        };
        self.semantic.reference_candidates(id).any(|symbol| {
            let flags = self.semantic.symbol(symbol).flags;
            if flags.intersects(
                SymbolFlags::PARAMETER
                    | SymbolFlags::CATCH_VAR
                    | SymbolFlags::FUNCTION_EXPRESSION
                    | SymbolFlags::CLASS_EXPRESSION
                    | SymbolFlags::ANY_IMPORT,
            ) {
                return false;
            }
            if flags.contains(SymbolFlags::FUNCTION) {
                return self.semantic.declarations(symbol).nth(1).is_none();
            }
            self.declarations.is_function_var(symbol)
        })
    }

    /// Records `String.prototype` and `Array.prototype` (including
    /// namespace-qualified accesses such as `globalThis.Array.prototype`),
    /// whose methods the program may replace.
    #[cold]
    #[inline(never)]
    fn record_prototype_patch(&mut self, object: Expr) {
        let ast = self.ast;
        let name = match ast.expr_data(unwrap_parens(ast, object)) {
            ExprData::IdentifierReference(object) => Some(ast.get_utf8(object.name(ast))),
            ExprData::MemberExpression(object) => {
                crate::compress::calls::property_name(ast, object)
            }
            _ => None,
        };
        match name {
            Some("String") => {
                self.declarations.patched_globals |= 1 << crate::compress::collapse::STRING_INDEX;
            }
            Some("Array") => {
                self.declarations.patched_globals |= 1 << crate::compress::collapse::ARRAY_INDEX;
            }
            _ => {}
        }
    }

    #[inline]
    fn record_unreachable_list(&mut self, list: SubRange<Stmt>, extent: Extent, jump: u8) {
        match jump {
            JUMP_ALWAYS => self.declarations.always_jump_lists.push(list),
            JUMP_IF_DECIDED => self
                .declarations
                .conditional_jump_lists
                .push((list, extent)),
            _ => {}
        }
    }

    /// Walks `list` and returns `(non_final_jump, any_jump)`.
    fn walk_stmt_list<const NEED_ANY: bool>(&mut self, list: SubRange<Stmt>) -> (u8, u8) {
        let len = list.len();
        if len == 0 {
            return (JUMP_NONE, JUMP_NONE);
        }
        let ast = self.ast;
        if !self.flag(SCAN_STATEMENT_LISTS) || (!NEED_ANY && len < 2) {
            for id in list.iter() {
                let _ = self.walk_stmt(ast.get_node_in_sub_range(id));
            }
            return (JUMP_NONE, JUMP_NONE);
        }
        let mut non_final_jump = JUMP_NONE;
        let mut any_jump = JUMP_NONE;
        let last = len - 1;
        for (index, id) in list.iter().enumerate() {
            let jump = self.walk_stmt(ast.get_node_in_sub_range(id));
            if jump > any_jump {
                any_jump = jump;
            }
            if index < last && jump > non_final_jump {
                non_final_jump = jump;
            }
        }
        (non_final_jump, any_jump)
    }

    /// Walks `expr` and returns whether its unwrapped node is an
    /// `IdentifierReference` (reused by `BinaryExpression` without a second
    /// `kind_data` lookup).
    #[inline]
    fn walk_safe_global_expr(&mut self, expr: Expr) -> bool {
        let ast = self.ast;
        let inner = unwrap_parens(ast, expr);
        let id = inner.node_id();
        match ast.kind_data(id) {
            NodeKindData::IdentifierReference(_) => {
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
                true
            }
            NodeKindData::NumericLiteral(_)
            | NodeKindData::StringLiteral(_)
            | NodeKindData::BooleanLiteral(_)
            | NodeKindData::NullLiteral(_)
            | NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::BigIntLiteral(_)
            | NodeKindData::RegExpLiteral(_)
            | NodeKindData::MetaProperty(_) => false,
            _ => {
                self.walk_expr_id(id);
                false
            }
        }
    }

    #[inline]
    fn walk_member_object(&mut self, object: Expr) {
        let ast = self.ast;
        let inner = unwrap_parens(ast, object);
        let id = inner.node_id();
        match ast.kind_data(id) {
            NodeKindData::IdentifierReference(_) => {
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
            }
            NodeKindData::MemberExpression(inner_member) => {
                self.walk_member_expression(inner_member, true);
            }
            NodeKindData::NumericLiteral(_)
            | NodeKindData::StringLiteral(_)
            | NodeKindData::BooleanLiteral(_)
            | NodeKindData::NullLiteral(_)
            | NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::BigIntLiteral(_)
            | NodeKindData::RegExpLiteral(_)
            | NodeKindData::MetaProperty(_) => {}
            _ => self.walk_expr_id(id),
        }
    }

    #[inline]
    fn walk_member_expression(&mut self, mut member: MemberExpression, mut is_member_object: bool) {
        let ast = self.ast;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        loop {
            let object = member.object(ast);
            let prop_id = member.property(ast).node_id();
            let prop_kind = ast.kind_data(prop_id);

            if track_globals {
                let patched = self.declarations.patched_globals;
                let check_namespace =
                    !is_member_object && (patched & NAMESPACE_GLOBAL_MASK) != NAMESPACE_GLOBAL_MASK;
                let check_proto = (patched & PROTO_GLOBAL_MASK) != PROTO_GLOBAL_MASK;
                if check_namespace || check_proto {
                    let bytes = match prop_kind {
                        NodeKindData::IdentifierName(ident) => {
                            Some(ast.get_utf8(ident.name(ast)).as_bytes())
                        }
                        NodeKindData::StringLiteral(literal) => {
                            Some(ast.get_wtf8(literal.value(ast)).as_bytes())
                        }
                        _ => None,
                    };
                    if let Some(bytes) = bytes {
                        if check_namespace
                            && let Some(index) =
                                crate::compress::collapse::stable_global_index(bytes)
                            && index < crate::compress::collapse::STABLE_NAMESPACES
                        {
                            self.declarations.patched_globals |= 1 << index;
                        } else if check_proto && bytes == b"prototype" {
                            self.record_prototype_patch(object);
                        }
                    }
                }
            }

            if matches!(prop_kind, NodeKindData::IdentifierName(_)) {
                let inner = unwrap_parens(ast, object);
                let inner_id = inner.node_id();
                match ast.kind_data(inner_id) {
                    NodeKindData::MemberExpression(inner_member) => {
                        member = inner_member;
                        is_member_object = true;
                        continue;
                    }
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(inner_id);
                        if track_globals {
                            self.declarations.safe_global_reads.insert(inner_id);
                        }
                        return;
                    }
                    NodeKindData::NumericLiteral(_)
                    | NodeKindData::StringLiteral(_)
                    | NodeKindData::BooleanLiteral(_)
                    | NodeKindData::NullLiteral(_)
                    | NodeKindData::ThisExpression(_)
                    | NodeKindData::Super(_)
                    | NodeKindData::BigIntLiteral(_)
                    | NodeKindData::RegExpLiteral(_)
                    | NodeKindData::MetaProperty(_) => return,
                    _ => {
                        self.walk_expr_id(inner_id);
                        return;
                    }
                }
            } else {
                self.walk_member_object(object);
                match prop_kind {
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(prop_id);
                    }
                    NodeKindData::StringLiteral(_)
                    | NodeKindData::NumericLiteral(_)
                    | NodeKindData::BooleanLiteral(_)
                    | NodeKindData::NullLiteral(_)
                    | NodeKindData::ThisExpression(_)
                    | NodeKindData::Super(_)
                    | NodeKindData::BigIntLiteral(_)
                    | NodeKindData::RegExpLiteral(_)
                    | NodeKindData::MetaProperty(_) => {}
                    NodeKindData::PrivateIdentifier(_) => {
                        if self.flag(SCAN_REDUCE_FUNCS) {
                            self.declarations.private_names.push(self.order.tick());
                        }
                    }
                    _ => self.walk_expr_id(prop_id),
                }
                return;
            }
        }
    }

    #[inline]
    fn walk_assignment_inner(
        &mut self,
        assignment: AssignmentExpression,
        unused_from_parent: bool,
    ) {
        let ast = self.ast;
        let left = assignment.left(ast);
        let right = assignment.right(ast);
        match ast.kind_data(left.node_id()) {
            NodeKindData::IdentifierReference(reference) => {
                let ref_id = reference.node_id();
                self.order.leaf(ref_id);
                self.walk_expr_id(right.node_id());
                let unused = if unused_from_parent {
                    true
                } else if self.flag(SCAN_UNUSED_ASSIGNMENTS)
                    && self.unused_assignments.last() == Some(&assignment.node_id())
                {
                    self.unused_assignments.pop();
                    true
                } else {
                    false
                };
                if assignment.operator(ast) == AssignmentOperator::Assign {
                    if self.flag(SCAN_WRITES) {
                        self.declarations
                            .writes
                            .push((ref_id, Write { assignment, unused }));
                    }
                    if self.flag(SCAN_INLINE) {
                        maybe_collect_callable(
                            ast,
                            right,
                            &mut self.declarations.inline_candidates,
                        );
                    }
                }
            }
            NodeKindData::MemberExpression(member) => {
                self.walk_member_expression(member, false);
                self.walk_expr_id(right.node_id());
                let unused = if unused_from_parent {
                    true
                } else if self.flag(SCAN_UNUSED_ASSIGNMENTS)
                    && self.unused_assignments.last() == Some(&assignment.node_id())
                {
                    self.unused_assignments.pop();
                    true
                } else {
                    false
                };
                self.finish_member_assignment(assignment, member, unused);
            }
            _ => {
                self.walk_binding_pattern_id(left.node_id());
                self.walk_expr_id(right.node_id());
                if !unused_from_parent && self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                    let node = assignment.node_id();
                    if self.unused_assignments.last() == Some(&node) {
                        self.unused_assignments.pop();
                    }
                }
            }
        }
    }

    #[inline(never)]
    fn finish_member_assignment(
        &mut self,
        assignment: AssignmentExpression,
        member: MemberExpression,
        unused: bool,
    ) {
        let ast = self.ast;
        let check_prop_write = self.flag(SCAN_PROPERTY_WRITES)
            && unused
            && assignment.operator(ast) == AssignmentOperator::Assign;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        if !check_prop_write && !track_globals {
            return;
        }
        let object = unwrap_parens(ast, member.object(ast));
        let object_id = object.node_id();
        let object_kind = ast.node_kind(object_id);
        if check_prop_write
            && object_kind == NodeKind::IdentifierReference
            && self.is_property_write_candidate(object_id)
            && let Some(key) = crate::compress::calls::property_name(ast, member)
            // These keys have special descriptors on functions or their prototypes.
            && !matches!(
                key,
                "__proto__" | "name" | "length" | "prototype" | "caller" | "arguments"
            )
        {
            self.declarations
                .property_writes
                .push((object_id, assignment));
        }
        // `globalThis.Object = a` replaces a global,
        // `globalThis.Object.assign = a` changes one of its properties,
        // and `Object.keys = a` writes a property of the global directly.
        if track_globals {
            self.declarations.unmark_member_global(ast, member);
        }
    }

    #[inline(never)]
    fn finish_non_ident_call(&mut self, call: CallExpression, callee: Expr) {
        let ast = self.ast;
        let node = call.node_id();
        let callee = unwrap_parens(ast, callee);
        let callee_id = callee.node_id();
        match ast.node_kind(callee_id) {
            NodeKind::IdentifierReference => {
                if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                    self.declarations.noinline.insert(callee_id);
                }
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(callee_id);
                }
                if self.flag(SCAN_CALLEES) {
                    let optional = call.optional(ast);
                    if !optional {
                        self.declarations.callees.insert(callee_id);
                    }
                    self.declarations.callee_calls.push(CalleeCall::new(
                        callee_id,
                        call,
                        call.arguments(ast).len(),
                        optional,
                    ));
                }
            }
            NodeKind::Function | NodeKind::ArrowFunctionExpression => {
                let declarations = &mut self.declarations;
                if let Some(iife) = parameters::Iife::read(
                    ast,
                    self.semantic,
                    call,
                    callee,
                    &mut declarations.param_symbols,
                ) {
                    declarations.iife_calls.push(iife);
                }
            }
            NodeKind::SequenceExpression => {
                if self.flag(SCAN_CALLEES) && !call.optional(ast) {
                    let mut tail = callee;
                    while let ExprData::SequenceExpression(seq) = ast.expr_data(tail) {
                        let Some(last) = seq.expressions(ast).iter().next_back() else {
                            break;
                        };
                        tail = unwrap_parens(ast, ast.get_node_in_sub_range(last));
                    }
                    let tail_id = tail.node_id();
                    if ast.node_kind(tail_id) == NodeKind::IdentifierReference {
                        self.declarations
                            .sequence_callee_calls
                            .push(CalleeCall::new(
                                tail_id,
                                call,
                                call.arguments(ast).len(),
                                false,
                            ));
                    }
                }
                if self.flag(SCAN_INLINE) {
                    collect_callable(ast, callee, &mut self.declarations.inline_candidates);
                }
            }
            NodeKind::ConditionalExpression
            | NodeKind::LogicalExpression
            | NodeKind::AssignmentExpression
            | NodeKind::ChainExpression
                if self.flag(SCAN_INLINE) =>
            {
                collect_callable(ast, callee, &mut self.declarations.inline_candidates);
            }
            _ => {}
        }
    }
    fn walk_program(&mut self, program: Program) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::TopLevel;
        for id in program.body(ast).iter() {
            let _ = self.walk_stmt(ast.get_node_in_sub_range(id));
        }
        self.top_level_state = saved;
        self.order.finish(program.node_id(), start);
    }

    fn walk_stmt(&mut self, stmt: Stmt) -> u8 {
        let ast = self.ast;
        match ast.kind_data(stmt.node_id()) {
            NodeKindData::ExpressionStatement(statement) => {
                let expr = statement.expression(ast);
                let expr_id = expr.node_id();
                match ast.kind_data(expr_id) {
                    NodeKindData::AssignmentExpression(assignment) => {
                        self.walk_assignment_inner(assignment, true);
                    }
                    NodeKindData::CallExpression(call) => {
                        self.walk_call_expression(call);
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                    NodeKindData::SequenceExpression(sequence) => {
                        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                            self.push_unused(expr);
                        }
                        self.walk_sequence_expression(sequence);
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                    NodeKindData::ParenthesizedExpression(paren) => {
                        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                            self.push_unused(expr);
                        }
                        self.walk_expr_id(paren.expression(ast).node_id());
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                    _ => {
                        self.walk_expr_id(expr_id);
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                }
                JUMP_NONE
            }
            NodeKindData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(decl, false);
                JUMP_NONE
            }
            NodeKindData::BlockStatement(block) => self.walk_block_statement(block),
            NodeKindData::IfStatement(statement) => {
                let node = statement.node_id();
                let scan_branches = self.flag(SCAN_BRANCHES);
                let start = if scan_branches { self.order.tick() } else { 0 };
                let saved = self.top_level_state;
                if saved == TopLevelState::TopLevel {
                    self.declarations.top_level_ifs.insert(node);
                }
                let test = statement.test(ast);
                self.walk_expr_id(test.node_id());
                self.top_level_state = if saved == TopLevelState::None {
                    TopLevelState::None
                } else {
                    TopLevelState::Joinable
                };
                let cons_jump = self.walk_stmt(statement.consequent(ast));
                let alternate = statement.alternate(ast);
                let alt_jump = if let Some(alternate) = alternate {
                    self.walk_stmt(alternate)
                } else {
                    JUMP_NONE
                };
                self.top_level_state = saved;
                if scan_branches {
                    self.declarations.branches.push((node, start));
                }
                if !self.flag(SCAN_STATEMENT_LISTS) {
                    JUMP_NONE
                } else if alternate.is_some() {
                    if cons_jump == JUMP_ALWAYS && alt_jump == JUMP_ALWAYS {
                        JUMP_ALWAYS
                    } else if cons_jump != JUMP_NONE || alt_jump != JUMP_NONE {
                        if Value::of(ast, test).is_some() {
                            JUMP_ALWAYS
                        } else {
                            JUMP_IF_DECIDED
                        }
                    } else {
                        JUMP_NONE
                    }
                } else if cons_jump != JUMP_NONE {
                    JUMP_IF_DECIDED
                } else {
                    JUMP_NONE
                }
            }
            NodeKindData::ReturnStatement(statement) => {
                if let Some(argument) = statement.argument(ast) {
                    self.walk_expr_id(argument.node_id());
                    if self.flag(SCAN_INLINE) {
                        maybe_collect_callable(
                            ast,
                            argument,
                            &mut self.declarations.inline_candidates,
                        );
                    }
                }
                JUMP_ALWAYS
            }
            NodeKindData::Function(function) => {
                self.walk_function(function);
                JUMP_NONE
            }
            NodeKindData::ForStatement(statement) => {
                let node = statement.node_id();
                let start = self.order.tick();
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                if let Some(init) = statement.init(ast) {
                    let init_id = init.node_id();
                    if let NodeKindData::VariableDeclaration(decl) = ast.kind_data(init_id) {
                        self.walk_variable_declaration(decl, true);
                    } else {
                        self.walk_expr_id(init_id);
                    }
                }
                if let Some(test) = statement.test(ast) {
                    self.walk_expr_id(test.node_id());
                }
                if let Some(update) = statement.update(ast) {
                    self.walk_expr_id(update.node_id());
                }
                let _ = self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                let extent = self.order.finish(node, start);
                if scan_loops {
                    self.declarations.loops[loop_idx].end = extent.end;
                }
                if self.flag(SCAN_BRANCHES) {
                    self.declarations.branches.push((node, start));
                }
                JUMP_NONE
            }
            NodeKindData::ForInStatement(statement) => {
                let node = statement.node_id();
                let start = self.order.tick();
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let left_id = statement.left(ast).node_id();
                match ast.kind_data(left_id) {
                    NodeKindData::VariableDeclaration(decl) => {
                        self.walk_variable_declaration(decl, true);
                    }
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(left_id);
                    }
                    NodeKindData::MemberExpression(member) => {
                        self.walk_member_expression(member, false);
                        if self.flag(SCAN_TRACK_GLOBALS) {
                            self.declarations.unmark_member_global(ast, member);
                        }
                    }
                    _ => {
                        self.walk_binding_pattern_id(left_id);
                    }
                }
                self.walk_expr_id(statement.right(ast).node_id());
                let _ = self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                let extent = self.order.finish(node, start);
                if scan_loops {
                    self.declarations.loops[loop_idx].end = extent.end;
                }
                JUMP_NONE
            }
            NodeKindData::ForOfStatement(statement) => {
                let node = statement.node_id();
                let start = self.order.tick();
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let left_id = statement.left(ast).node_id();
                match ast.kind_data(left_id) {
                    NodeKindData::VariableDeclaration(decl) => {
                        self.walk_variable_declaration(decl, true);
                    }
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(left_id);
                    }
                    NodeKindData::MemberExpression(member) => {
                        self.walk_member_expression(member, false);
                        if self.flag(SCAN_TRACK_GLOBALS) {
                            self.declarations.unmark_member_global(ast, member);
                        }
                    }
                    _ => {
                        self.walk_binding_pattern_id(left_id);
                    }
                }
                self.walk_expr_id(statement.right(ast).node_id());
                let _ = self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                let extent = self.order.finish(node, start);
                if scan_loops {
                    self.declarations.loops[loop_idx].end = extent.end;
                }
                JUMP_NONE
            }
            NodeKindData::WhileStatement(statement) => {
                let scan_loops = self.flag(SCAN_LOOPS);
                let scan_branches = self.flag(SCAN_BRANCHES);
                let need_extent = scan_loops || scan_branches;
                let start = if need_extent { self.order.tick() } else { 0 };
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_expr_id(statement.test(ast).node_id());
                let _ = self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                if need_extent {
                    if scan_loops {
                        self.declarations.loops[loop_idx].end = self.order.end();
                    }
                    if scan_branches {
                        self.declarations
                            .branches
                            .push((statement.node_id(), start));
                    }
                }
                JUMP_NONE
            }
            NodeKindData::DoWhileStatement(statement) => {
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let start = self.order.tick();
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let _ = self.walk_stmt(statement.body(ast));
                self.walk_expr_id(statement.test(ast).node_id());
                self.top_level_state = saved;
                if scan_loops {
                    self.declarations.loops[loop_idx].end = self.order.end();
                }
                JUMP_NONE
            }
            NodeKindData::SwitchStatement(statement) => {
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let discriminant = statement.discriminant(ast);
                self.walk_expr_id(discriminant.node_id());
                let scan_return_guards = self.flag(SCAN_RETURN_GUARDS);
                let const_disc = self.flag(SCAN_STATEMENT_LISTS)
                    && matches!(Value::of(ast, discriminant), Some(v) if v != Value::BigInt);
                let mut any_case_jump = JUMP_NONE;
                for id in statement.cases(ast).iter() {
                    let case = ast.get_node_in_sub_range(id);
                    let consequent = case.consequent(ast);
                    if scan_return_guards && !consequent.is_empty() {
                        self.declarations.statement_lists.push(StatementListInfo {
                            list: consequent,
                            function_body: false,
                            async_generator: self.async_generator,
                        });
                    }
                    if let Some(test) = case.test(ast) {
                        self.walk_expr_id(test.node_id());
                    }
                    let list_start = self.order.end();
                    let (non_final_jump, any_jump) = self.walk_stmt_list::<true>(consequent);
                    let list_end = self.order.end();
                    self.record_unreachable_list(
                        consequent,
                        Extent {
                            start: list_start,
                            end: list_end,
                        },
                        non_final_jump,
                    );
                    if any_jump > any_case_jump {
                        any_case_jump = any_jump;
                    }
                }
                self.top_level_state = saved;
                self.order.finish(statement.node_id(), start);
                if const_disc { any_case_jump } else { JUMP_NONE }
            }
            NodeKindData::TryStatement(statement) => {
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let _ = self.walk_block_statement(statement.block(ast));
                if let Some(handler) = statement.handler(ast) {
                    self.walk_catch_clause(handler);
                }
                if let Some(finalizer) = statement.finalizer(ast) {
                    let _ = self.walk_block_statement(finalizer);
                }
                self.top_level_state = saved;
                JUMP_NONE
            }
            NodeKindData::ThrowStatement(statement) => {
                self.walk_expr_id(statement.argument(ast).node_id());
                JUMP_ALWAYS
            }
            NodeKindData::LabeledStatement(statement) => {
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let _ = self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                JUMP_NONE
            }
            NodeKindData::WithStatement(statement) => {
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_expr_id(statement.object(ast).node_id());
                let _ = self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                self.order.finish(statement.node_id(), start);
                JUMP_NONE
            }
            NodeKindData::Class(class) => {
                self.walk_class(class);
                JUMP_NONE
            }
            NodeKindData::ImportDeclaration(decl) => {
                for id in decl.specifiers(ast).iter() {
                    let spec = ast.get_node_in_sub_range(id);
                    let local = match ast.import_declaration_specifier_data(spec) {
                        ImportDeclarationSpecifierData::ImportSpecifier(spec) => spec.local(ast),
                        ImportDeclarationSpecifierData::ImportDefaultSpecifier(spec) => {
                            spec.local(ast)
                        }
                        ImportDeclarationSpecifierData::ImportNamespaceSpecifier(spec) => {
                            spec.local(ast)
                        }
                    };
                    self.order.leaf(local.node_id());
                }
                JUMP_NONE
            }
            NodeKindData::ExportNamedDeclaration(decl) => {
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                if let Some(inner) = decl.declaration(ast) {
                    self.walk_decl(inner);
                }
                for id in decl.specifiers(ast).iter() {
                    let spec = ast.get_node_in_sub_range(id);
                    if let Some(local) = spec.local(ast).as_identifier_name(ast) {
                        self.order.leaf(local.node_id());
                    }
                }
                self.top_level_state = saved;
                JUMP_NONE
            }
            NodeKindData::ExportDefaultDeclaration(decl) => {
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let inner = decl.declaration(ast);
                match ast.kind_data(inner.node_id()) {
                    NodeKindData::Function(function) => self.walk_function(function),
                    NodeKindData::Class(class) => self.walk_class(class),
                    NodeKindData::TsFunction(_) | NodeKindData::TsInterfaceDeclaration(_) => {
                        self.walk_export_default_fallback(inner);
                    }
                    _ => self.walk_expr_id(inner.node_id()),
                }
                self.top_level_state = saved;
                self.order.finish(decl.node_id(), start);
                JUMP_NONE
            }
            NodeKindData::BreakStatement(_) | NodeKindData::ContinueStatement(_) => JUMP_ALWAYS,
            NodeKindData::EmptyStatement(_)
            | NodeKindData::DebuggerStatement(_)
            | NodeKindData::ExportAllDeclaration(_)
            | NodeKindData::TsTypeAliasDeclaration(_)
            | NodeKindData::TsInterfaceDeclaration(_)
            | NodeKindData::TsGlobalDeclaration(_)
            | NodeKindData::TsNamespaceExportDeclaration(_) => JUMP_NONE,
            _ => {
                self.walk_stmt_fallback(stmt);
                JUMP_NONE
            }
        }
    }

    #[inline]
    fn walk_decl(&mut self, decl: Decl) {
        let ast = self.ast;
        match ast.kind_data(decl.node_id()) {
            NodeKindData::VariableDeclaration(decl) => self.walk_variable_declaration(decl, false),
            NodeKindData::Function(function) => self.walk_function(function),
            NodeKindData::Class(class) => self.walk_class(class),
            NodeKindData::TsTypeAliasDeclaration(_)
            | NodeKindData::TsInterfaceDeclaration(_)
            | NodeKindData::TsGlobalDeclaration(_) => {}
            _ => self.walk_decl_fallback(decl),
        }
    }

    #[inline]
    fn walk_function_body(&mut self, body: FunctionBody) {
        let ast = self.ast;
        let start = self.order.tick();
        if self.flag(SCAN_DIRECTIVES)
            && !body.directives(ast).is_empty()
            && let Some(enclosing_fn) = self.enclosing_fn
        {
            self.declarations
                .directive_bodies
                .push((enclosing_fn, body.node_id()));
        }
        let stmts = body.body(ast);
        if self.flag(SCAN_RETURN_GUARDS) && !stmts.is_empty() {
            self.declarations.statement_lists.push(StatementListInfo {
                list: stmts,
                function_body: true,
                async_generator: self.async_generator,
            });
        }
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::TopLevel;
        let (non_final_jump, _) = self.walk_stmt_list::<false>(stmts);
        self.top_level_state = saved;
        let extent = self.order.finish(body.node_id(), start);
        self.record_unreachable_list(stmts, extent, non_final_jump);
    }

    #[inline]
    fn walk_block_statement(&mut self, block: BlockStatement) -> u8 {
        let ast = self.ast;
        let start = self.order.tick();
        let body = block.body(ast);
        if self.flag(SCAN_RETURN_GUARDS) && !body.is_empty() {
            self.declarations.statement_lists.push(StatementListInfo {
                list: body,
                function_body: false,
                async_generator: self.async_generator,
            });
        }
        let (non_final_jump, any_jump) = self.walk_stmt_list::<true>(body);
        let extent = self.order.finish(block.node_id(), start);
        self.record_unreachable_list(body, extent, non_final_jump);
        any_jump
    }

    fn walk_static_block(&mut self, block: StaticBlock) {
        let ast = self.ast;
        let start = self.order.tick();
        let body = block.body(ast);
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        self.top_level_state = TopLevelState::None;
        self.async_generator = false;
        let (non_final_jump, _) = self.walk_stmt_list::<false>(body);
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        let extent = self.order.finish(block.node_id(), start);
        self.record_unreachable_list(body, extent, non_final_jump);
    }

    fn walk_catch_clause(&mut self, catch: CatchClause) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        if let Some(param) = catch.param(ast) {
            if let Some(scope) = self.semantic.scope_of(catch.node_id()) {
                self.declarations.catch_scopes.push(scope);
            }
            let param_id = param.node_id();
            if ast.node_kind(param_id) == NodeKind::BindingIdentifier {
                self.order.leaf(param_id);
            } else {
                let param_start = self.order.tick();
                self.walk_binding_pattern_id(param_id);
                self.order.finish(param_id, param_start);
            }
        }
        let _ = self.walk_block_statement(catch.body(ast));
        self.top_level_state = saved;
        self.order.finish(catch.node_id(), start);
    }

    #[inline]
    fn walk_formal_parameters(&mut self, params: FormalParameters) -> Extent {
        let ast = self.ast;
        let start = self.order.tick();
        let items = params.items(ast);
        let rest = params.rest(ast);
        let mut complex = false;
        if !items.is_empty() {
            for id in items.iter() {
                let item = ast.get_node_in_sub_range(id);
                let parameter = match ast.formal_parameter_item_data(item) {
                    FormalParameterItemData::FormalParameter(parameter) => parameter,
                    FormalParameterItemData::TsParameterProperty(property) => {
                        complex = true;
                        let decorators = property.decorators(ast);
                        if !decorators.is_empty() {
                            for decorator in decorators.iter() {
                                self.walk_decorator(ast.get_node_in_sub_range(decorator));
                            }
                        }
                        property.parameter(ast)
                    }
                };
                if self.walk_formal_parameter(parameter) {
                    complex = true;
                }
            }
        }
        if let Some(rest) = rest {
            let decorators = rest.decorators(ast);
            if !decorators.is_empty() {
                complex = true;
                for decorator in decorators.iter() {
                    self.walk_decorator(ast.get_node_in_sub_range(decorator));
                }
            }
            let arg_id = rest.argument(ast).node_id();
            if ast.node_kind(arg_id) == NodeKind::BindingIdentifier {
                self.order.leaf(arg_id);
            } else {
                complex = true;
                self.walk_binding_pattern_id(arg_id);
            }
        }
        let id = params.node_id();
        if complex {
            self.declarations.complex_params.insert(id);
        }
        self.order.finish(id, start)
    }

    #[inline]
    fn walk_formal_parameter(&mut self, parameter: FormalParameter) -> bool {
        let ast = self.ast;
        let mut complex = false;
        let decorators = parameter.decorators(ast);
        if !decorators.is_empty() {
            complex = true;
            for decorator in decorators.iter() {
                self.walk_decorator(ast.get_node_in_sub_range(decorator));
            }
        }
        let pattern_id = parameter.pattern(ast).node_id();
        if ast.node_kind(pattern_id) == NodeKind::BindingIdentifier {
            self.order.leaf(pattern_id);
        } else {
            complex = true;
            self.walk_binding_pattern_id(pattern_id);
        }
        if let Some(initializer) = parameter.initializer(ast) {
            complex = true;
            self.walk_expr_id(initializer.node_id());
        }
        complex
    }

    fn walk_function(&mut self, function: Function) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        let saved_fn = self.enclosing_fn;
        self.top_level_state = TopLevelState::None;
        let is_async = function.r#async(ast);
        let is_generator = function.generator(ast);
        self.async_generator = is_async && is_generator;
        if is_generator && self.flag(SCAN_GENERATORS) {
            self.declarations
                .generator_functions
                .insert(function.node_id());
        }
        self.enclosing_fn = Some(function.node_id());
        let id = function.id(ast);
        let params = function.params(ast);
        // The walk reads the parameters next, so they are read here first.
        let declared = (function.function_type(ast) == FunctionType::FunctionDeclaration)
            .then_some(id)
            .flatten()
            .map(|binding| {
                let symbols = &mut self.declarations.param_symbols;
                let params = parameters::ParamList::read(ast, self.semantic, params, symbols);
                (binding.node_id(), params)
            });
        if let Some(binding) = id {
            self.order.leaf(binding.node_id());
        }
        let params_extent = self.walk_formal_parameters(params);
        let body = function.body(ast);
        self.walk_function_body(body);
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.enclosing_fn = saved_fn;
        self.record_parameters_end(function.node_id(), params_extent, false);
        let extent = self.order.finish(function.node_id(), start);
        if let Some((binding, params)) = declared {
            if self.flag(SCAN_INLINE)
                && !is_async
                && !is_generator
                && params.all_simple(&self.declarations.param_symbols)
                && body.directives(ast).is_empty()
            {
                let stmts = body.body(ast);
                match stmts.len() {
                    0 => {
                        self.declarations
                            .wrapper_functions
                            .push((binding, function, params, None));
                    }
                    1 => {
                        if let NodeKindData::ReturnStatement(ret) =
                            ast.kind_data(stmts.get_node(ast, 0).unwrap().node_id())
                        {
                            let arg = ret.argument(ast);
                            let keep = match arg {
                                None => true,
                                Some(expr) => matches!(
                                    ast.node_kind(expr.node_id()),
                                    NodeKind::IdentifierReference
                                        | NodeKind::ParenthesizedExpression
                                        | NodeKind::StringLiteral
                                        | NodeKind::NumericLiteral
                                        | NodeKind::BooleanLiteral
                                        | NodeKind::NullLiteral
                                        | NodeKind::UnaryExpression
                                        | NodeKind::BinaryExpression
                                        | NodeKind::LogicalExpression
                                        | NodeKind::ConditionalExpression
                                        | NodeKind::CallExpression
                                        | NodeKind::ChainExpression
                                        | NodeKind::MemberExpression
                                        | NodeKind::TemplateLiteral
                                        | NodeKind::SequenceExpression
                                ),
                            };
                            if keep {
                                self.declarations
                                    .wrapper_functions
                                    .push((binding, function, params, arg));
                            }
                        }
                    }
                    _ => {}
                }
            }
            self.declarations.record_function(
                self.semantic.symbol_of(binding),
                binding,
                function,
                extent,
                params,
            );
        }
    }

    fn walk_arrow_function_expression(&mut self, arrow: ArrowFunctionExpression) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        let saved_fn = self.enclosing_fn;
        self.top_level_state = TopLevelState::None;
        self.async_generator = false;
        self.enclosing_fn = Some(arrow.node_id());
        let params_extent = self.walk_formal_parameters(arrow.params(ast));
        let expr_body = match ast.arrow_function_body_data(arrow.body(ast)) {
            ArrowFunctionBodyData::FunctionBody(body) => {
                self.walk_function_body(body);
                None
            }
            ArrowFunctionBodyData::Expr(expr) => {
                self.walk_expr_id(expr.node_id());
                Some(expr)
            }
        };
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.enclosing_fn = saved_fn;
        self.record_parameters_end(arrow.node_id(), params_extent, expr_body.is_some());
        if self.flag(SCAN_INLINE)
            && let Some(expr) = expr_body
        {
            maybe_collect_callable(ast, expr, &mut self.declarations.inline_candidates);
        }
        self.order.finish(arrow.node_id(), start);
    }

    fn walk_class(&mut self, class: Class) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        let decorators = class.decorators(ast);
        if !decorators.is_empty() {
            for decorator in decorators.iter() {
                self.walk_decorator(ast.get_node_in_sub_range(decorator));
            }
        }
        let id = class.id(ast);
        if let Some(binding) = id {
            self.order.leaf(binding.node_id());
        }
        if let Some(super_class) = class.super_class(ast) {
            self.walk_expr_id(super_class.node_id());
        }
        self.walk_class_body(class.body(ast));
        self.top_level_state = saved;
        if class.class_type(ast) == ClassType::ClassDeclaration
            && let Some(binding) = id
        {
            let binding_id = binding.node_id();
            self.declarations
                .record_class(self.semantic.symbol_of(binding_id), binding_id, class);
        }
        self.order.finish(class.node_id(), start);
    }

    fn walk_class_body(&mut self, body: ClassBody) {
        let ast = self.ast;
        let start = self.order.tick();
        for id in body.body(ast).iter() {
            let element = ast.get_node_in_sub_range(id);
            match ast.class_element_data(element) {
                ClassElementData::MethodDefinition(method) => {
                    let decorators = method.decorators(ast);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            self.walk_decorator(ast.get_node_in_sub_range(decorator));
                        }
                    }
                    let key_id = method.key(ast).node_id();
                    if method.computed(ast) {
                        self.walk_expr_id(key_id);
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key_id) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    self.walk_function(method.value(ast));
                }
                ClassElementData::PropertyDefinition(prop) => {
                    let decorators = prop.decorators(ast);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            self.walk_decorator(ast.get_node_in_sub_range(decorator));
                        }
                    }
                    let key_id = prop.key(ast).node_id();
                    if prop.computed(ast) {
                        self.walk_expr_id(key_id);
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key_id) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    if let Some(value) = prop.value(ast) {
                        self.walk_expr_id(value.node_id());
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    self.walk_static_block(block);
                }
                ClassElementData::TsMethodDefinition(method) => {
                    self.walk_ts_method_definition_fallback(method);
                }
                ClassElementData::TsIndexSignature(_) => {}
            }
        }
        self.order.finish(body.node_id(), start);
    }

    #[cold]
    fn walk_decorator(&mut self, decorator: Decorator) {
        let start = self.order.tick();
        self.walk_expr_id(decorator.expression(self.ast).node_id());
        self.order.finish(decorator.node_id(), start);
    }

    #[inline(never)]
    fn walk_variable_declaration(&mut self, declaration: VariableDeclaration, in_loop_head: bool) {
        let ast = self.ast;
        let kind = declaration.kind(ast);
        if kind == VariableKind::Var {
            match self.top_level_state {
                TopLevelState::TopLevel => {
                    self.declarations.top_level.insert(declaration.node_id());
                }
                TopLevelState::Joinable => {
                    self.declarations.joinable.insert(declaration.node_id());
                }
                TopLevelState::None => {}
            }
        }
        let collect_inline = self.flag(SCAN_INLINE);
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            let pattern = declarator.id(ast);
            let init = declarator.init(ast);
            let start = self.order.tick();
            let pattern_id = pattern.node_id();
            let simple_binding = if ast.node_kind(pattern_id) == NodeKind::BindingIdentifier {
                self.order.leaf(pattern_id);
                Some(pattern_id)
            } else {
                self.walk_binding_pattern_id(pattern_id);
                None
            };
            if let Some(init) = init {
                self.walk_expr_id(init.node_id());
            }
            let extent = Extent {
                start,
                end: self.order.end(),
            };
            let mut declarator_tag = DECL_TAG_DECLARATOR;
            if let Some(init) = init {
                let unwrapped = unwrap_parens(ast, init);
                match ast.expr_data(unwrapped) {
                    ExprData::CallExpression(call) if collect_inline => {
                        let callee = unwrap_parens(ast, call.callee(ast));
                        if matches!(
                            ast.node_kind(callee.node_id()),
                            NodeKind::Function | NodeKind::ArrowFunctionExpression
                        ) {
                            self.declarations.iife_inits.push(call);
                        }
                    }
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                        declarator_tag = DECL_TAG_FUNC_DECLARATOR;
                    }
                    ExprData::IdentifierReference(_) if self.flag(SCAN_REDUCE_FUNCS) => {
                        declarator_tag = DECL_TAG_MAYBE_FUNC_DECLARATOR;
                    }
                    ExprData::LogicalExpression(_) | ExprData::ConditionalExpression(_)
                        if self.flag(SCAN_REDUCE_FUNCS)
                            && self.flag(SCAN_BRANCHES)
                            && may_fold_to_function_or_ident(
                                ast,
                                unwrapped,
                                self.flag(SCAN_HAS_DEFINES),
                                0,
                            ) =>
                    {
                        declarator_tag = DECL_TAG_MAYBE_FUNC_DECLARATOR;
                    }
                    _ => {}
                }
            }
            if let Some(binding_id) = simple_binding {
                let symbol = self.semantic.symbol_of(binding_id);
                if !in_loop_head
                    && let Some(symbol) = symbol
                    && self.flag(SCAN_TYPEOFS)
                    && kind == VariableKind::Var
                    && self.enclosing_fn.is_some()
                    && may_have_primitive_init(ast, self.semantic, init, self.flag(SCAN_INLINE))
                {
                    self.declarations.typeof_vars.push((symbol, binding_id));
                }
                let entry = Declarator {
                    node: declarator,
                    holder: declaration,
                    init,
                    kind,
                    in_loop_head,
                    extent,
                };
                self.declarations
                    .record_declarator(symbol, binding_id, entry, declarator_tag);
            }
        }
    }

    #[inline]
    fn walk_sequence_expression(&mut self, sequence: SequenceExpression) {
        let ast = self.ast;
        let exprs = sequence.expressions(ast);
        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
            let mut items = exprs.iter();
            items.next_back();
            while let Some(id) = items.next_back() {
                self.push_unused(ast.get_node_in_sub_range(id));
            }
        }
        for id in exprs.iter() {
            self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
        }
    }

    #[inline]
    fn walk_arguments(&mut self, args: SubRange<Argument>) {
        let ast = self.ast;
        for id in args.iter() {
            self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
        }
    }

    #[inline]
    fn walk_call_expression(&mut self, call: CallExpression) {
        let ast = self.ast;
        let callee = call.callee(ast);
        let callee_id = callee.node_id();
        let args = call.arguments(ast);
        match ast.kind_data(callee_id) {
            NodeKindData::IdentifierReference(_) => {
                self.order.leaf(callee_id);
                if !args.is_empty() {
                    self.walk_arguments(args);
                }
                let node = call.node_id();
                if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                    self.declarations.noinline.insert(callee_id);
                }
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(callee_id);
                }
                if self.flag(SCAN_CALLEES) {
                    let optional = call.optional(ast);
                    if !optional {
                        self.declarations.callees.insert(callee_id);
                    }
                    self.declarations.callee_calls.push(CalleeCall::new(
                        callee_id,
                        call,
                        args.len(),
                        optional,
                    ));
                }
            }
            NodeKindData::MemberExpression(member) => {
                self.walk_member_expression(member, false);
                if !args.is_empty() {
                    self.walk_arguments(args);
                }
            }
            _ => {
                self.walk_expr_id(callee_id);
                if !args.is_empty() {
                    self.walk_arguments(args);
                }
                self.finish_non_ident_call(call, callee);
            }
        }
    }

    #[inline]
    fn walk_conditional_expression(&mut self, expr: ConditionalExpression) {
        let ast = self.ast;
        let scan_branches = self.flag(SCAN_BRANCHES);
        let start = if scan_branches { self.order.tick() } else { 0 };
        self.walk_expr_id(expr.test(ast).node_id());
        self.walk_expr_id(expr.consequent(ast).node_id());
        self.walk_expr_id(expr.alternate(ast).node_id());
        if self.flag(SCAN_CONDITIONALS) {
            self.declarations.branches.push((expr.node_id(), start));
        }
    }

    #[inline]
    fn walk_logical_expression(&mut self, expr: LogicalExpression) {
        let ast = self.ast;
        if self.flag(SCAN_BRANCHES) {
            let start = self.order.tick();
            self.walk_expr_id(expr.left(ast).node_id());
            self.walk_expr_id(expr.right(ast).node_id());
            self.declarations.branches.push((expr.node_id(), start));
        } else {
            self.walk_expr_id(expr.left(ast).node_id());
            self.walk_expr_id(expr.right(ast).node_id());
        }
    }

    fn walk_expr_id(&mut self, mut node_id: NodeId) {
        let ast = self.ast;
        loop {
            match ast.kind_data(node_id) {
                NodeKindData::IdentifierReference(_) => {
                    self.order.leaf(node_id);
                    return;
                }
                NodeKindData::StringLiteral(_)
                | NodeKindData::NumericLiteral(_)
                | NodeKindData::BooleanLiteral(_)
                | NodeKindData::NullLiteral(_)
                | NodeKindData::ThisExpression(_)
                | NodeKindData::Super(_)
                | NodeKindData::BigIntLiteral(_)
                | NodeKindData::RegExpLiteral(_)
                | NodeKindData::MetaProperty(_) => return,
                NodeKindData::MemberExpression(member) => {
                    self.walk_member_expression(member, false);
                    return;
                }
                NodeKindData::CallExpression(call) => {
                    self.walk_call_expression(call);
                    return;
                }
                NodeKindData::BinaryExpression(binary) => {
                    let left_is_ident = self.walk_safe_global_expr(binary.left(ast));
                    let right = unwrap_parens(ast, binary.right(ast));
                    let right_id = right.node_id();
                    let right_is_ident = match ast.kind_data(right_id) {
                        NodeKindData::IdentifierReference(_) => {
                            self.order.leaf(right_id);
                            if self.flag(SCAN_TRACK_GLOBALS) {
                                self.declarations.safe_global_reads.insert(right_id);
                            }
                            true
                        }
                        NodeKindData::NumericLiteral(_)
                        | NodeKindData::StringLiteral(_)
                        | NodeKindData::BooleanLiteral(_)
                        | NodeKindData::NullLiteral(_)
                        | NodeKindData::ThisExpression(_)
                        | NodeKindData::Super(_)
                        | NodeKindData::BigIntLiteral(_)
                        | NodeKindData::RegExpLiteral(_)
                        | NodeKindData::MetaProperty(_) => false,
                        _ => {
                            if left_is_ident
                                && self.flag(SCAN_EQ_BINARIES)
                                && matches!(
                                    binary.operator(ast),
                                    BinaryOperator::Equal
                                        | BinaryOperator::NotEqual
                                        | BinaryOperator::StrictEqual
                                        | BinaryOperator::StrictNotEqual
                                )
                            {
                                self.declarations.eq_binaries.push(binary);
                            }
                            node_id = right_id;
                            continue;
                        }
                    };
                    if (left_is_ident || right_is_ident)
                        && self.flag(SCAN_EQ_BINARIES)
                        && matches!(
                            binary.operator(ast),
                            BinaryOperator::Equal
                                | BinaryOperator::NotEqual
                                | BinaryOperator::StrictEqual
                                | BinaryOperator::StrictNotEqual
                        )
                    {
                        self.declarations.eq_binaries.push(binary);
                    }
                    return;
                }
                NodeKindData::LogicalExpression(logical) => {
                    if self.flag(SCAN_BRANCHES) {
                        let start = self.order.tick();
                        self.walk_expr_id(logical.left(ast).node_id());
                        self.walk_expr_id(logical.right(ast).node_id());
                        self.declarations.branches.push((logical.node_id(), start));
                        return;
                    }
                    self.walk_expr_id(logical.left(ast).node_id());
                    node_id = logical.right(ast).node_id();
                }
                NodeKindData::AssignmentExpression(assignment) => {
                    self.walk_assignment_inner(assignment, false);
                    return;
                }
                NodeKindData::UnaryExpression(unary) => {
                    let argument = unary.argument(ast);
                    match unary.operator(ast) {
                        UnaryOperator::Delete => {
                            self.walk_expr_id(argument.node_id());
                            let argument = unwrap_parens(ast, argument);
                            if self.flag(SCAN_REDUCE_FUNCS) {
                                self.declarations.deleted.insert(argument.node_id());
                            }
                            if self.flag(SCAN_TRACK_GLOBALS)
                                && let ExprData::MemberExpression(member) = ast.expr_data(argument)
                            {
                                self.declarations.unmark_member_global(ast, member);
                            }
                            return;
                        }
                        UnaryOperator::Typeof => {
                            let _ = self.walk_safe_global_expr(argument);
                            if self.flag(SCAN_TYPEOFS)
                                && let Some(enclosing_fn) = self.enclosing_fn
                            {
                                self.declarations.record_typeof_fn(enclosing_fn);
                            }
                            return;
                        }
                        _ => {
                            node_id = argument.node_id();
                        }
                    }
                }
                NodeKindData::UpdateExpression(update) => {
                    let arg_id = update.argument(ast).node_id();
                    match ast.kind_data(arg_id) {
                        NodeKindData::IdentifierReference(_) => {
                            self.order.leaf(arg_id);
                        }
                        NodeKindData::MemberExpression(member) => {
                            self.walk_member_expression(member, false);
                            if self.flag(SCAN_TRACK_GLOBALS) {
                                self.declarations.unmark_member_global(ast, member);
                            }
                        }
                        _ => self.walk_expr_id(arg_id),
                    }
                    return;
                }
                NodeKindData::ConditionalExpression(cond) => {
                    self.walk_conditional_expression(cond);
                    return;
                }
                NodeKindData::ParenthesizedExpression(paren) => {
                    node_id = paren.expression(ast).node_id();
                }
                NodeKindData::ChainExpression(chain) => {
                    node_id = chain.expression(ast).node_id();
                }
                NodeKindData::SpreadElement(spread) => {
                    node_id = spread.argument(ast).node_id();
                }
                NodeKindData::ArrayExpression(arr) => {
                    for id in arr.elements(ast).iter() {
                        if let Some(elem) = ast.get_node_in_sub_range(id) {
                            self.walk_expr_id(elem.node_id());
                        }
                    }
                    return;
                }
                NodeKindData::ObjectExpression(obj) => {
                    for id in obj.properties(ast).iter() {
                        let prop = ast.get_node_in_sub_range(id);
                        match ast.object_property_kind_data(prop) {
                            ObjectPropertyKindData::ObjectProperty(prop) => {
                                if prop.computed(ast) {
                                    self.walk_expr_id(prop.key(ast).node_id());
                                }
                                self.walk_expr_id(prop.value(ast).node_id());
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                self.walk_expr_id(spread.argument(ast).node_id());
                            }
                        }
                    }
                    return;
                }
                NodeKindData::NewExpression(new_expr) => {
                    let _ = self.walk_safe_global_expr(new_expr.callee(ast));
                    let args = new_expr.arguments(ast);
                    if !args.is_empty() {
                        self.walk_arguments(args);
                    }
                    return;
                }
                NodeKindData::SequenceExpression(seq) => {
                    self.walk_sequence_expression(seq);
                    return;
                }
                NodeKindData::TemplateLiteral(tpl) => {
                    for id in tpl.expressions(ast).iter() {
                        self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
                    }
                    return;
                }
                NodeKindData::TaggedTemplateExpression(tagged) => {
                    self.walk_expr_id(tagged.tag(ast).node_id());
                    for id in tagged.quasi(ast).expressions(ast).iter() {
                        self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
                    }
                    return;
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    self.walk_arrow_function_expression(arrow);
                    return;
                }
                NodeKindData::Function(func) => {
                    self.walk_function(func);
                    return;
                }
                NodeKindData::Class(class) => {
                    self.walk_class(class);
                    return;
                }
                NodeKindData::AwaitExpression(expr) => {
                    node_id = expr.argument(ast).node_id();
                }
                NodeKindData::YieldExpression(expr) => {
                    let Some(arg) = expr.argument(ast) else {
                        return;
                    };
                    node_id = arg.node_id();
                }
                NodeKindData::ImportExpression(imp) => {
                    if let Some(options) = imp.options(ast) {
                        self.walk_expr_id(imp.source(ast).node_id());
                        node_id = options.node_id();
                    } else {
                        node_id = imp.source(ast).node_id();
                    }
                }
                NodeKindData::PrivateIdentifier(_) => {
                    if self.flag(SCAN_REDUCE_FUNCS) {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    return;
                }
                _ => {
                    self.walk_expr_fallback(node_id);
                    return;
                }
            }
        }
    }

    fn walk_binding_pattern_id(&mut self, mut node_id: NodeId) {
        let ast = self.ast;
        loop {
            match ast.kind_data(node_id) {
                NodeKindData::BindingIdentifier(_) | NodeKindData::IdentifierReference(_) => {
                    self.order.leaf(node_id);
                    return;
                }
                NodeKindData::MemberExpression(member) => {
                    self.walk_member_expression(member, false);
                    return;
                }
                NodeKindData::AssignmentPattern(pattern) => {
                    self.walk_assignment_pattern(pattern);
                    return;
                }
                NodeKindData::BindingRestElement(rest) => {
                    self.walk_binding_rest_element(rest);
                    return;
                }
                NodeKindData::ArrayPattern(array) => {
                    self.walk_array_pattern(array);
                    return;
                }
                NodeKindData::ObjectPattern(object) => {
                    for id in object.properties(ast).iter() {
                        self.walk_binding_property(ast.get_node_in_sub_range(id));
                    }
                    if let Some(rest) = object.rest(ast) {
                        node_id = rest.node_id();
                    } else {
                        return;
                    }
                }
                NodeKindData::BindingProperty(property) => {
                    self.walk_binding_property(property);
                    return;
                }
                _ => {
                    self.walk_expr_id(node_id);
                    return;
                }
            }
        }
    }

    #[inline]
    fn walk_array_pattern(&mut self, array: ArrayPattern) {
        let ast = self.ast;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        for id in array.elements(ast).iter() {
            if let Some(element) = ast.get_node_in_sub_range(id) {
                self.walk_binding_pattern_id(element.node_id());
                if track_globals {
                    self.declarations
                        .unmark_binding_pattern_member_global(ast, element);
                }
            }
        }
        if let Some(rest) = array.rest(ast) {
            self.walk_binding_rest_element(rest);
        }
    }

    #[inline]
    fn walk_assignment_pattern(&mut self, pattern: AssignmentPattern) {
        let ast = self.ast;
        let left = pattern.left(ast);
        let right = pattern.right(ast);
        self.walk_binding_pattern_id(left.node_id());
        self.walk_expr_id(right.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(ast, left);
            self.declarations.unmark_expr_member_global(ast, right);
        }
    }

    #[inline]
    fn walk_binding_rest_element(&mut self, rest: BindingRestElement) {
        let ast = self.ast;
        let arg = rest.argument(ast);
        self.walk_binding_pattern_id(arg.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(ast, arg);
        }
    }

    #[inline]
    fn walk_binding_property(&mut self, property: BindingProperty) {
        let ast = self.ast;
        let key = property.key(ast);
        let computed = property.computed(ast);
        if computed {
            self.walk_expr_id(key.node_id());
        }
        let value = property.value(ast);
        self.walk_binding_pattern_id(value.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            if computed && let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
                self.declarations.unmark_expr_member_global(ast, expr);
            }
            self.declarations
                .unmark_binding_pattern_member_global(ast, value);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_stmt_fallback(&mut self, stmt: Stmt) {
        stmt.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_decl_fallback(&mut self, decl: Decl) {
        decl.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_export_default_fallback(&mut self, decl: ExportDefaultDeclarationKind) {
        decl.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_method_definition_fallback(&mut self, method: TsMethodDefinition) {
        method.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_expr_fallback(&mut self, node_id: NodeId) {
        match self.ast.kind_data(node_id) {
            NodeKindData::JsxElement(el) => el.visit_children_with(self),
            NodeKindData::JsxFragment(fr) => fr.visit_children_with(self),
            NodeKindData::TsAsExpression(node) => node.visit_children_with(self),
            NodeKindData::TsSatisfiesExpression(node) => node.visit_children_with(self),
            NodeKindData::TsTypeAssertion(node) => node.visit_children_with(self),
            NodeKindData::TsNonNullExpression(node) => node.visit_children_with(self),
            NodeKindData::TsInstantiationExpression(node) => node.visit_children_with(self),
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Scan<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    #[inline]
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        let _ = self.walk_stmt(node);
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        self.walk_expr_id(node.node_id());
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        self.walk_binding_pattern_id(node.node_id());
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        self.walk_binding_pattern_id(node.node_id());
    }

    #[inline]
    fn visit_simple_assignment_target(&mut self, node: SimpleAssignmentTarget) {
        self.walk_binding_pattern_id(node.node_id());
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        self.order.leaf(node.node_id());
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        self.order.leaf(node.node_id());
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        self.order.leaf(node.node_id());
    }

    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(local) = node.local(self.ast).as_identifier_name(self.ast) {
            self.order.leaf(local.node_id());
        }
    }

    fn visit_private_identifier(&mut self, _node: PrivateIdentifier) {
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.private_names.push(self.order.tick());
        }
    }

    fn visit_formal_parameters(&mut self, params: FormalParameters) {
        let _ = self.walk_formal_parameters(params);
    }

    fn visit_formal_parameter(&mut self, param: FormalParameter) {
        self.walk_formal_parameter(param);
    }

    fn visit_decorator(&mut self, decorator: Decorator) {
        self.walk_decorator(decorator);
    }

    fn visit_function(&mut self, function: Function) {
        self.walk_function(function);
    }

    fn visit_class(&mut self, class: Class) {
        self.walk_class(class);
    }

    fn visit_block_statement(&mut self, block: BlockStatement) {
        let _ = self.walk_block_statement(block);
    }

    fn visit_variable_declaration(&mut self, declaration: VariableDeclaration) {
        self.walk_variable_declaration(declaration, false);
    }

    fn visit_logical_expression(&mut self, expr: LogicalExpression) {
        self.walk_logical_expression(expr);
    }
}

impl Declarations {
    /// Scans the program tree, and numbers its nodes in the same walk.
    pub(in crate::compress) fn scan(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        options: &CompressOptions,
        track_globals: bool,
    ) -> (Self, TreeOrder) {
        let want_noinline = options.reduce_funcs || options.collapse_vars || options.inline;
        let want_pure = options.side_effects;
        let mut has_noinline = false;
        let mut has_pure = false;
        let comments = ast.comments();
        if (want_noinline || want_pure) && !comments.is_empty() {
            let source = ast.source().as_bytes();
            for comment in comments {
                if comment.kind == CommentKind::Block {
                    match ast.get_utf8(comment.value(source)).as_bytes().trim_ascii() {
                        b"@__NOINLINE__" | b"#__NOINLINE__" if want_noinline => has_noinline = true,
                        b"@__PURE__" | b"#__PURE__" if want_pure => has_pure = true,
                        _ => {}
                    }
                    if (!want_noinline || has_noinline) && (!want_pure || has_pure) {
                        break;
                    }
                }
            }
        }
        let node_count = ast.node_count();
        let mut declarations = Self::default();
        let symbol_count = semantic.iter_symbols().size_hint().1.unwrap_or(0);
        if symbol_count > 0 {
            declarations.symbol_decls = vec![DECL_EMPTY; symbol_count];
        }
        if track_globals {
            declarations.safe_global_reads = IdSet::with_capacity(node_count);
        }
        let track_callees = options.reduce_funcs || options.inline || options.side_effects;
        if node_count >= 512 {
            if track_callees {
                declarations.callees = IdSet::with_capacity(node_count);
            }
            declarations.top_level = IdSet::with_capacity(node_count);
            declarations.top_level_ifs = IdSet::with_capacity(node_count);
            declarations.joinable = IdSet::with_capacity(node_count);
        }
        let collect_write_only =
            options.unused && !options.keep_fn_names && !options.keep_class_names;
        let collect_writes = collect_write_only || (options.unused && options.collapse_vars);
        let collect_property_writes = options.unused && options.pristine_globals;
        let mut flags = 0u32;
        if options.directives {
            flags |= SCAN_DIRECTIVES;
        }
        if options.collapse_vars || options.conditionals {
            flags |= SCAN_GENERATORS;
        }
        if options.dead_code {
            flags |= SCAN_STATEMENT_LISTS | SCAN_BRANCHES | SCAN_CONDITIONALS;
        }
        if options.conditionals && options.target >= 2020 {
            flags |= SCAN_CONDITIONALS | SCAN_RETURN_GUARDS;
            if options.target >= 2021 {
                flags |= SCAN_LOOPS;
            }
        }
        if options.reduce_funcs {
            flags |= SCAN_REDUCE_FUNCS | SCAN_LOOPS;
        }
        if track_callees {
            flags |= SCAN_CALLEES;
        }
        if options.inline {
            flags |= SCAN_INLINE;
        }
        if collect_writes {
            flags |= SCAN_WRITES;
        }
        if collect_write_only || collect_property_writes {
            flags |= SCAN_UNUSED_ASSIGNMENTS;
        }
        if collect_property_writes {
            flags |= SCAN_PROPERTY_WRITES;
        }
        if has_noinline {
            flags |= SCAN_NOINLINE;
        }
        if has_pure {
            flags |= SCAN_PURE;
        }
        if track_globals {
            flags |= SCAN_TRACK_GLOBALS;
        }
        if options.typeofs {
            flags |= SCAN_TYPEOFS;
        }
        if options.reduce_vars && options.evaluate {
            flags |= SCAN_EQ_BINARIES;
        }
        if !options.defines.is_empty() {
            flags |= SCAN_HAS_DEFINES;
        }
        let mut scan = Scan {
            ast,
            semantic,
            order: TreeOrder::with_capacity(node_count),
            flags,
            top_level_state: TopLevelState::None,
            async_generator: false,
            enclosing_fn: None,
            unused_assignments: Vec::new(),
            declarations,
        };
        scan.walk_program(ast.root_program());
        debug_assert!(scan.unused_assignments.is_empty());
        debug_assert!(!scan.async_generator);
        debug_assert!(scan.enclosing_fn.is_none());
        let declarations = scan.declarations;
        debug_assert!(declarations.private_names.is_sorted());
        debug_assert!(
            declarations
                .loops
                .windows(2)
                .all(|pair| pair[0].start < pair[1].start)
        );
        (declarations, scan.order)
    }
}
