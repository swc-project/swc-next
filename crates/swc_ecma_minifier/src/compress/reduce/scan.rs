//! Single-pass AST walker that populates [`Declarations`] and [`TreeOrder`].

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, ArrayPattern, ArrowFunctionBodyData,
    ArrowFunctionExpression, AssignmentExpression, AssignmentOperator, AssignmentPattern,
    AssignmentTarget, AssignmentTargetData, Ast, AstNode, AstUtf8, BinaryExpression,
    BinaryOperator, BindingIdentifier, BindingPattern, BindingPatternData, BindingProperty,
    BindingRestElement, BlockStatement, CallExpression, CatchClause, Class, ClassBody,
    ClassElementData, ClassType, ConditionalExpression, Decl, DeclData, Decorator,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportDefaultDeclarationKindData,
    ExportNamedDeclaration, ExportSpecifier, Expr, ExprData, ExpressionStatement, ForInStatement,
    ForOfStatement, ForStatement, ForStatementInitData, ForStatementLeftData, FormalParameter,
    FormalParameterItemData, FormalParameterPatternData, FormalParameters, Function, FunctionBody,
    FunctionType, IdentifierReference, IfStatement, ImportDeclaration,
    ImportDeclarationSpecifierData, JsxIdentifier, LabeledStatement, LogicalExpression,
    LogicalOperator, MemberExpression, NewExpression, NodeId, NodeKind, NodeKindData,
    ObjectExpression, ObjectPropertyKindData, PrivateIdentifier, Program, PropertyKeyData,
    ReturnStatement, SequenceExpression, SimpleAssignmentTarget, SimpleAssignmentTargetData,
    StaticBlock, Stmt, SubRange, SwitchStatement, ThrowStatement, TryStatement, TsMethodDefinition,
    UnaryOperator, UpdateExpression, VariableDeclaration, VariableKind, Visit, VisitWith,
    WhileStatement, WithStatement,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags};

use super::declarations::{
    CalleeCall, DECL_EMPTY, DECL_TAG_DECLARATOR, DECL_TAG_FUNC_DECLARATOR,
    DECL_TAG_MAYBE_FUNC_DECLARATOR, Declarations, Declarator, StatementListInfo, Write,
};
use crate::{
    CompressOptions,
    compress::{
        inline::noinline,
        order::{Extent, TreeOrder},
        parameters,
        value::Value,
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
const SCAN_VAR_BLOCKS: u32 = 1 << 18;
const SCAN_REDUCE_VARS: u32 = 1 << 19;
const SCAN_GLOBAL_WRITES: u32 = 1 << 20;

/// Whether a statement can cause `always_jumps` to return `true`.
const JUMP_NONE: u8 = 0;
/// Only if an `if` statement within the statement is decided.
const JUMP_IF_DECIDED: u8 = 1;
/// Even when no `if` statement has been decided.
const JUMP_ALWAYS: u8 = 2;

const PROTO_GLOBAL_MASK: u32 =
    (1 << crate::compress::collapse::STRING_INDEX) | (1 << crate::compress::collapse::ARRAY_INDEX);

/// Bitmask of property-name byte lengths still needed by `track_globals` in
/// `walk_member_expression`: bits 4..=7 cover unpatched `STABLE_NAMESPACES`
/// names (`Math`/`JSON`=4, `Array`=5, `Object`/`Number`/`String`/`Symbol`=6,
/// `Reflect`/`Promise`/`console`=7) and bit 9 covers `"prototype"` while
/// `String` or `Array` is unpatched.
#[inline]
const fn member_len_mask(patched: u32) -> u16 {
    let missing = !patched;
    let mut mask = 0u16;
    if missing & ((1 << 2) | (1 << 3)) != 0 {
        mask |= 1 << 4;
    }
    if missing & (1 << 1) != 0 {
        mask |= 1 << 5;
    }
    if missing & ((1 << 0) | (1 << 4) | (1 << 5) | (1 << 6)) != 0 {
        mask |= 1 << 6;
    }
    if missing & ((1 << 7) | (1 << 8) | crate::compress::collapse::CONSOLE_PATCHED) != 0 {
        mask |= 1 << 7;
    }
    if missing & PROTO_GLOBAL_MASK != 0 {
        mask |= 1 << 9;
    }
    mask
}

/// Contiguous leaf literal kinds (`Super..=RegExpLiteral`, 1..=8) that need
/// no numbering or child traversal. `MetaProperty` is handled on the cold path
/// so the expression fast path compiles to a single unsigned range check.
#[inline(always)]
fn is_fast_leaf_literal(data: ExprData) -> bool {
    matches!(
        data,
        ExprData::Super(_)
            | ExprData::ThisExpression(_)
            | ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
    )
}

/// Walks the tree for `Declarations::scan`.
///
/// `#[repr(C)]` places hot scalar/pointer fields at small offsets (`0..96`)
/// ahead of `declarations` so hot-loop accesses use compact immediate offsets.
#[repr(C)]
struct Scan<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    flags: u32,
    /// Active length bitmask for `walk_member_expression` global tracking
    /// (`0` when `SCAN_TRACK_GLOBALS` is unset or all tracked names are patched).
    member_len_mask: u16,
    top_level_state: TopLevelState,
    async_generator: bool,
    enclosing_fn: Option<NodeId>,
    order: TreeOrder,
    /// Assignments whose values are unused, pushed in reverse child order on
    /// entering the enclosing expression statement or sequence so each sits on
    /// top when its assignment exits.
    unused_assignments: Vec<NodeId>,
    declarations: Declarations,
}

#[inline(always)]
fn node_kind_fast(ast: &Ast<'_>, id: NodeId) -> NodeKind {
    let kinds = &ast.node_kinds().raw;
    debug_assert!(id.index() < kinds.len());
    // SAFETY: `id` is a live node belonging to this immutable `ast`.
    unsafe { *kinds.get_unchecked(id.index()) }
}

#[inline]
fn unwrap_parens(ast: &Ast<'_>, mut expr: Expr) -> Expr {
    while let ExprData::ParenthesizedExpression(paren) = ast.expr_data(expr) {
        expr = paren.expression(ast);
    }
    expr
}

impl Scan<'_, '_> {
    #[inline]
    fn flag(&self, bit: u32) -> bool {
        self.flags & bit != 0
    }

    #[inline]
    fn sync_member_len_mask(&mut self) {
        self.member_len_mask = member_len_mask(self.declarations.patched_globals);
    }

    /// Records the value of `parameters_end` for `function`, after the walk
    /// numbered its parameters. Without parameters, nothing asks for the end.
    /// A separate body scope exists only when the parameters contain
    /// expressions (`complex`), so a function or arrow without complex
    /// parameters records `0` directly without reading `semantic.scope`.
    #[inline]
    fn record_parameters_end(
        &mut self,
        function: NodeId,
        params_end: u32,
        complex: bool,
        expression_body: bool,
    ) {
        if params_end == 0 {
            return;
        }
        let Some(scope) = self.semantic.scope_of(function) else {
            return;
        };
        let end = if !complex {
            0
        } else if self.semantic.scope_function_body(scope).is_some() {
            params_end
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
            match ast.expr_data(expr) {
                ExprData::AssignmentExpression(_) => {
                    self.unused_assignments.push(expr.node_id());
                    return;
                }
                ExprData::ParenthesizedExpression(paren) => {
                    expr = paren.expression(ast);
                }
                ExprData::SequenceExpression(sequence) => {
                    let Some(id) = sequence.expressions(ast).iter().next_back() else {
                        return;
                    };
                    expr = ast.get_node_in_sub_range(id);
                }
                _ => return,
            }
        }
    }

    #[inline(always)]
    fn is_property_write_symbol(&self, symbol: swc_next_ecma_ast::SymbolId) -> bool {
        let flags = self.semantic.symbol_flags(symbol);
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
    }

    /// Checks a member property name whose length and leading byte matched a
    /// remaining unpatched global namespace or `"prototype"`.
    #[cold]
    #[inline(never)]
    fn record_member_global_bytes(&mut self, bytes: &[u8], object: Expr, check_namespace: bool) {
        if check_namespace
            && bytes.len() <= 7
            && let Some(index) = crate::compress::collapse::stable_global_index(bytes)
            && index < crate::compress::collapse::STABLE_NAMESPACES
        {
            self.declarations.patched_globals |= 1 << index;
            self.sync_member_len_mask();
        } else if check_namespace && bytes == b"console" {
            self.declarations.patched_globals |= crate::compress::collapse::CONSOLE_PATCHED;
            self.sync_member_len_mask();
        } else if bytes == b"prototype" {
            self.record_prototype_patch(object);
            self.sync_member_len_mask();
        }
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
    #[inline]
    fn walk_stmt_list<const NEED_ANY: bool>(
        &mut self,
        list: SubRange<Stmt>,
        var_block: Option<NodeId>,
    ) -> (u8, u8) {
        let len = list.len();
        if len == 0 {
            return (JUMP_NONE, JUMP_NONE);
        }
        let ast = self.ast;
        if !self.flag(SCAN_STATEMENT_LISTS) || (!NEED_ANY && len < 2) {
            for id in list.iter() {
                let stmt = ast.get_node_in_sub_range(id);
                self.walk_stmt_in_list_no_jump(ast, stmt, var_block);
            }
            return (JUMP_NONE, JUMP_NONE);
        }
        let mut iter = list.iter();
        let last_id = iter.next_back().unwrap();
        let mut non_final_jump = JUMP_NONE;
        for id in iter {
            let stmt = ast.get_node_in_sub_range(id);
            let jump = self.walk_stmt_in_list(ast, stmt, var_block);
            if jump > non_final_jump {
                non_final_jump = jump;
            }
        }
        let last_stmt = ast.get_node_in_sub_range(last_id);
        if NEED_ANY {
            let last_jump = self.walk_stmt_in_list(ast, last_stmt, var_block);
            (non_final_jump, non_final_jump.max(last_jump))
        } else {
            self.walk_stmt_in_list_no_jump(ast, last_stmt, var_block);
            (non_final_jump, JUMP_NONE)
        }
    }

    #[inline(always)]
    fn walk_stmt_in_list(&mut self, ast: &Ast<'_>, stmt: Stmt, var_block: Option<NodeId>) -> u8 {
        let id = stmt.node_id();
        match node_kind_fast(ast, id) {
            NodeKind::ExpressionStatement => {
                // SAFETY: `id` has kind `NodeKind::ExpressionStatement`.
                self.walk_expression_statement(unsafe {
                    ExpressionStatement::from_node_id_unchecked(id)
                });
                JUMP_NONE
            }
            NodeKind::VariableDeclaration => {
                // SAFETY: `id` has kind `NodeKind::VariableDeclaration`.
                self.walk_variable_declaration(
                    unsafe { VariableDeclaration::from_node_id_unchecked(id) },
                    false,
                    var_block,
                );
                JUMP_NONE
            }
            NodeKind::BlockStatement => {
                // SAFETY: `id` has kind `NodeKind::BlockStatement`.
                self.walk_block_statement(unsafe { BlockStatement::from_node_id_unchecked(id) })
            }
            NodeKind::IfStatement => {
                // SAFETY: `id` has kind `NodeKind::IfStatement`.
                self.walk_if_statement(unsafe { IfStatement::from_node_id_unchecked(id) })
            }
            NodeKind::ReturnStatement => {
                // SAFETY: `id` has kind `NodeKind::ReturnStatement`.
                self.walk_return_statement(unsafe { ReturnStatement::from_node_id_unchecked(id) });
                JUMP_ALWAYS
            }
            NodeKind::Function => {
                // SAFETY: `id` has kind `NodeKind::Function`.
                self.walk_function(unsafe { Function::from_node_id_unchecked(id) });
                JUMP_NONE
            }
            NodeKind::BreakStatement | NodeKind::ContinueStatement => JUMP_ALWAYS,
            NodeKind::EmptyStatement => JUMP_NONE,
            _ => self.walk_stmt_other(stmt),
        }
    }

    #[inline(always)]
    fn walk_stmt_in_list_no_jump(&mut self, ast: &Ast<'_>, stmt: Stmt, var_block: Option<NodeId>) {
        let id = stmt.node_id();
        match node_kind_fast(ast, id) {
            NodeKind::ExpressionStatement => {
                // SAFETY: `id` has kind `NodeKind::ExpressionStatement`.
                self.walk_expression_statement(unsafe {
                    ExpressionStatement::from_node_id_unchecked(id)
                });
            }
            NodeKind::VariableDeclaration => {
                // SAFETY: `id` has kind `NodeKind::VariableDeclaration`.
                self.walk_variable_declaration(
                    unsafe { VariableDeclaration::from_node_id_unchecked(id) },
                    false,
                    var_block,
                );
            }
            NodeKind::BlockStatement => {
                // SAFETY: `id` has kind `NodeKind::BlockStatement`.
                let _ = self
                    .walk_block_statement(unsafe { BlockStatement::from_node_id_unchecked(id) });
            }
            NodeKind::IfStatement => {
                // SAFETY: `id` has kind `NodeKind::IfStatement`.
                let _ = self.walk_if_statement(unsafe { IfStatement::from_node_id_unchecked(id) });
            }
            NodeKind::ReturnStatement => {
                // SAFETY: `id` has kind `NodeKind::ReturnStatement`.
                self.walk_return_statement(unsafe { ReturnStatement::from_node_id_unchecked(id) });
            }
            NodeKind::Function => {
                // SAFETY: `id` has kind `NodeKind::Function`.
                self.walk_function(unsafe { Function::from_node_id_unchecked(id) });
            }
            NodeKind::BreakStatement | NodeKind::ContinueStatement | NodeKind::EmptyStatement => {}
            _ => {
                let _ = self.walk_stmt_other(stmt);
            }
        }
    }

    /// Walks `expr` in a non-escaping position (binary operand, `typeof`
    /// operand, `new` callee) and returns whether its unwrapped node is an
    /// `IdentifierReference`.
    #[inline(always)]
    fn walk_safe_global_expr(&mut self, mut expr: Expr) -> bool {
        let ast = self.ast;
        loop {
            let data = ast.expr_data(expr);
            if let ExprData::IdentifierReference(ident) = data {
                self.order.leaf_safe(ident.node_id());
                return true;
            }
            if is_fast_leaf_literal(data) {
                return false;
            }
            if let ExprData::MemberExpression(member) = data {
                self.walk_member_expression::<true>(member);
                return false;
            }
            if let ExprData::ParenthesizedExpression(paren) = data {
                expr = paren.expression(ast);
                continue;
            }
            if let ExprData::CallExpression(call) = data {
                self.walk_call_expression(call);
            } else {
                self.walk_expr_complex(data);
            }
            return false;
        }
    }

    #[inline]
    fn walk_member_object(&mut self, mut object: Expr) {
        let ast = self.ast;
        loop {
            let data = ast.expr_data(object);
            if let ExprData::IdentifierReference(ident) = data {
                self.order.leaf_safe(ident.node_id());
                return;
            }
            if let ExprData::MemberExpression(inner_member) = data {
                self.walk_member_expression::<true>(inner_member);
                return;
            }
            if is_fast_leaf_literal(data) {
                return;
            }
            if let ExprData::ParenthesizedExpression(paren) = data {
                object = paren.expression(ast);
                continue;
            }
            if let ExprData::CallExpression(call) = data {
                self.walk_call_expression(call);
            } else {
                self.walk_expr_complex(data);
            }
            return;
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_member_prototype_slow(&mut self, name: AstUtf8, object: Expr) {
        if self.ast.get_utf8(name).as_bytes() == b"prototype" {
            self.record_prototype_patch(object);
            self.sync_member_len_mask();
        }
        self.walk_member_object(object);
    }

    #[inline(never)]
    fn walk_member_expression<const IS_MEMBER_OBJECT: bool>(
        &mut self,
        mut member: MemberExpression,
    ) {
        let ast = self.ast;
        loop {
            let object = member.object(ast);
            let prop = member.property(ast);
            match ast.property_key_data(prop) {
                PropertyKeyData::IdentifierName(ident) => {
                    if IS_MEMBER_OBJECT {
                        if (self.member_len_mask & (1 << 9)) != 0 {
                            let name = ident.name(ast);
                            if name.len() == 9 {
                                self.walk_member_prototype_slow(name, object);
                                return;
                            }
                        }
                    } else {
                        let mask = self.member_len_mask;
                        if mask != 0 {
                            let name = ident.name(ast);
                            let len = name.len();
                            if len <= 9 && (mask & (1u16 << len)) != 0 {
                                let bytes = ast.get_utf8(name).as_bytes();
                                if let Some(&first) = bytes.first()
                                    && ((len <= 7 && (b'A'..=b'W').contains(&first))
                                        || (len == 7 && first == b'c')
                                        || (len == 9 && first == b'p'))
                                {
                                    self.record_member_global_bytes(bytes, object, true);
                                }
                            }
                        }
                    }
                    let mut inner = object;
                    loop {
                        let data = ast.expr_data(inner);
                        if let ExprData::IdentifierReference(id_ref) = data {
                            self.order.leaf_safe(id_ref.node_id());
                            return;
                        }
                        if let ExprData::MemberExpression(inner_member) = data {
                            if IS_MEMBER_OBJECT {
                                member = inner_member;
                                break;
                            }
                            self.walk_member_expression::<true>(inner_member);
                            return;
                        }
                        if is_fast_leaf_literal(data) {
                            return;
                        }
                        if let ExprData::ParenthesizedExpression(paren) = data {
                            inner = paren.expression(ast);
                            continue;
                        }
                        if let ExprData::CallExpression(call) = data {
                            self.walk_call_expression(call);
                        } else {
                            self.walk_expr_complex(data);
                        }
                        return;
                    }
                }
                PropertyKeyData::Expr(prop_expr) => {
                    self.walk_computed_member_expression(object, prop_expr, IS_MEMBER_OBJECT);
                    return;
                }
            }
        }
    }

    #[inline(never)]
    fn walk_computed_member_expression(
        &mut self,
        object: Expr,
        prop_expr: Expr,
        is_member_object: bool,
    ) {
        let ast = self.ast;
        let prop_data = ast.expr_data(prop_expr);
        let mask = if is_member_object {
            self.member_len_mask & (1 << 9)
        } else {
            self.member_len_mask
        };
        if mask != 0
            && let ExprData::StringLiteral(literal) = prop_data
        {
            let value = literal.value(ast);
            let len = value.len();
            if len <= 9 && (mask & (1u16 << len)) != 0 {
                let bytes = ast.get_wtf8(value).as_bytes();
                if let Some(&first) = bytes.first()
                    && ((len <= 7 && (b'A'..=b'W').contains(&first))
                        || (len == 7 && first == b'c')
                        || (len == 9 && first == b'p'))
                {
                    self.record_member_global_bytes(bytes, object, !is_member_object);
                }
            }
        }
        self.walk_member_object(object);
        if let ExprData::IdentifierReference(ident) = prop_data {
            self.order.leaf(ident.node_id());
        } else if is_fast_leaf_literal(prop_data) {
            // Leaf literal property key; nothing to walk.
        } else if matches!(prop_data, ExprData::PrivateIdentifier(_)) {
            if self.flag(SCAN_REDUCE_FUNCS) {
                self.declarations.private_names.push(self.order.tick());
            }
        } else {
            self.walk_expr_non_leaf(prop_data);
        }
    }

    #[inline(never)]
    fn walk_member_assignment(
        &mut self,
        assignment: AssignmentExpression,
        member: MemberExpression,
        right: Expr,
        unused: bool,
    ) {
        self.walk_member_expression::<true>(member);
        self.finish_member_assignment(assignment, member, unused);
        self.walk_expr(right);
    }

    #[inline(never)]
    fn walk_pattern_assignment(&mut self, left: NodeId, right: Expr) {
        self.walk_binding_pattern_id(left);
        self.walk_expr(right);
    }

    #[cold]
    #[inline(never)]
    fn walk_assignment_write_grow(&mut self, ref_id: NodeId, write: Write, right: Expr) {
        self.declarations.writes.push((ref_id, write));
        self.walk_expr(right);
    }

    fn walk_assignment_inner(
        &mut self,
        assignment: AssignmentExpression,
        unused_from_parent: bool,
    ) {
        let ast = self.ast;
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
        let left = assignment.left(ast);
        let right = assignment.right(ast);
        match ast.assignment_target_data(left) {
            AssignmentTargetData::SimpleAssignmentTarget(target) => {
                match ast.simple_assignment_target_data(target) {
                    SimpleAssignmentTargetData::IdentifierReference(reference) => {
                        let ref_id = reference.node_id();
                        self.order.leaf(ref_id);
                        if assignment.operator(ast) == AssignmentOperator::Assign
                            && self.flag(SCAN_WRITES)
                        {
                            let entry = (ref_id, Write { assignment, unused });
                            let writes = &mut self.declarations.writes;
                            if writes.len() == writes.capacity() {
                                self.walk_assignment_write_grow(ref_id, entry.1, right);
                                return;
                            }
                            let len = writes.len();
                            // SAFETY: `len < writes.capacity()`.
                            unsafe {
                                writes.as_mut_ptr().add(len).write(entry);
                                writes.set_len(len + 1);
                            }
                        }
                        let right_data = ast.expr_data(right);
                        if let ExprData::IdentifierReference(ident) = right_data {
                            self.order.leaf(ident.node_id());
                        } else if is_fast_leaf_literal(right_data) {
                            // Leaf literal; nothing to walk.
                        } else if let ExprData::MemberExpression(member) = right_data {
                            self.walk_member_expression::<false>(member);
                        } else if let ExprData::CallExpression(call) = right_data {
                            self.walk_call_expression(call);
                        } else {
                            self.walk_expr_complex(right_data);
                        }
                    }
                    SimpleAssignmentTargetData::MemberExpression(member) => {
                        self.walk_member_assignment(assignment, member, right, unused);
                    }
                    _ => {
                        self.walk_pattern_assignment(left.node_id(), right);
                    }
                }
            }
            _ => {
                self.walk_pattern_assignment(left.node_id(), right);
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
        // A standalone top-level assignment cannot move with a call.
        // Within a function, even a separate statement can run in that call.
        let check_global_write =
            self.flag(SCAN_GLOBAL_WRITES) && (self.enclosing_fn.is_some() || !unused);
        if !check_prop_write && !track_globals && !check_global_write {
            return;
        }
        let object = unwrap_parens(ast, member.object(ast));
        let object_id = object.node_id();
        let object_kind = node_kind_fast(ast, object_id);
        match object_kind {
            NodeKind::IdentifierReference => {
                if check_prop_write {
                    if let Some(ref_id) = self.semantic.reference_of(object_id) {
                        match self.semantic.reference(ref_id).symbol {
                            Some(symbol) => {
                                if self.is_property_write_symbol(symbol)
                                    && let Some(key) =
                                        crate::compress::calls::property_name(ast, member)
                                    // These keys have special descriptors on functions or their prototypes.
                                    && !matches!(
                                        key,
                                        "__proto__"
                                            | "name"
                                            | "length"
                                            | "prototype"
                                            | "caller"
                                            | "arguments"
                                    )
                                {
                                    self.declarations
                                        .property_writes
                                        .push((object_id, assignment));
                                }
                            }
                            None => {
                                if check_global_write {
                                    self.record_global_ident_member_write(object, member);
                                }
                            }
                        }
                    }
                } else if check_global_write
                    && let ExprData::IdentifierReference(ident) = ast.expr_data(object)
                    && matches!(ident.name(ast).len(), 4 | 6 | 10)
                    && self
                        .semantic
                        .reference_of(object_id)
                        .is_some_and(|id| self.semantic.reference(id).symbol.is_none())
                {
                    self.record_global_ident_member_write(object, member);
                }
            }
            NodeKind::ThisExpression if check_global_write => {
                self.record_global_member_write(member);
            }
            _ => {}
        }
        // `globalThis.Object = a` replaces a global,
        // `globalThis.Object.assign = a` changes one of its properties,
        // and `Object.keys = a` writes a property of the global directly.
        if track_globals {
            self.declarations
                .unmark_member_global(ast, &mut self.order, member);
            self.sync_member_len_mask();
        }
    }

    #[cold]
    #[inline(never)]
    fn record_noinline(&mut self, call: CallExpression, callee_id: NodeId) {
        if noinline(self.ast, self.ast.span(call.node_id())) {
            self.declarations.noinline.insert(callee_id);
        }
    }

    #[inline(never)]
    fn walk_other_call(&mut self, call: CallExpression, callee: Expr, args: SubRange<Argument>) {
        let ast = self.ast;
        self.walk_expr(callee);
        if !args.is_empty() {
            self.walk_arguments(args);
        }
        let callee = unwrap_parens(ast, callee);
        let callee_id = callee.node_id();
        match ast.node_kind(callee_id) {
            NodeKind::IdentifierReference => {
                if self.flag(SCAN_NOINLINE) {
                    self.record_noinline(call, callee_id);
                }
                self.order.mark_safe(callee_id);
                if self.flag(SCAN_CALLEES) {
                    let optional = call.optional(ast);
                    self.declarations.callee_calls.push(CalleeCall::new(
                        callee_id,
                        call,
                        args.len(),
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
            NodeKind::SequenceExpression if self.flag(SCAN_CALLEES) && !call.optional(ast) => {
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
                        .push(CalleeCall::new(tail_id, call, args.len(), false));
                }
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
            self.walk_stmt_in_list_no_jump(ast, ast.get_node_in_sub_range(id), None);
        }
        self.top_level_state = saved;
        self.order.finish(program.node_id(), start);
    }

    /// Zero-frame tail-call dispatcher for statements whose jump result is
    /// ignored.
    fn walk_stmt_no_jump(&mut self, stmt: Stmt) {
        let ast = self.ast;
        self.walk_stmt_in_list_no_jump(ast, stmt, None);
    }

    /// Statement dispatcher returning jump status (`JUMP_NONE`/`JUMP_IF_DECIDED`/`JUMP_ALWAYS`).
    fn walk_stmt(&mut self, stmt: Stmt) -> u8 {
        let ast = self.ast;
        self.walk_stmt_in_list(ast, stmt, None)
    }

    #[inline(never)]
    fn walk_expression_statement_seq(&mut self, expr: Expr, sequence: SequenceExpression) {
        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
            self.push_unused(expr);
        }
        self.walk_sequence_expression(sequence);
    }

    #[inline(never)]
    fn walk_expression_statement_paren(&mut self, expr: Expr, inner: Expr) {
        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
            self.push_unused(expr);
        }
        self.walk_expr(inner);
    }

    #[cold]
    #[inline(never)]
    fn walk_expression_statement_pure(&mut self, expr: Expr) {
        let ast = self.ast;
        match ast.expr_data(expr) {
            ExprData::AssignmentExpression(assignment) => {
                self.walk_assignment_inner(assignment, true);
                return;
            }
            ExprData::CallExpression(call) => {
                self.walk_call_expression(call);
            }
            ExprData::SequenceExpression(sequence) => {
                if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                    self.push_unused(expr);
                }
                self.walk_sequence_expression(sequence);
            }
            ExprData::ParenthesizedExpression(paren) => {
                if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                    self.push_unused(expr);
                }
                self.walk_expr(paren.expression(ast));
            }
            data => {
                if let ExprData::IdentifierReference(ident) = data {
                    self.order.leaf(ident.node_id());
                } else if let ExprData::MemberExpression(member) = data {
                    self.walk_member_expression::<true>(member);
                } else if !is_fast_leaf_literal(data) {
                    self.walk_expr_non_leaf(data);
                }
            }
        }
        self.declarations.unused_calls(ast, expr);
    }

    #[inline(never)]
    fn walk_expression_statement(&mut self, statement: swc_next_ecma_ast::ExpressionStatement) {
        let ast = self.ast;
        let expr = statement.expression(ast);
        if self.flag(SCAN_PURE) {
            self.walk_expression_statement_pure(expr);
            return;
        }
        match ast.expr_data(expr) {
            ExprData::AssignmentExpression(assignment) => {
                self.walk_assignment_inner(assignment, true);
            }
            ExprData::CallExpression(call) => {
                self.walk_call_expression(call);
            }
            ExprData::MemberExpression(member) => {
                self.walk_member_expression::<true>(member);
            }
            ExprData::IdentifierReference(ident) => {
                self.order.leaf(ident.node_id());
            }
            ExprData::SequenceExpression(sequence) => {
                self.walk_expression_statement_seq(expr, sequence);
            }
            ExprData::ParenthesizedExpression(paren) => {
                self.walk_expression_statement_paren(expr, paren.expression(ast));
            }
            data => {
                if !is_fast_leaf_literal(data) {
                    self.walk_expr_complex(data);
                }
            }
        }
    }

    #[inline(never)]
    fn walk_if_statement(&mut self, statement: swc_next_ecma_ast::IfStatement) -> u8 {
        let ast = self.ast;
        let node = statement.node_id();
        let scan_branches = self.flag(SCAN_BRANCHES);
        let start = if scan_branches { self.order.tick() } else { 0 };
        let saved = self.top_level_state;
        if saved == TopLevelState::TopLevel {
            self.declarations.top_level_ifs.insert(node);
        }
        let test = statement.test(ast);
        self.walk_non_escaping_expr(test);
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

    #[inline(never)]
    fn walk_return_statement(&mut self, statement: swc_next_ecma_ast::ReturnStatement) {
        let ast = self.ast;
        if let Some(argument) = statement.argument(ast) {
            let data = ast.expr_data(argument);
            if let ExprData::IdentifierReference(ident) = data {
                self.order.leaf(ident.node_id());
            } else if is_fast_leaf_literal(data) {
                // Leaf literal; nothing to walk.
            } else if let ExprData::MemberExpression(member) = data {
                self.walk_member_expression::<false>(member);
            } else if let ExprData::CallExpression(call) = data {
                self.walk_call_expression(call);
            } else {
                self.walk_expr_complex(data);
            }
        }
    }

    /// Reserve the loop's position before visiting nested loops. All forms of
    /// `for` also need a tree-order entry. Only `for (;;)` and `while` can
    /// skip their bodies based on a test recorded in `branches`.
    #[inline]
    fn walk_loop(&mut self, stmt: Stmt, walk: impl FnOnce(&mut Self)) -> u8 {
        let node = stmt.node_id();
        let kind = self.ast.node_kind(node);
        let record_node = matches!(
            kind,
            NodeKind::ForStatement | NodeKind::ForInStatement | NodeKind::ForOfStatement
        );
        let record_branch = self.flag(SCAN_BRANCHES)
            && matches!(kind, NodeKind::ForStatement | NodeKind::WhileStatement);
        let scan_loops = self.flag(SCAN_LOOPS);
        let start = if record_node || record_branch || scan_loops {
            self.order.tick()
        } else {
            0
        };
        let loop_idx = self.declarations.loops.len();
        if scan_loops {
            self.declarations.loops.push(Extent { start, end: 0 });
        }

        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        walk(self);
        self.top_level_state = saved;

        if record_node {
            self.order.finish(node, start);
        }
        if scan_loops {
            self.declarations.loops[loop_idx].end = self.order.end();
        }
        if record_branch {
            self.declarations.branches.push((node, start));
        }
        JUMP_NONE
    }

    #[inline(never)]
    fn walk_stmt_other(&mut self, stmt: Stmt) -> u8 {
        let ast = self.ast;
        let id = stmt.node_id();
        match node_kind_fast(ast, id) {
            NodeKind::ForStatement => {
                // SAFETY: `id` has kind `NodeKind::ForStatement`.
                let statement = unsafe { ForStatement::from_node_id_unchecked(id) };
                self.walk_loop(stmt, |scan| {
                    if let Some(init) = statement.init(ast) {
                        match ast.for_statement_init_data(init) {
                            ForStatementInitData::VariableDeclaration(decl) => {
                                scan.walk_variable_declaration(decl, true, None);
                            }
                            ForStatementInitData::Expr(expr) => {
                                scan.walk_expr(expr);
                            }
                        }
                    }
                    if let Some(test) = statement.test(ast) {
                        scan.walk_non_escaping_expr(test);
                    }
                    if let Some(update) = statement.update(ast) {
                        scan.walk_expr(update);
                    }
                    scan.walk_stmt_no_jump(statement.body(ast));
                })
            }
            NodeKind::ForInStatement => {
                // SAFETY: `id` has kind `NodeKind::ForInStatement`.
                let statement = unsafe { ForInStatement::from_node_id_unchecked(id) };
                self.walk_loop(stmt, |scan| {
                    scan.walk_for_left(statement.left(ast));
                    scan.walk_expr(statement.right(ast));
                    scan.walk_stmt_no_jump(statement.body(ast));
                })
            }
            NodeKind::ForOfStatement => {
                // SAFETY: `id` has kind `NodeKind::ForOfStatement`.
                let statement = unsafe { ForOfStatement::from_node_id_unchecked(id) };
                self.walk_loop(stmt, |scan| {
                    scan.walk_for_left(statement.left(ast));
                    scan.walk_expr(statement.right(ast));
                    scan.walk_stmt_no_jump(statement.body(ast));
                })
            }
            NodeKind::WhileStatement => {
                // SAFETY: `id` has kind `NodeKind::WhileStatement`.
                let statement = unsafe { WhileStatement::from_node_id_unchecked(id) };
                self.walk_loop(stmt, |scan| {
                    scan.walk_non_escaping_expr(statement.test(ast));
                    scan.walk_stmt_no_jump(statement.body(ast));
                })
            }
            NodeKind::DoWhileStatement => {
                // SAFETY: `id` has kind `NodeKind::DoWhileStatement`.
                let statement =
                    unsafe { swc_next_ecma_ast::DoWhileStatement::from_node_id_unchecked(id) };
                self.walk_loop(stmt, |scan| {
                    scan.walk_stmt_no_jump(statement.body(ast));
                    scan.walk_non_escaping_expr(statement.test(ast));
                })
            }
            NodeKind::SwitchStatement => {
                // SAFETY: `id` has kind `NodeKind::SwitchStatement`.
                let statement = unsafe { SwitchStatement::from_node_id_unchecked(id) };
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let discriminant = statement.discriminant(ast);
                self.walk_non_escaping_expr(discriminant);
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
                        self.walk_expr(test);
                    }
                    let list_start = self.order.end();
                    let (non_final_jump, any_jump) = self.walk_stmt_list::<true>(consequent, None);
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
            NodeKind::TryStatement => {
                // SAFETY: `id` has kind `NodeKind::TryStatement`.
                let statement = unsafe { TryStatement::from_node_id_unchecked(id) };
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
            NodeKind::ThrowStatement => {
                // SAFETY: `id` has kind `NodeKind::ThrowStatement`.
                let statement = unsafe { ThrowStatement::from_node_id_unchecked(id) };
                self.walk_expr(statement.argument(ast));
                JUMP_ALWAYS
            }
            NodeKind::LabeledStatement => {
                // SAFETY: `id` has kind `NodeKind::LabeledStatement`.
                let statement = unsafe { LabeledStatement::from_node_id_unchecked(id) };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_stmt_no_jump(statement.body(ast));
                self.top_level_state = saved;
                JUMP_NONE
            }
            NodeKind::WithStatement => {
                // SAFETY: `id` has kind `NodeKind::WithStatement`.
                let statement = unsafe { WithStatement::from_node_id_unchecked(id) };
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_expr(statement.object(ast));
                self.walk_stmt_no_jump(statement.body(ast));
                self.top_level_state = saved;
                self.order.finish(statement.node_id(), start);
                JUMP_NONE
            }
            NodeKind::Class => {
                // SAFETY: `id` has kind `NodeKind::Class`.
                self.walk_class(unsafe { Class::from_node_id_unchecked(id) });
                JUMP_NONE
            }
            NodeKind::ImportDeclaration => {
                // SAFETY: `id` has kind `NodeKind::ImportDeclaration`.
                let decl = unsafe { ImportDeclaration::from_node_id_unchecked(id) };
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
            NodeKind::ExportNamedDeclaration => {
                // SAFETY: `id` has kind `NodeKind::ExportNamedDeclaration`.
                let decl = unsafe { ExportNamedDeclaration::from_node_id_unchecked(id) };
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
            NodeKind::ExportDefaultDeclaration => {
                // SAFETY: `id` has kind `NodeKind::ExportDefaultDeclaration`.
                let decl = unsafe { ExportDefaultDeclaration::from_node_id_unchecked(id) };
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let inner = decl.declaration(ast);
                match ast.export_default_declaration_kind_data(inner) {
                    ExportDefaultDeclarationKindData::Function(function) => {
                        self.walk_function(function);
                    }
                    ExportDefaultDeclarationKindData::Class(class) => self.walk_class(class),
                    ExportDefaultDeclarationKindData::TsFunction(_)
                    | ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_) => {
                        self.walk_export_default_fallback(inner);
                    }
                    ExportDefaultDeclarationKindData::Expr(expr) => self.walk_expr(expr),
                }
                self.top_level_state = saved;
                self.order.finish(decl.node_id(), start);
                JUMP_NONE
            }
            NodeKind::DebuggerStatement
            | NodeKind::ExportAllDeclaration
            | NodeKind::TsTypeAliasDeclaration
            | NodeKind::TsInterfaceDeclaration
            | NodeKind::TsGlobalDeclaration
            | NodeKind::TsNamespaceExportDeclaration => JUMP_NONE,
            _ => {
                self.walk_stmt_fallback(stmt);
                JUMP_NONE
            }
        }
    }

    #[inline]
    fn walk_for_left(&mut self, left: swc_next_ecma_ast::ForStatementLeft) {
        let ast = self.ast;
        match ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(decl, true, None);
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                match ast.assignment_target_data(target) {
                    AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                        match ast.simple_assignment_target_data(simple) {
                            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                                self.order.leaf(ident.node_id());
                            }
                            SimpleAssignmentTargetData::MemberExpression(member) => {
                                self.walk_member_expression::<true>(member);
                                if self.flag(SCAN_TRACK_GLOBALS) {
                                    self.declarations.unmark_member_global(
                                        ast,
                                        &mut self.order,
                                        member,
                                    );
                                    self.sync_member_len_mask();
                                }
                            }
                            _ => self.walk_binding_pattern_id(target.node_id()),
                        }
                    }
                    _ => self.walk_binding_pattern_id(target.node_id()),
                }
            }
        }
    }

    #[inline]
    fn walk_decl(&mut self, decl: Decl) {
        let ast = self.ast;
        match ast.decl_data(decl) {
            DeclData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(decl, false, None);
            }
            DeclData::Function(function) => {
                self.walk_function(function);
            }
            DeclData::Class(class) => self.walk_class(class),
            DeclData::TsTypeAliasDeclaration(_)
            | DeclData::TsInterfaceDeclaration(_)
            | DeclData::TsGlobalDeclaration(_) => {}
            _ => self.walk_decl_fallback(decl),
        }
    }

    #[inline]
    fn walk_function_body(&mut self, body: FunctionBody, has_complex_params: bool) {
        let ast = self.ast;
        let start = if has_complex_params {
            self.order.tick()
        } else {
            self.order.end()
        };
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
        let (non_final_jump, _) = self.walk_stmt_list::<false>(stmts, None);
        self.top_level_state = saved;
        let extent = if has_complex_params {
            self.order.finish(body.node_id(), start)
        } else {
            Extent {
                start,
                end: self.order.end(),
            }
        };
        self.record_unreachable_list(stmts, extent, non_final_jump);
    }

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
        let var_block = (self.flag(SCAN_VAR_BLOCKS)
            && self.top_level_state != TopLevelState::TopLevel)
            .then_some(block.node_id());
        let (non_final_jump, any_jump) = self.walk_stmt_list::<true>(body, var_block);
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
        let (non_final_jump, _) = self.walk_stmt_list::<false>(body, None);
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
    fn walk_formal_parameters(&mut self, params: FormalParameters) -> (u32, bool) {
        let ast = self.ast;
        let items = params.items(ast);
        let rest = params.rest(ast);
        if items.is_empty() && rest.is_none() {
            return (0, false);
        }
        let start = self.order.tick();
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
            let arg = rest.argument(ast);
            match ast.formal_parameter_pattern_data(arg) {
                FormalParameterPatternData::BindingIdentifier(ident) => {
                    self.order.leaf(ident.node_id());
                }
                _ => {
                    complex = true;
                    self.walk_binding_pattern_id(arg.node_id());
                }
            }
        }
        if complex {
            let id = params.node_id();
            self.declarations.complex_params.push(id);
            let extent = self.order.finish(id, start);
            (extent.end, true)
        } else {
            let end = self.order.end();
            (if end - start > 1 { end } else { 0 }, false)
        }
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
        let pattern = parameter.pattern(ast);
        match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(ident) => {
                self.order.leaf(ident.node_id());
            }
            _ => {
                complex = true;
                self.walk_binding_pattern_id(pattern.node_id());
            }
        }
        if let Some(initializer) = parameter.initializer(ast) {
            complex = true;
            self.walk_expr(initializer);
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
                let body = Some(function.body(ast));
                let params = parameters::ParamList::read(ast, self.semantic, params, body, symbols);
                (binding.node_id(), params)
            });
        if let Some(binding) = id {
            self.order.leaf(binding.node_id());
        }
        let (params_end, complex_params) =
            if params.items(ast).is_empty() && params.rest(ast).is_none() {
                (0, false)
            } else {
                self.walk_formal_parameters(params)
            };
        let body = function.body(ast);
        self.walk_function_body(body, complex_params);
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.enclosing_fn = saved_fn;
        if params_end != 0 {
            self.record_parameters_end(function.node_id(), params_end, complex_params, false);
        }
        if let Some((binding, params)) = declared {
            if self.flag(SCAN_INLINE) && !is_async && !is_generator {
                let stmts = body.body(ast);
                if stmts.len() <= 1
                    && params.all_simple(&self.declarations.param_symbols)
                    && body.directives(ast).is_empty()
                {
                    match stmts.len() {
                        0 => {
                            self.declarations
                                .wrapper_functions
                                .push((binding, function, params, None));
                        }
                        1 => {
                            let first_id = stmts.get_node(ast, 0).unwrap().node_id();
                            if node_kind_fast(ast, first_id) == NodeKind::ReturnStatement {
                                // SAFETY: `first_id` has kind `NodeKind::ReturnStatement`.
                                let ret =
                                    unsafe { ReturnStatement::from_node_id_unchecked(first_id) };
                                let arg = ret.argument(ast);
                                let keep = match arg {
                                    None => true,
                                    Some(expr) => matches!(
                                        ast.expr_data(expr),
                                        ExprData::IdentifierReference(_)
                                            | ExprData::ParenthesizedExpression(_)
                                            | ExprData::StringLiteral(_)
                                            | ExprData::NumericLiteral(_)
                                            | ExprData::BooleanLiteral(_)
                                            | ExprData::NullLiteral(_)
                                            | ExprData::UnaryExpression(_)
                                            | ExprData::BinaryExpression(_)
                                            | ExprData::LogicalExpression(_)
                                            | ExprData::ConditionalExpression(_)
                                            | ExprData::CallExpression(_)
                                            | ExprData::ChainExpression(_)
                                            | ExprData::MemberExpression(_)
                                            | ExprData::TemplateLiteral(_)
                                            | ExprData::SequenceExpression(_)
                                    ),
                                };
                                if keep {
                                    self.declarations
                                        .wrapper_functions
                                        .push((binding, function, params, arg));
                                }
                            }
                        }
                        _ => unreachable!(),
                    }
                }
            }
            self.declarations.record_function(
                self.semantic.symbol_of(binding),
                binding,
                function,
                params,
            );
        }
        self.order.finish(function.node_id(), start);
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
        let (params_end, complex_params) = self.walk_formal_parameters(arrow.params(ast));
        let is_expr_body = match ast.arrow_function_body_data(arrow.body(ast)) {
            ArrowFunctionBodyData::FunctionBody(body) => {
                self.walk_function_body(body, complex_params);
                false
            }
            ArrowFunctionBodyData::Expr(expr) => {
                self.walk_expr(expr);
                true
            }
        };
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.enclosing_fn = saved_fn;
        self.record_parameters_end(arrow.node_id(), params_end, complex_params, is_expr_body);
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
            self.walk_expr(super_class);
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
                    let key = method.key(ast);
                    if method.computed(ast) {
                        if let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
                            self.walk_class_key(start, expr);
                        }
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key.node_id()) == NodeKind::PrivateIdentifier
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
                    let key = prop.key(ast);
                    if prop.computed(ast) {
                        if let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
                            self.walk_class_key(start, expr);
                        }
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key.node_id()) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    if let Some(value) = prop.value(ast) {
                        self.walk_expr(value);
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

    /// Walks the computed key `expr` of the class whose body starts at
    /// `body`, and records its extent.
    fn walk_class_key(&mut self, body: u32, expr: Expr) {
        let start = self.order.end();
        self.walk_expr(expr);
        let extent = Extent {
            start,
            end: self.order.end(),
        };
        self.declarations.class_keys.push((body, extent));
    }

    #[cold]
    fn walk_decorator(&mut self, decorator: Decorator) {
        let start = self.order.tick();
        self.walk_expr(decorator.expression(self.ast));
        self.order.finish(decorator.node_id(), start);
    }

    #[cold]
    #[inline(never)]
    fn record_iife_init(&mut self, call: CallExpression) {
        let ast = self.ast;
        let callee = unwrap_parens(ast, call.callee(ast));
        if matches!(
            ast.expr_data(callee),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) {
            self.declarations.iife_inits.push(call);
        }
    }

    #[cold]
    #[inline(never)]
    fn is_const_value(&self, expr: Expr) -> bool {
        Value::of(self.ast, expr).is_some()
    }

    #[inline(never)]
    fn walk_variable_declaration(
        &mut self,
        declaration: VariableDeclaration,
        in_loop_head: bool,
        var_block: Option<NodeId>,
    ) {
        let ast = self.ast;
        let kind = declaration.kind(ast);
        if kind == VariableKind::Var {
            match self.top_level_state {
                TopLevelState::TopLevel => {
                    self.declarations.top_level.insert(declaration.node_id());
                }
                TopLevelState::Joinable => {
                    self.declarations.joinable.insert(declaration.node_id());
                    if let Some(block_id) = var_block {
                        self.declarations
                            .var_blocks
                            .insert(declaration.node_id(), block_id);
                    }
                }
                TopLevelState::None => {
                    if let Some(block_id) = var_block {
                        self.declarations
                            .var_blocks
                            .insert(declaration.node_id(), block_id);
                    }
                }
            }
        }
        let collect_inline = self.flag(SCAN_INLINE);
        let check_typeof_var = !in_loop_head
            && kind == VariableKind::Var
            && self.flag(SCAN_TYPEOFS)
            && self.enclosing_fn.is_some();
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            let pattern = declarator.id(ast);
            let init = declarator.init(ast);
            let start = self.order.tick();
            let simple_binding = match ast.binding_pattern_data(pattern) {
                BindingPatternData::BindingIdentifier(ident) => {
                    let binding_id = ident.node_id();
                    self.order.leaf(binding_id);
                    Some(binding_id)
                }
                _ => {
                    self.walk_binding_pattern_id(pattern.node_id());
                    None
                }
            };
            let mut declarator_tag = DECL_TAG_DECLARATOR;
            let mut maybe_primitive = true;
            let mut ident_init = None;
            if let Some(mut init_expr) = init {
                loop {
                    let init_data = ast.expr_data(init_expr);
                    match init_data {
                        ExprData::ParenthesizedExpression(paren) => {
                            init_expr = paren.expression(ast);
                        }
                        ExprData::IdentifierReference(ident) => {
                            let init_id = ident.node_id();
                            if self.flag(SCAN_REDUCE_VARS) {
                                ident_init = Some(init_id);
                            }
                            self.order.leaf(init_id);
                            declarator_tag = DECL_TAG_MAYBE_FUNC_DECLARATOR;
                            maybe_primitive = check_typeof_var
                                && collect_inline
                                && self
                                    .semantic
                                    .reference_of(init_id)
                                    .and_then(|id| self.semantic.reference(id).symbol)
                                    .is_some_and(|sym| {
                                        self.semantic
                                            .symbol_flags(sym)
                                            .contains(SymbolFlags::PARAMETER)
                                    });
                            break;
                        }
                        ExprData::StringLiteral(_)
                        | ExprData::NumericLiteral(_)
                        | ExprData::BigIntLiteral(_)
                        | ExprData::BooleanLiteral(_)
                        | ExprData::NullLiteral(_) => {
                            break;
                        }
                        ExprData::ThisExpression(_)
                        | ExprData::Super(_)
                        | ExprData::RegExpLiteral(_)
                        | ExprData::MetaProperty(_) => {
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::MemberExpression(member) => {
                            self.walk_member_expression::<false>(member);
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::CallExpression(call) => {
                            self.walk_call_expression(call);
                            if collect_inline
                                && matches!(
                                    ast.expr_data(call.callee(ast)),
                                    ExprData::Function(_)
                                        | ExprData::ArrowFunctionExpression(_)
                                        | ExprData::ParenthesizedExpression(_)
                                )
                            {
                                self.record_iife_init(call);
                            }
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::Function(func) => {
                            self.walk_function(func);
                            declarator_tag = DECL_TAG_FUNC_DECLARATOR;
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::ArrowFunctionExpression(arrow) => {
                            self.walk_arrow_function_expression(arrow);
                            declarator_tag = DECL_TAG_FUNC_DECLARATOR;
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::LogicalExpression(logical) => {
                            self.walk_logical_expression(logical);
                            declarator_tag = DECL_TAG_MAYBE_FUNC_DECLARATOR;
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::ConditionalExpression(cond) => {
                            self.walk_conditional_expression(cond);
                            declarator_tag = DECL_TAG_MAYBE_FUNC_DECLARATOR;
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::UnaryExpression(_) | ExprData::BinaryExpression(_) => {
                            self.walk_expr_complex(init_data);
                            maybe_primitive = check_typeof_var
                                && (collect_inline || self.is_const_value(init_expr));
                            break;
                        }
                        ExprData::TemplateLiteral(_) => {
                            self.walk_expr_other(init_data);
                            maybe_primitive = check_typeof_var && self.is_const_value(init_expr);
                            break;
                        }
                        _ => {
                            self.walk_expr_complex(init_data);
                            maybe_primitive = false;
                            break;
                        }
                    }
                }
            }
            let extent = Extent {
                start,
                end: self.order.end(),
            };
            if let Some(binding_id) = simple_binding {
                let symbol = self.semantic.symbol_of(binding_id);
                if check_typeof_var
                    && maybe_primitive
                    && let Some(symbol) = symbol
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
                self.declarations.record_declarator(
                    symbol,
                    binding_id,
                    entry,
                    declarator_tag,
                    ident_init,
                );
            }
        }
    }

    #[inline(never)]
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
            self.walk_expr(ast.get_node_in_sub_range(id));
        }
    }

    #[inline(always)]
    fn walk_expr_non_leaf(&mut self, data: ExprData) {
        match data {
            ExprData::CallExpression(call) => self.walk_call_expression(call),
            ExprData::MemberExpression(member) => self.walk_member_expression::<false>(member),
            _ => self.walk_expr_complex(data),
        }
    }

    #[inline(never)]
    fn walk_non_escaping_logical(&mut self, mut logical: LogicalExpression) {
        let ast = self.ast;
        if self.flag(SCAN_BRANCHES) {
            let start = self.order.tick();
            self.walk_non_escaping_expr(logical.left(ast));
            self.walk_non_escaping_expr(logical.right(ast));
            self.declarations.branches.push((logical.node_id(), start));
            return;
        }
        loop {
            self.walk_non_escaping_expr(logical.left(ast));
            let right = logical.right(ast);
            if let ExprData::LogicalExpression(next) = ast.expr_data(right) {
                logical = next;
            } else {
                self.walk_non_escaping_expr(right);
                return;
            }
        }
    }

    #[inline(never)]
    fn walk_non_escaping_conditional(&mut self, cond: ConditionalExpression) {
        let ast = self.ast;
        let scan_branches = self.flag(SCAN_BRANCHES);
        let start = if scan_branches { self.order.tick() } else { 0 };
        self.walk_non_escaping_expr(cond.test(ast));
        self.walk_non_escaping_expr(cond.consequent(ast));
        self.walk_non_escaping_expr(cond.alternate(ast));
        if self.flag(SCAN_CONDITIONALS) {
            self.declarations.branches.push((cond.node_id(), start));
        }
    }

    /// Walks an expression whose value is only tested for truthiness, compared,
    /// coerced to a primitive, or discarded (e.g. `if (a.b && c.d)`, `!a.b`,
    /// `switch (a.b)`), so a member expression in value position cannot escape
    /// a global namespace object.
    fn walk_non_escaping_expr(&mut self, mut expr: Expr) {
        let ast = self.ast;
        loop {
            let data = ast.expr_data(expr);
            if let ExprData::IdentifierReference(ident) = data {
                self.order.leaf(ident.node_id());
                return;
            }
            if is_fast_leaf_literal(data) {
                return;
            }
            if let ExprData::MemberExpression(member) = data {
                self.walk_member_expression::<true>(member);
                return;
            }
            if let ExprData::CallExpression(call) = data {
                self.walk_call_expression(call);
                return;
            }
            match data {
                ExprData::ParenthesizedExpression(paren) => {
                    expr = paren.expression(ast);
                }
                ExprData::UnaryExpression(unary)
                    if !matches!(
                        unary.operator(ast),
                        UnaryOperator::Delete | UnaryOperator::Typeof
                    ) =>
                {
                    expr = unary.argument(ast);
                }
                ExprData::LogicalExpression(logical) => {
                    self.walk_non_escaping_logical(logical);
                    return;
                }
                ExprData::ConditionalExpression(cond) => {
                    self.walk_non_escaping_conditional(cond);
                    return;
                }
                _ => {
                    self.walk_expr_complex(data);
                    return;
                }
            }
        }
    }

    #[inline(always)]
    fn walk_argument_with(&mut self, ast: &Ast<'_>, arg: Argument) {
        let expr = match ast.argument_data(arg) {
            ArgumentData::Expr(expr) => expr,
            ArgumentData::SpreadElement(spread) => spread.argument(ast),
        };
        let data = ast.expr_data(expr);
        if let ExprData::IdentifierReference(ident) = data {
            self.order.leaf(ident.node_id());
        } else if !is_fast_leaf_literal(data) {
            self.walk_expr_non_leaf(data);
        }
    }

    #[inline(never)]
    fn walk_arguments(&mut self, args: SubRange<Argument>) {
        let ast = self.ast;
        for id in args.iter() {
            self.walk_argument_with(ast, ast.get_node_in_sub_range(id));
        }
    }

    #[cold]
    #[inline(never)]
    fn record_global_member_write(&mut self, member: MemberExpression) {
        let ast = self.ast;
        match ast.property_key_data(member.property(ast)) {
            PropertyKeyData::IdentifierName(key) => {
                self.declarations.global_writes.push(key.name(ast).into());
            }
            PropertyKeyData::Expr(key) => self.record_global_key(key),
        }
    }

    #[cold]
    #[inline(never)]
    fn record_global_ident_member_write(&mut self, object: Expr, member: MemberExpression) {
        let ast = self.ast;
        let ExprData::IdentifierReference(ident) = ast.expr_data(object) else {
            return;
        };
        let name = ident.name(ast);
        if matches!(name.len(), 4 | 6 | 10)
            && matches!(
                ast.get_utf8(name),
                "globalThis" | "window" | "global" | "self"
            )
        {
            self.record_global_member_write(member);
        }
    }

    #[cold]
    #[inline(never)]
    fn may_be_global_object(&self, expr: Expr) -> bool {
        let ast = self.ast;
        match ast.expr_data(unwrap_parens(ast, expr)) {
            // A function called with the global object as its receiver can
            // assign the same property through `this`.
            ExprData::ThisExpression(_) => true,
            ExprData::IdentifierReference(ident) => {
                let name = ident.name(ast);
                matches!(name.len(), 4 | 6 | 10)
                    && self
                        .semantic
                        .reference_of(ident.node_id())
                        .is_some_and(|id| self.semantic.reference(id).symbol.is_none())
                    && matches!(
                        ast.get_utf8(name),
                        "globalThis" | "window" | "global" | "self"
                    )
            }
            _ => false,
        }
    }

    #[cold]
    #[inline(never)]
    fn record_global_key(&mut self, key: Expr) {
        let ast = self.ast;
        if let ExprData::StringLiteral(name) = ast.expr_data(unwrap_parens(ast, key)) {
            self.declarations.global_writes.push(name.value(ast));
        }
    }

    #[cold]
    #[inline(never)]
    fn record_global_setter(&mut self, member: MemberExpression, args: SubRange<Argument>) {
        let ast = self.ast;
        let ExprData::IdentifierReference(object) =
            ast.expr_data(unwrap_parens(ast, member.object(ast)))
        else {
            return;
        };
        let obj_name = object.name(ast);
        if !matches!(obj_name.len(), 6 | 7)
            || !self
                .semantic
                .reference_of(object.node_id())
                .is_some_and(|id| self.semantic.reference(id).symbol.is_none())
        {
            return;
        }
        let name = ast.get_utf8(obj_name);
        if !matches!(name, "Object" | "Reflect") {
            return;
        }
        if matches!(
            (name, crate::compress::calls::property_name(ast, member)),
            ("Object" | "Reflect", Some("defineProperty")) | ("Reflect", Some("set"))
        ) && let ArgumentData::Expr(receiver) = ast.argument_data(args.get_node(ast, 0).unwrap())
            && self.may_be_global_object(receiver)
            && let ArgumentData::Expr(key) = ast.argument_data(args.get_node(ast, 1).unwrap())
        {
            self.record_global_key(key);
        }
    }

    #[inline(never)]
    fn walk_member_call_with_args(&mut self, member: MemberExpression, args: SubRange<Argument>) {
        if args.len() == 1 {
            self.walk_member_expression::<true>(member);
            let ast = self.ast;
            let arg = ast.get_node_in_sub_range(args.first().unwrap());
            let expr = match ast.argument_data(arg) {
                ArgumentData::Expr(e) => e,
                ArgumentData::SpreadElement(spread) => spread.argument(ast),
            };
            self.walk_expr(expr);
        } else {
            if self.flag(SCAN_GLOBAL_WRITES) {
                let ast = self.ast;
                let maybe_setter = match ast.property_key_data(member.property(ast)) {
                    PropertyKeyData::IdentifierName(prop) => {
                        let prop_len = prop.name(ast).len();
                        if prop_len == 14 || prop_len == 3 {
                            match ast.expr_data(member.object(ast)) {
                                ExprData::IdentifierReference(obj) => {
                                    let obj_len = obj.name(ast).len();
                                    obj_len == 7 || (obj_len == 6 && prop_len == 14)
                                }
                                ExprData::ParenthesizedExpression(_) => true,
                                _ => false,
                            }
                        } else {
                            false
                        }
                    }
                    PropertyKeyData::Expr(_) => true,
                };
                if maybe_setter {
                    self.record_global_setter(member, args);
                }
            }
            self.walk_member_expression::<true>(member);
            self.walk_arguments(args);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_ident_call_noinline(
        &mut self,
        call: CallExpression,
        callee_id: NodeId,
        args: SubRange<Argument>,
    ) {
        self.record_noinline(call, callee_id);
        let ast = self.ast;
        if self.flag(SCAN_CALLEES) {
            let optional = call.optional(ast);
            self.declarations.callee_calls.push(CalleeCall::new(
                callee_id,
                call,
                args.len(),
                optional,
            ));
        }
        self.walk_call_args_tail(args);
    }

    #[cold]
    #[inline(never)]
    fn walk_ident_call_grow(&mut self, entry: CalleeCall, args: SubRange<Argument>) {
        self.declarations.callee_calls.push(entry);
        self.walk_call_args_tail(args);
    }

    #[inline(always)]
    fn walk_call_args_tail(&mut self, args: SubRange<Argument>) {
        let ast = self.ast;
        if args.len() == 1 {
            let arg = ast.get_node_in_sub_range(args.first().unwrap());
            let expr = match ast.argument_data(arg) {
                ArgumentData::Expr(e) => e,
                ArgumentData::SpreadElement(spread) => spread.argument(ast),
            };
            self.walk_expr(expr);
        } else if !args.is_empty() {
            self.walk_arguments(args);
        }
    }

    #[inline(never)]
    fn walk_ident_call(
        &mut self,
        call: CallExpression,
        callee_id: NodeId,
        args: SubRange<Argument>,
    ) {
        self.order.leaf_safe(callee_id);
        if self.flag(SCAN_NOINLINE) {
            self.walk_ident_call_noinline(call, callee_id, args);
            return;
        }
        let ast = self.ast;
        if self.flag(SCAN_CALLEES) {
            let optional = call.optional(ast);
            let entry = CalleeCall::new(callee_id, call, args.len(), optional);
            let calls = &mut self.declarations.callee_calls;
            if calls.len() == calls.capacity() {
                self.walk_ident_call_grow(entry, args);
                return;
            }
            let len = calls.len();
            // SAFETY: `len < calls.capacity()`.
            unsafe {
                calls.as_mut_ptr().add(len).write(entry);
                calls.set_len(len + 1);
            }
        }
        self.walk_call_args_tail(args);
    }

    fn walk_call_expression(&mut self, call: CallExpression) {
        let ast = self.ast;
        let callee = call.callee(ast);
        let args = call.arguments(ast);
        match ast.expr_data(callee) {
            ExprData::IdentifierReference(ident) => {
                self.walk_ident_call(call, ident.node_id(), args);
            }
            ExprData::MemberExpression(member) => {
                if args.is_empty() {
                    self.walk_member_expression::<true>(member);
                } else {
                    self.walk_member_call_with_args(member, args);
                }
            }
            _ => {
                self.walk_other_call(call, callee, args);
            }
        }
    }

    #[inline(never)]
    fn walk_conditional_expression(&mut self, expr: ConditionalExpression) {
        let ast = self.ast;
        let scan_branches = self.flag(SCAN_BRANCHES);
        let start = if scan_branches { self.order.tick() } else { 0 };
        self.walk_non_escaping_expr(expr.test(ast));
        self.walk_expr(expr.consequent(ast));
        self.walk_expr(expr.alternate(ast));
        if self.flag(SCAN_CONDITIONALS) {
            self.declarations.branches.push((expr.node_id(), start));
        }
    }

    #[inline(never)]
    fn walk_logical_expression(&mut self, expr: LogicalExpression) {
        let ast = self.ast;
        let is_and = expr.operator(ast) == LogicalOperator::And;
        if self.flag(SCAN_BRANCHES) {
            let start = self.order.tick();
            if is_and {
                self.walk_non_escaping_expr(expr.left(ast));
            } else {
                self.walk_expr(expr.left(ast));
            }
            self.walk_expr(expr.right(ast));
            self.declarations.branches.push((expr.node_id(), start));
        } else {
            if is_and {
                self.walk_non_escaping_expr(expr.left(ast));
            } else {
                self.walk_expr(expr.left(ast));
            }
            self.walk_expr(expr.right(ast));
        }
    }

    /// Leaf-first entry point for expressions: handles `IdentifierReference`
    /// and literals without spilling registers, and tail-calls
    /// `MemberExpression`, `CallExpression`, `AssignmentExpression`, or
    /// `walk_expr_complex`.
    fn walk_expr(&mut self, expr: Expr) {
        let data = self.ast.expr_data(expr);
        if let ExprData::IdentifierReference(ident) = data {
            self.order.leaf(ident.node_id());
        } else if is_fast_leaf_literal(data) {
            // Leaf literal; nothing to walk.
        } else if let ExprData::MemberExpression(member) = data {
            self.walk_member_expression::<false>(member);
        } else if let ExprData::CallExpression(call) = data {
            self.walk_call_expression(call);
        } else if let ExprData::AssignmentExpression(assignment) = data {
            self.walk_assignment_inner(assignment, false);
        } else {
            self.walk_expr_complex(data);
        }
    }

    #[inline(never)]
    fn walk_delete_expression(&mut self, argument: Expr) {
        let ast = self.ast;
        self.walk_expr(argument);
        let argument = unwrap_parens(ast, argument);
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.deleted.insert(argument.node_id());
        }
        // `delete a?.b` deletes `a.b` when `a` is not nullish.
        let target = match ast.expr_data(argument) {
            ExprData::ChainExpression(chain) => unwrap_parens(ast, chain.expression(ast)),
            _ => argument,
        };
        if self.flag(SCAN_TRACK_GLOBALS)
            && let ExprData::MemberExpression(member) = ast.expr_data(target)
        {
            self.declarations
                .unmark_member_global(ast, &mut self.order, member);
            self.sync_member_len_mask();
        }
    }

    #[inline(never)]
    fn walk_update_expression(&mut self, update: UpdateExpression) {
        let ast = self.ast;
        let arg = update.argument(ast);
        match ast.simple_assignment_target_data(arg) {
            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                self.order.leaf(ident.node_id());
            }
            SimpleAssignmentTargetData::MemberExpression(member) => {
                self.walk_member_expression::<true>(member);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations
                        .unmark_member_global(ast, &mut self.order, member);
                    self.sync_member_len_mask();
                }
            }
            _ => self.walk_expr_fallback(arg.node_id()),
        }
    }

    #[inline(never)]
    fn walk_array_expression(&mut self, arr: ArrayExpression) {
        let ast = self.ast;
        for id in arr.elements(ast).iter() {
            if let Some(elem) = ast.get_node_in_sub_range(id) {
                self.walk_argument_with(ast, elem);
            }
        }
    }

    #[inline(never)]
    fn walk_object_expression(&mut self, obj: ObjectExpression) {
        let ast = self.ast;
        for id in obj.properties(ast).iter() {
            let prop = ast.get_node_in_sub_range(id);
            match ast.object_property_kind_data(prop) {
                ObjectPropertyKindData::ObjectProperty(prop) => {
                    if prop.computed(ast)
                        && let PropertyKeyData::Expr(key_expr) =
                            ast.property_key_data(prop.key(ast))
                    {
                        self.walk_expr(key_expr);
                    }
                    let val = prop.value(ast);
                    let val_data = ast.expr_data(val);
                    if let ExprData::IdentifierReference(ident) = val_data {
                        self.order.leaf(ident.node_id());
                    } else if !is_fast_leaf_literal(val_data) {
                        self.walk_expr_non_leaf(val_data);
                    }
                }
                ObjectPropertyKindData::SpreadElement(spread) => {
                    self.walk_expr(spread.argument(ast));
                }
            }
        }
    }

    #[inline(never)]
    fn walk_new_expression(&mut self, new_expr: NewExpression) {
        let ast = self.ast;
        let _ = self.walk_safe_global_expr(new_expr.callee(ast));
        let args = new_expr.arguments(ast);
        if !args.is_empty() {
            self.walk_arguments(args);
        }
    }

    #[inline(never)]
    fn walk_binary_expression(&mut self, mut binary: BinaryExpression) {
        let ast = self.ast;
        'outer: loop {
            let left_is_ident = self.walk_safe_global_expr(binary.left(ast));
            let mut right = binary.right(ast);
            let right_is_ident = loop {
                let right_data = ast.expr_data(right);
                if let ExprData::IdentifierReference(ident) = right_data {
                    self.order.leaf_safe(ident.node_id());
                    break true;
                }
                if is_fast_leaf_literal(right_data) {
                    break false;
                }
                if let ExprData::MemberExpression(member) = right_data {
                    self.walk_member_expression::<true>(member);
                    break false;
                }
                if let ExprData::ParenthesizedExpression(paren) = right_data {
                    right = paren.expression(ast);
                    continue;
                }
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
                if let ExprData::BinaryExpression(next_binary) = right_data {
                    binary = next_binary;
                    continue 'outer;
                }
                if let ExprData::CallExpression(call) = right_data {
                    self.walk_call_expression(call);
                } else {
                    self.walk_expr_complex(right_data);
                }
                return;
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
    }

    #[inline(never)]
    fn walk_typeof_expression(&mut self, argument: Expr) {
        let _ = self.walk_safe_global_expr(argument);
        if self.flag(SCAN_TYPEOFS)
            && let Some(enclosing_fn) = self.enclosing_fn
        {
            self.declarations.record_typeof_fn(enclosing_fn);
        }
    }

    #[inline(never)]
    fn walk_expr_complex(&mut self, mut data: ExprData) {
        let ast = self.ast;
        loop {
            let next_expr = match data {
                ExprData::BinaryExpression(binary) => {
                    self.walk_binary_expression(binary);
                    return;
                }
                ExprData::LogicalExpression(logical) => {
                    self.walk_logical_expression(logical);
                    return;
                }
                ExprData::UnaryExpression(unary) => {
                    let argument = unary.argument(ast);
                    match unary.operator(ast) {
                        UnaryOperator::Delete => {
                            self.walk_delete_expression(argument);
                            return;
                        }
                        UnaryOperator::Typeof => {
                            self.walk_typeof_expression(argument);
                            return;
                        }
                        _ => {
                            self.walk_non_escaping_expr(argument);
                            return;
                        }
                    }
                }
                ExprData::UpdateExpression(update) => {
                    self.walk_update_expression(update);
                    return;
                }
                ExprData::ConditionalExpression(cond) => {
                    self.walk_conditional_expression(cond);
                    return;
                }
                ExprData::ParenthesizedExpression(paren) => paren.expression(ast),
                ExprData::ChainExpression(chain) => chain.expression(ast),
                ExprData::ArrayExpression(arr) => {
                    self.walk_array_expression(arr);
                    return;
                }
                ExprData::ObjectExpression(obj) => {
                    self.walk_object_expression(obj);
                    return;
                }
                ExprData::NewExpression(new_expr) => {
                    self.walk_new_expression(new_expr);
                    return;
                }
                ExprData::SequenceExpression(seq) => {
                    self.walk_sequence_expression(seq);
                    return;
                }
                ExprData::MemberExpression(member) => {
                    self.walk_member_expression::<false>(member);
                    return;
                }
                ExprData::CallExpression(call) => {
                    self.walk_call_expression(call);
                    return;
                }
                ExprData::AssignmentExpression(assignment) => {
                    self.walk_assignment_inner(assignment, false);
                    return;
                }
                _ => {
                    self.walk_expr_other(data);
                    return;
                }
            };
            data = ast.expr_data(next_expr);
            if let ExprData::IdentifierReference(ident) = data {
                self.order.leaf(ident.node_id());
                return;
            }
            if is_fast_leaf_literal(data) {
                return;
            }
        }
    }

    #[inline(never)]
    fn walk_expr_other(&mut self, data: ExprData) {
        let ast = self.ast;
        match data {
            ExprData::MetaProperty(_) => {}
            ExprData::TemplateLiteral(tpl) => {
                for id in tpl.expressions(ast).iter() {
                    self.walk_expr(ast.get_node_in_sub_range(id));
                }
            }
            ExprData::TaggedTemplateExpression(tagged) => {
                self.walk_expr(tagged.tag(ast));
                for id in tagged.quasi(ast).expressions(ast).iter() {
                    self.walk_expr(ast.get_node_in_sub_range(id));
                }
            }
            ExprData::ArrowFunctionExpression(arrow) => {
                self.walk_arrow_function_expression(arrow);
            }
            ExprData::Function(func) => {
                self.walk_function(func);
            }
            ExprData::Class(class) => {
                self.walk_class(class);
            }
            ExprData::AwaitExpression(await_expr) => {
                self.walk_expr(await_expr.argument(ast));
            }
            ExprData::YieldExpression(yield_expr) => {
                if let Some(arg) = yield_expr.argument(ast) {
                    self.walk_expr(arg);
                }
            }
            ExprData::ImportExpression(imp) => {
                self.walk_expr(imp.source(ast));
                if let Some(options) = imp.options(ast) {
                    self.walk_expr(options);
                }
            }
            ExprData::PrivateIdentifier(_) => {
                if self.flag(SCAN_REDUCE_FUNCS) {
                    self.declarations.private_names.push(self.order.tick());
                }
            }
            ExprData::JsxElement(el) => el.visit_children_with(self),
            ExprData::JsxFragment(fr) => fr.visit_children_with(self),
            ExprData::TsAsExpression(node) => node.visit_children_with(self),
            ExprData::TsSatisfiesExpression(node) => node.visit_children_with(self),
            ExprData::TsTypeAssertion(node) => node.visit_children_with(self),
            ExprData::TsNonNullExpression(node) => node.visit_children_with(self),
            ExprData::TsInstantiationExpression(node) => node.visit_children_with(self),
            _ => {}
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
                    self.walk_member_expression::<true>(member);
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
                    self.walk_expr_fallback(node_id);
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
                    self.declarations.unmark_binding_pattern_member_global(
                        ast,
                        &mut self.order,
                        element,
                    );
                    self.sync_member_len_mask();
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
        self.walk_expr(right);
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(ast, &mut self.order, left);
            self.declarations
                .unmark_expr_member_global(ast, &mut self.order, right);
            self.sync_member_len_mask();
        }
    }

    #[inline]
    fn walk_binding_rest_element(&mut self, rest: BindingRestElement) {
        let ast = self.ast;
        let arg = rest.argument(ast);
        self.walk_binding_pattern_id(arg.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(ast, &mut self.order, arg);
            self.sync_member_len_mask();
        }
    }

    #[inline]
    fn walk_binding_property(&mut self, property: BindingProperty) {
        let ast = self.ast;
        let key = property.key(ast);
        let computed = property.computed(ast);
        if computed && let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
            self.walk_expr(expr);
        }
        let value = property.value(ast);
        self.walk_binding_pattern_id(value.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            if computed && let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
                self.declarations
                    .unmark_expr_member_global(ast, &mut self.order, expr);
            }
            self.declarations
                .unmark_binding_pattern_member_global(ast, &mut self.order, value);
            self.sync_member_len_mask();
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
        self.walk_stmt_no_jump(node);
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        self.walk_expr(node);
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
        self.walk_variable_declaration(declaration, false, None);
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
        track_global_writes: bool,
    ) -> (Self, TreeOrder) {
        let want_noinline = options.reduce_funcs || options.collapse_vars || options.inline;
        let want_pure = options.side_effects;
        let mut has_noinline = false;
        let mut has_pure = false;
        let comments = ast.comments();
        if (want_noinline || want_pure) && !comments.is_empty() {
            let source = ast.source();
            for comment in comments {
                if want_noinline && comment.is_noinline(source) {
                    has_noinline = true;
                } else if want_pure && comment.is_pure(source) {
                    has_pure = true;
                }
                if (!want_noinline || has_noinline) && (!want_pure || has_pure) {
                    break;
                }
            }
        }
        let node_count = ast.node_count();
        let mut declarations = Self::default();
        let symbol_count = semantic.symbol_count();
        if symbol_count > 0 {
            declarations.symbol_decls = vec![DECL_EMPTY; symbol_count];
        }
        let collect_write_only =
            options.unused && !options.keep_fn_names && !options.keep_class_names;
        let collect_writes = collect_write_only || (options.unused && options.collapse_vars);
        let collect_property_writes = options.unused && options.pristine_globals;
        let track_callees = options.reduce_funcs || options.inline || options.side_effects;
        if node_count >= 512 {
            if track_callees {
                declarations.callee_calls.reserve(node_count >> 4);
            }
            if options.conditionals && options.target >= 2020 {
                declarations.statement_lists.reserve(node_count >> 5);
            }
            if options.dead_code || (options.conditionals && options.target >= 2020) {
                declarations.branches.reserve(node_count >> 4);
            }
            if collect_writes {
                declarations.writes.reserve(node_count >> 6);
            }
            if options.reduce_vars && options.evaluate {
                declarations.eq_binaries.reserve(node_count >> 7);
            }
            if symbol_count > 0 {
                declarations.declarator_list.reserve(symbol_count >> 1);
                if options.reduce_vars {
                    declarations.ident_declarators.reserve(symbol_count >> 3);
                }
                declarations.function_list.reserve(symbol_count >> 2);
                declarations
                    .parameter_ends
                    .reserve((symbol_count >> 2) + (symbol_count >> 4));
                declarations.param_symbols.reserve(symbol_count >> 1);
            }
            declarations.top_level = IdSet::with_capacity(node_count);
            declarations.top_level_ifs = IdSet::with_capacity(node_count);
            declarations.joinable = IdSet::with_capacity(node_count);
        }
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
        if track_global_writes {
            flags |= SCAN_GLOBAL_WRITES;
        }
        if options.typeofs {
            flags |= SCAN_TYPEOFS;
        }
        if options.reduce_vars && options.evaluate {
            flags |= SCAN_EQ_BINARIES;
        }
        // Constant `var` bindings in blocks are inlined with `reduce_vars`.
        if options.reduce_vars {
            flags |= SCAN_VAR_BLOCKS | SCAN_REDUCE_VARS;
        }
        let mut scan = Scan {
            ast,
            semantic,
            order: TreeOrder::with_capacity(node_count),
            flags,
            member_len_mask: if track_globals { member_len_mask(0) } else { 0 },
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
        let mut declarations = scan.declarations;
        if track_callees && !declarations.callee_calls.is_empty() {
            declarations.callees = IdSet::with_capacity(node_count);
            for &entry in &declarations.callee_calls {
                if !entry.is_optional() {
                    declarations.callees.insert(entry.callee);
                }
            }
        }
        debug_assert!(declarations.private_names.is_sorted());
        // A key is recorded after the keys of the classes in it.
        crate::compress::sort_by_u32_key(&mut declarations.class_keys, |&(_, key)| key.start);
        crate::compress::sort_by_u32_key(&mut declarations.class_keys, |&(body, _)| body);
        debug_assert!(
            declarations
                .loops
                .windows(2)
                .all(|pair| pair[0].start < pair[1].start)
        );
        (declarations, scan.order)
    }
}
