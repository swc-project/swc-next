//! Single-pass AST walker that populates [`Declarations`] and [`TreeOrder`].

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayPattern, ArrowFunctionBodyData, ArrowFunctionExpression,
    AssignmentExpression, AssignmentOperator, AssignmentPattern, AssignmentTarget,
    AssignmentTargetData, Ast, BinaryOperator, BindingIdentifier, BindingPattern,
    BindingPatternData, BindingProperty, BindingRestElement, BlockStatement, CallExpression,
    CatchClause, Class, ClassBody, ClassElementData, ClassType, CommentKind, ConditionalExpression,
    Decl, DeclData, Decorator, ExportDefaultDeclarationKind, ExportDefaultDeclarationKindData,
    ExportSpecifier, Expr, ExprData, ForStatementInitData, ForStatementLeftData, FormalParameter,
    FormalParameterItemData, FormalParameterKind, FormalParameterPatternData, FormalParameters,
    Function, FunctionBody, FunctionType, IdentifierReference, ImportDeclarationSpecifierData,
    JsxIdentifier, LogicalExpression, LogicalOperator, MemberExpression, NodeId, NodeKind,
    NodeKindData, ObjectPropertyKindData, PrivateIdentifier, Program, PropertyKeyData,
    SequenceExpression, SimpleAssignmentTarget, SimpleAssignmentTargetData, SourceType,
    StaticBlock, Stmt, SubRange, SymbolId, TsMethodDefinition, UnaryOperator, VariableDeclaration,
    VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags, scope::ScopeFlags};

use super::declarations::{
    CalleeCall, DECL_EMPTY, DECL_TAG_DECLARATOR, DECL_TAG_FUNC_DECLARATOR,
    DECL_TAG_MAYBE_FUNC_DECLARATOR, Declarations, Declarator, GlobalWrite, StatementListInfo,
    Write,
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
const SCAN_GLOBAL_OBJECT_WRITES: u32 = 1 << 19;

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
/// `Reflect`/`Promise`=7) and bit 9 covers `"prototype"` while `String` or
/// `Array` is unpatched.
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
    if missing & ((1 << 7) | (1 << 8)) != 0 {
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
    /// Whether `this` is the `this` of the program, outside non-arrow
    /// functions, class field initializers, and static blocks. In a script,
    /// it is the global object. It is also the global object in the function
    /// that `global_this_function` names.
    program_this: bool,
    /// The function expression that a call gives the global object as
    /// `this`, as in `(function () { this.a = b }).call(this)`.
    global_this_function: Option<NodeId>,
    /// Whether `this` is the `this` of a function that is neither strict
    /// nor a method, which is the global object of a script when code calls
    /// the function plainly, as in `function f() { this.a = b } f()`. Only
    /// the writes of static keys on such `this` count as writes to the
    /// global object. Other uses, as in `var self = this; self.a = b` or
    /// `g(this)`, do not count: constructors and plugins use `this` that
    /// way everywhere, and an escape of the global object would keep all
    /// globals.
    sloppy_this: bool,
    enclosing_fn: Option<NodeId>,
    order: TreeOrder,
    /// Assignments whose values are unused, pushed in reverse child order on
    /// entering the enclosing expression statement or sequence so each sits on
    /// top when its assignment exits.
    unused_assignments: Vec<NodeId>,
    /// Callees that `record_noinline` recorded, for `resolve_noinline`.
    noinline_callees: Vec<NodeId>,
    /// Bindings that can hold the global object of a script, as in
    /// `const root = globalThis` or `root = cond ? window : this`, for
    /// `resolve_global_aliases`. Another write can give such a binding
    /// another value, which only keeps more globals.
    global_aliases: Vec<SymbolId>,
    /// Bindings whose value goes to a target, as `(a, b)` in `const b = a`
    /// and `(root, root.a)` in `root.a = b`, for `resolve_global_aliases`.
    global_copies: Vec<(SymbolId, GlobalTarget)>,
    /// Bindings whose value goes where the scan does not follow it, as `a`
    /// in `f(a)` or `return a`, for `resolve_global_aliases`.
    global_escapes: IdSet<SymbolId>,
    declarations: Declarations,
}

/// Where a value that can be the global object goes.
#[derive(Clone, Copy)]
enum GlobalTarget {
    /// A binding, as `root` in `root = globalThis`.
    Binding(SymbolId),
    /// A property write to the value, as `globalThis.a` in
    /// `globalThis.a = b`.
    Write(GlobalWrite),
}

/// Whether a global of the name `name` is the global object, as `window`.
#[inline]
fn is_global_object_name(name: &str) -> bool {
    matches!(name, "globalThis" | "window" | "self" | "global")
}

#[inline]
fn unwrap_parens(ast: &Ast<'_>, mut expr: Expr) -> Expr {
    while let ExprData::ParenthesizedExpression(paren) = ast.expr_data(expr) {
        expr = paren.expression(ast);
    }
    expr
}

/// The value of `expr` without parentheses and the items of sequences
/// before the last, as `f` in `(0, f)`.
#[inline]
fn sequence_tail(ast: &Ast<'_>, expr: Expr) -> Expr {
    let mut expr = unwrap_parens(ast, expr);
    while let ExprData::SequenceExpression(seq) = ast.expr_data(expr) {
        let Some(last) = seq.expressions(ast).iter().next_back() else {
            break;
        };
        expr = unwrap_parens(ast, ast.get_node_in_sub_range(last));
    }
    expr
}

impl Scan<'_, '_> {
    #[inline]
    fn flag(&self, bit: u32) -> bool {
        self.flags & bit != 0
    }

    /// Records `callee`, the callee of a call annotated with
    /// `/*@__NOINLINE__*/`. `resolve_noinline` follows its aliases after the
    /// walk.
    #[cold]
    #[inline(never)]
    fn record_noinline(&mut self, callee: NodeId) {
        if self.declarations.noinline.insert(callee) {
            self.noinline_callees.push(callee);
        }
    }

    /// Records the values of the aliases that the callees of
    /// `record_noinline` read in `const g = f` or `let g; g = f`, so that no
    /// function moves into such a call through an alias. The value of a
    /// sequence is its last item, as in `const g = (a(), f)`, and each arm
    /// of a conditional or logical value can be the callee, as `f` and `h`
    /// in `const g = a ? f : h`. It runs after the walk, which has then
    /// passed all declarators and writes, also those after a call in a
    /// hoisted function.
    #[cold]
    #[inline(never)]
    fn resolve_noinline(&mut self) {
        let ast = self.ast;
        let mut pending = std::mem::take(&mut self.noinline_callees);
        let mut values = Vec::new();
        while let Some(callee) = pending.pop() {
            values.extend(self.alias_value(callee));
            while let Some(value) = values.pop() {
                match ast.expr_data(sequence_tail(ast, value)) {
                    ExprData::IdentifierReference(reference) => {
                        if self.declarations.noinline.insert(reference.node_id()) {
                            pending.push(reference.node_id());
                        }
                    }
                    ExprData::ConditionalExpression(conditional) => {
                        values.push(conditional.consequent(ast));
                        values.push(conditional.alternate(ast));
                    }
                    ExprData::LogicalExpression(logical) => {
                        values.push(logical.left(ast));
                        values.push(logical.right(ast));
                    }
                    _ => {}
                }
            }
        }
    }

    /// The value that `reference` reads through an alias: the initializer
    /// of `const g = f` or the value of the only write `g = f`.
    fn alias_value(&self, reference: NodeId) -> Option<Expr> {
        let ast = self.ast;
        let semantic = self.semantic;
        let symbol = semantic
            .reference(semantic.reference_of(reference)?)
            .symbol?;
        let binding = semantic
            .declaration(semantic.symbol(symbol).declaration)
            .node;
        let declarator = self.declarations.declarator(symbol, binding)?;
        match declarator.init {
            Some(init) => Some(init),
            None => {
                let mut writes = semantic
                    .uses(symbol)
                    .iter()
                    .map(|&id| semantic.reference(id))
                    .filter(|reference| reference.flags.is_write());
                let (Some(write), None) = (writes.next(), writes.next()) else {
                    return None;
                };
                if write.flags.is_read() {
                    return None;
                }
                let (_, write) = self
                    .declarations
                    .writes
                    .iter()
                    .find(|(node, _)| *node == write.node)?;
                Some(write.assignment.right(ast))
            }
        }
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
        } else if self.semantic.scope(scope).function_body.is_some() {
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

    #[inline]
    fn is_property_write_candidate(&self, receiver: NodeId) -> bool {
        let Some(id) = self.semantic.reference_of(receiver) else {
            return false;
        };
        self.semantic.reference(id).symbol.is_some_and(|symbol| {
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
        let mut iter = list.iter();
        let last_id = iter.next_back().unwrap();
        let mut non_final_jump = JUMP_NONE;
        for id in iter {
            let jump = self.walk_stmt(ast.get_node_in_sub_range(id));
            if jump > non_final_jump {
                non_final_jump = jump;
            }
        }
        let last_jump = self.walk_stmt(ast.get_node_in_sub_range(last_id));
        if NEED_ANY {
            (non_final_jump, non_final_jump.max(last_jump))
        } else {
            (non_final_jump, JUMP_NONE)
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
                let id = ident.node_id();
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
                return true;
            }
            if is_fast_leaf_literal(data) {
                return false;
            }
            if let ExprData::MemberExpression(member) = data {
                self.walk_member_expression(member, true);
                return false;
            }
            if let ExprData::ParenthesizedExpression(paren) = data {
                expr = paren.expression(ast);
                continue;
            }
            self.walk_expr_non_leaf(expr, data);
            return false;
        }
    }

    #[inline]
    fn walk_member_object(&mut self, mut object: Expr) {
        let ast = self.ast;
        loop {
            let data = ast.expr_data(object);
            if let ExprData::IdentifierReference(ident) = data {
                let id = ident.node_id();
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
                return;
            }
            if let ExprData::MemberExpression(inner_member) = data {
                self.walk_member_expression(inner_member, true);
                return;
            }
            if is_fast_leaf_literal(data) {
                return;
            }
            if let ExprData::ParenthesizedExpression(paren) = data {
                object = paren.expression(ast);
                continue;
            }
            self.walk_expr_non_leaf(object, data);
            return;
        }
    }

    fn walk_member_expression(&mut self, mut member: MemberExpression, mut is_member_object: bool) {
        let ast = self.ast;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        loop {
            let object = member.object(ast);
            let prop = member.property(ast);
            match ast.property_key_data(prop) {
                PropertyKeyData::IdentifierName(ident) => {
                    let mask = if is_member_object {
                        self.member_len_mask & (1 << 9)
                    } else {
                        self.member_len_mask
                    };
                    if mask != 0 {
                        let name = ident.name(ast);
                        let len = name.len();
                        if len <= 9 && (mask & (1u16 << len)) != 0 {
                            let bytes = ast.get_utf8(name).as_bytes();
                            let first = bytes[0];
                            if (len <= 7 && (b'A'..=b'W').contains(&first))
                                || (len == 9 && first == b'p')
                            {
                                self.record_member_global_bytes(bytes, object, !is_member_object);
                            }
                        }
                    }
                    let mut inner = object;
                    loop {
                        let data = ast.expr_data(inner);
                        if let ExprData::IdentifierReference(id_ref) = data {
                            let inner_id = id_ref.node_id();
                            self.order.leaf(inner_id);
                            if track_globals {
                                self.declarations.safe_global_reads.insert(inner_id);
                            }
                            return;
                        }
                        if let ExprData::MemberExpression(inner_member) = data {
                            member = inner_member;
                            is_member_object = true;
                            break;
                        }
                        if is_fast_leaf_literal(data) {
                            return;
                        }
                        if let ExprData::ParenthesizedExpression(paren) = data {
                            inner = paren.expression(ast);
                            continue;
                        }
                        self.walk_expr_non_leaf(inner, data);
                        return;
                    }
                }
                PropertyKeyData::Expr(prop_expr) => {
                    self.walk_computed_member_expression(object, prop_expr, is_member_object);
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
                let first = bytes[0];
                if (len <= 7 && (b'A'..=b'W').contains(&first)) || (len == 9 && first == b'p') {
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
            self.walk_expr_non_leaf(prop_expr, prop_data);
        }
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
                        let is_assign = assignment.operator(ast) == AssignmentOperator::Assign;
                        if is_assign && self.flag(SCAN_WRITES) {
                            self.declarations
                                .writes
                                .push((ref_id, Write { assignment, unused }));
                        }
                        let right_data = ast.expr_data(right);
                        if let ExprData::IdentifierReference(ident) = right_data {
                            self.order.leaf(ident.node_id());
                        } else if is_fast_leaf_literal(right_data) {
                            // Leaf literal; nothing to walk.
                        } else if let ExprData::MemberExpression(member) = right_data {
                            self.walk_member_expression(member, false);
                        } else if let ExprData::CallExpression(call) = right_data {
                            self.walk_call_expression(call);
                        } else {
                            self.walk_expr_complex(right);
                        }
                        if self.flag(SCAN_GLOBAL_OBJECT_WRITES)
                            && matches!(
                                assignment.operator(ast),
                                AssignmentOperator::Assign
                                    | AssignmentOperator::LogicalOrAssign
                                    | AssignmentOperator::LogicalAndAssign
                                    | AssignmentOperator::NullishAssign
                            )
                            && let Some(id) = self.semantic.reference_of(ref_id)
                            && let Some(symbol) = self.semantic.reference(id).symbol
                        {
                            self.record_global_value(GlobalTarget::Binding(symbol), right);
                        }
                    }
                    SimpleAssignmentTargetData::MemberExpression(member) => {
                        self.walk_member_expression(member, true);
                        self.finish_member_assignment(assignment, member, unused);
                        self.walk_expr(right);
                    }
                    _ => {
                        self.walk_binding_pattern_id(left.node_id());
                        self.walk_expr(right);
                    }
                }
            }
            _ => {
                self.walk_binding_pattern_id(left.node_id());
                self.walk_expr(right);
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
        let global_object_writes = self.flag(SCAN_GLOBAL_OBJECT_WRITES);
        if !check_prop_write && !track_globals && !global_object_writes {
            return;
        }
        let object = unwrap_parens(ast, member.object(ast));
        let object_id = object.node_id();
        let object_kind = ast.node_kind(object_id);
        if global_object_writes {
            self.record_global_object_write(member);
            // `a.b = globalThis` stores the global object where the scan
            // does not follow it.
            if matches!(
                assignment.operator(ast),
                AssignmentOperator::Assign
                    | AssignmentOperator::LogicalOrAssign
                    | AssignmentOperator::LogicalAndAssign
                    | AssignmentOperator::NullishAssign
            ) {
                self.record_global_escape(assignment.right(ast));
            }
        }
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
            self.sync_member_len_mask();
        }
    }

    /// Records a write to `member` such as `globalThis.a = b`, `window.a++`,
    /// `[self.a] = b`, or `this.a = b` at the top level or in a function
    /// that `sloppy_this` describes, which writes the global `var` or
    /// function `a` of a script. A write through a binding, as in
    /// `root.a = b`, waits for `resolve_global_aliases`, because the
    /// declaration of the binding can come later.
    #[inline]
    fn record_global_object_write(&mut self, member: MemberExpression) {
        let ast = self.ast;
        let object = member.object(ast);
        let write = GlobalWrite::Member(member);
        if self.sloppy_this
            && !self.program_this
            && let ExprData::ThisExpression(_) = ast.expr_data(unwrap_parens(ast, object))
        {
            if crate::compress::calls::property_name(ast, member).is_some() {
                self.declarations.global_object_writes.push(write);
            }
            return;
        }
        self.record_global_value(GlobalTarget::Write(write), object);
    }

    /// Whether `expr` is the global object of a script: `this` at the top
    /// level, `globalThis`, `window`, `self`, or `global` without a binding
    /// of that name, a property of the global object with one of these
    /// names, as in `window.window`, or the value of
    /// `Function("return this")()`.
    fn is_global_object(&self, expr: Expr) -> bool {
        let ast = self.ast;
        match ast.expr_data(expr) {
            ExprData::ThisExpression(_) => self.program_this,
            // A binding of that name is not the global object.
            ExprData::IdentifierReference(object) => {
                is_global_object_name(ast.get_utf8(object.name(ast))) && self.is_unbound(object)
            }
            ExprData::MemberExpression(member) => {
                crate::compress::calls::property_name(ast, member)
                    .is_some_and(is_global_object_name)
                    && self.is_global_object(unwrap_parens(ast, member.object(ast)))
            }
            // The body of a function that the global `Function` makes is not
            // strict, so its `this` is the global object, also through
            // `new Function("return this")()`.
            ExprData::CallExpression(call) => {
                let (callee, args) = match ast.expr_data(unwrap_parens(ast, call.callee(ast))) {
                    ExprData::CallExpression(call) => (call.callee(ast), call.arguments(ast)),
                    ExprData::NewExpression(new) => (new.callee(ast), new.arguments(ast)),
                    _ => return false,
                };
                let mut args = args.iter();
                if let (ExprData::IdentifierReference(callee), Some(arg), None) = (
                    ast.expr_data(unwrap_parens(ast, callee)),
                    args.next(),
                    args.next(),
                ) && let ArgumentData::Expr(arg) =
                    ast.argument_data(ast.get_node_in_sub_range(arg))
                    && let ExprData::StringLiteral(body) = ast.expr_data(arg)
                {
                    ast.get_utf8(callee.name(ast)) == "Function"
                        && ast.get_wtf8(body.value(ast)).as_str() == Some("return this")
                        && self.is_unbound(callee)
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// Whether `reference` names a global without a binding.
    #[inline]
    fn is_unbound(&self, reference: IdentifierReference) -> bool {
        self.semantic
            .reference_of(reference.node_id())
            .is_some_and(|id| self.semantic.reference(id).symbol.is_none())
    }

    /// Records that `value` goes to `target`, for `resolve_global_aliases`:
    /// the global object, as in `root = globalThis`, or the value of a
    /// binding, as in `const b = a` or `root.a = b`. Each arm of a
    /// conditional or logical expression can be the value, as in
    /// `typeof window < "u" ? window : this`, and `Object.assign` returns
    /// its first argument, as in `Object.assign(globalThis, b).a = c`.
    fn record_global_value(&mut self, target: GlobalTarget, value: Expr) {
        let ast = self.ast;
        let value = unwrap_parens(ast, value);
        match ast.expr_data(value) {
            ExprData::CallExpression(call) if let Some(object) = self.assign_target(call) => {
                self.record_global_value(target, object);
            }
            ExprData::ConditionalExpression(conditional) => {
                self.record_global_value(target, conditional.consequent(ast));
                self.record_global_value(target, conditional.alternate(ast));
            }
            ExprData::LogicalExpression(logical) => {
                self.record_global_value(target, logical.left(ast));
                self.record_global_value(target, logical.right(ast));
            }
            ExprData::IdentifierReference(reference)
                if let Some(id) = self.semantic.reference_of(reference.node_id())
                    && let Some(symbol) = self.semantic.reference(id).symbol =>
            {
                if let GlobalTarget::Write(GlobalWrite::Escape) = target {
                    self.global_escapes.insert(symbol);
                } else {
                    self.global_copies.push((symbol, target));
                }
            }
            _ if self.is_global_object(value) => match target {
                GlobalTarget::Binding(symbol) => self.global_aliases.push(symbol),
                GlobalTarget::Write(write) => self.declarations.global_object_writes.push(write),
            },
            _ => {}
        }
    }

    /// The first argument of `call` when it calls the global
    /// `Object.assign`, which returns that argument.
    fn assign_target(&self, call: CallExpression) -> Option<Expr> {
        let ast = self.ast;
        let ExprData::MemberExpression(member) =
            ast.expr_data(unwrap_parens(ast, call.callee(ast)))
        else {
            return None;
        };
        let ExprData::IdentifierReference(object) =
            ast.expr_data(unwrap_parens(ast, member.object(ast)))
        else {
            return None;
        };
        if crate::compress::calls::property_name(ast, member) != Some("assign")
            || ast.get_utf8(object.name(ast)) != "Object"
            || !self.is_unbound(object)
        {
            return None;
        }
        match ast.argument_data(ast.get_node_in_sub_range(call.arguments(ast).first()?)) {
            ArgumentData::Expr(target) => Some(target),
            ArgumentData::SpreadElement(_) => None,
        }
    }

    /// Records that `value` goes where the scan does not follow it, as the
    /// argument in `f(globalThis)`, the value in `{ root: this }`, or
    /// `return root`. When `value` can be the global object, code can write
    /// any of its properties.
    #[inline]
    fn record_global_escape(&mut self, value: Expr) {
        self.record_global_value(GlobalTarget::Write(GlobalWrite::Escape), value);
    }

    /// Records that the arguments of a call from `skip` on go to code that
    /// the scan does not follow, as in `f(globalThis)`. A spread argument
    /// is an iterable, which the global object is not.
    #[inline(never)]
    fn record_global_argument_escapes(&mut self, args: SubRange<Argument>, skip: usize) {
        let ast = self.ast;
        for id in args.iter().skip(skip) {
            if let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) {
                self.record_global_escape(arg);
            }
        }
    }

    /// Whether the call of `callee` gives `args` only to code outside the
    /// script, which can reach the global object itself and which
    /// `topLevel` assumes not to write the bindings of the script: the
    /// callee is, or is a property of, a global without a binding other
    /// than the global object, as `$` in `$(window)` and `console.log`, and
    /// no argument is a function of the script that the call can call
    /// with the others, as `install` in `setTimeout(install, 0, window)`.
    fn external_call(&self, callee: Expr, args: SubRange<Argument>) -> bool {
        let ast = self.ast;
        let mut root = unwrap_parens(ast, callee);
        loop {
            root = match ast.expr_data(root) {
                ExprData::MemberExpression(member) => unwrap_parens(ast, member.object(ast)),
                ExprData::CallExpression(call) => unwrap_parens(ast, call.callee(ast)),
                _ => break,
            };
        }
        let semantic = self.semantic;
        let ExprData::IdentifierReference(reference) = ast.expr_data(root) else {
            return false;
        };
        if self.is_global_object(root)
            || semantic
                .reference_of(reference.node_id())
                .is_none_or(|id| semantic.reference(id).symbol.is_some())
        {
            return false;
        }
        !args.iter().any(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            let arg = unwrap_parens(ast, arg);
            match ast.expr_data(arg) {
                ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => true,
                ExprData::IdentifierReference(reference) => semantic
                    .reference_of(reference.node_id())
                    .and_then(|id| semantic.reference(id).symbol)
                    .is_some_and(|symbol| {
                        semantic
                            .symbol(symbol)
                            .flags
                            .contains(SymbolFlags::FUNCTION)
                    }),
                _ => false,
            }
        })
    }

    /// Records that each parameter of the immediately called function
    /// `callee` gets its argument, as `root` in
    /// `(function (root) { root.a = b })(this)`, which writes the global `a`.
    /// An argument that no simple parameter gets escapes, as through
    /// `arguments` or a rest parameter.
    #[inline(never)]
    fn record_global_arguments(&mut self, params: FormalParameters, args: SubRange<Argument>) {
        let ast = self.ast;
        let mut params = Some(params.items(ast).iter());
        for id in args.iter() {
            let arg = match ast.argument_data(ast.get_node_in_sub_range(id)) {
                ArgumentData::Expr(arg) => arg,
                // A spread can pass any number of arguments.
                ArgumentData::SpreadElement(_) => {
                    params = None;
                    continue;
                }
            };
            let symbol = params.as_mut().and_then(Iterator::next).and_then(|param| {
                let FormalParameterItemData::FormalParameter(param) =
                    ast.formal_parameter_item_data(ast.get_node_in_sub_range(param))
                else {
                    return None;
                };
                let FormalParameterPatternData::BindingIdentifier(binding) =
                    ast.formal_parameter_pattern_data(param.pattern(ast))
                else {
                    return None;
                };
                self.semantic.symbol_of(binding.node_id())
            });
            match symbol {
                Some(symbol) => self.record_global_value(GlobalTarget::Binding(symbol), arg),
                None => self.record_global_escape(arg),
            }
        }
    }

    /// Records the writes whose object can be the global object through
    /// bindings, as `root.a` in `const root = globalThis; root.a = b` or
    /// `b.c` in `const a = globalThis, b = a; b.c = d`. It runs after the
    /// walk, which has then passed all declarators and writes.
    #[cold]
    #[inline(never)]
    fn resolve_global_aliases(&mut self) {
        // Sorted by source, the copies of each alias are one run.
        let mut copies = std::mem::take(&mut self.global_copies);
        copies.sort_unstable_by_key(|&(symbol, _)| symbol);
        let mut pending = std::mem::take(&mut self.global_aliases);
        let mut seen = IdSet::<SymbolId>::with_capacity(self.semantic.iter_symbols().len());
        pending.retain(|&alias| seen.insert(alias));
        while let Some(alias) = pending.pop() {
            if self.global_escapes.contains(alias) {
                self.declarations
                    .global_object_writes
                    .push(GlobalWrite::Escape);
            }
            let start = copies.partition_point(|&(symbol, _)| symbol < alias);
            for &(symbol, target) in &copies[start..] {
                if symbol != alias {
                    break;
                }
                match target {
                    GlobalTarget::Binding(symbol) => {
                        if seen.insert(symbol) {
                            pending.push(symbol);
                        }
                    }
                    GlobalTarget::Write(write) => {
                        self.declarations.global_object_writes.push(write);
                    }
                }
            }
        }
    }

    #[inline(never)]
    fn walk_other_call(&mut self, call: CallExpression, callee: Expr, args: SubRange<Argument>) {
        let ast = self.ast;
        self.walk_expr(callee);
        if !args.is_empty() {
            self.walk_arguments(args);
        }
        let node = call.node_id();
        let callee = unwrap_parens(ast, callee);
        let callee_id = callee.node_id();
        if self.flag(SCAN_GLOBAL_OBJECT_WRITES) && !args.is_empty() {
            match ast.expr_data(callee) {
                ExprData::Function(function) => {
                    self.record_global_arguments(function.params(ast), args)
                }
                ExprData::ArrowFunctionExpression(arrow) => {
                    self.record_global_arguments(arrow.params(ast), args)
                }
                _ if self.external_call(callee, args) => {}
                _ => self.record_global_argument_escapes(args, 0),
            }
        }
        match ast.node_kind(callee_id) {
            NodeKind::IdentifierReference => {
                if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                    self.record_noinline(callee_id);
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
            NodeKind::SequenceExpression if self.flag(SCAN_CALLEES | SCAN_NOINLINE) => {
                let tail = sequence_tail(ast, callee);
                let tail_id = tail.node_id();
                if ast.node_kind(tail_id) == NodeKind::IdentifierReference {
                    // An annotation of `(0, f)()` applies to `f`.
                    if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                        self.record_noinline(tail_id);
                    }
                    if self.flag(SCAN_CALLEES) && !call.optional(ast) {
                        self.declarations
                            .sequence_callee_calls
                            .push(CalleeCall::new(tail_id, call, args.len(), false));
                    }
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
            let _ = self.walk_stmt(ast.get_node_in_sub_range(id));
        }
        self.top_level_state = saved;
        self.order.finish(program.node_id(), start);
    }

    /// Zero-frame tail-call dispatcher for statements: avoids pushing callee-saved
    /// registers before delegating to the concrete statement handler.
    fn walk_stmt(&mut self, stmt: Stmt) -> u8 {
        match self.ast.kind_data(stmt.node_id()) {
            NodeKindData::ExpressionStatement(statement) => {
                self.walk_expression_statement(statement)
            }
            NodeKindData::VariableDeclaration(decl) => self.walk_variable_declaration(decl, false),
            NodeKindData::BlockStatement(block) => self.walk_block_statement(block),
            NodeKindData::IfStatement(statement) => self.walk_if_statement(statement),
            NodeKindData::ReturnStatement(statement) => self.walk_return_statement(statement),
            NodeKindData::Function(function) => self.walk_function(function),
            NodeKindData::BreakStatement(_) | NodeKindData::ContinueStatement(_) => JUMP_ALWAYS,
            NodeKindData::EmptyStatement(_) => JUMP_NONE,
            _ => self.walk_stmt_other(stmt),
        }
    }

    #[inline(never)]
    fn walk_expression_statement(
        &mut self,
        statement: swc_next_ecma_ast::ExpressionStatement,
    ) -> u8 {
        let ast = self.ast;
        let expr = statement.expression(ast);
        if !self.flag(SCAN_PURE) {
            match ast.expr_data(expr) {
                ExprData::AssignmentExpression(assignment) => {
                    self.walk_assignment_inner(assignment, true);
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
                        self.walk_member_expression(member, true);
                    } else if !is_fast_leaf_literal(data) {
                        self.walk_expr_non_leaf(expr, data);
                    }
                }
            }
        } else {
            match ast.expr_data(expr) {
                ExprData::AssignmentExpression(assignment) => {
                    self.walk_assignment_inner(assignment, true);
                    return JUMP_NONE;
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
                        self.walk_member_expression(member, true);
                    } else if !is_fast_leaf_literal(data) {
                        self.walk_expr_non_leaf(expr, data);
                    }
                }
            }
            self.declarations.unused_calls(ast, expr);
        }
        JUMP_NONE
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
    fn walk_return_statement(&mut self, statement: swc_next_ecma_ast::ReturnStatement) -> u8 {
        let ast = self.ast;
        if let Some(argument) = statement.argument(ast) {
            let data = ast.expr_data(argument);
            if let ExprData::IdentifierReference(ident) = data {
                self.order.leaf(ident.node_id());
            } else if is_fast_leaf_literal(data) {
                // Leaf literal; nothing to walk.
            } else if let ExprData::MemberExpression(member) = data {
                self.walk_member_expression(member, false);
            } else if let ExprData::CallExpression(call) = data {
                self.walk_call_expression(call);
            } else {
                self.walk_expr_complex(argument);
            }
            if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
                self.record_global_escape(argument);
            }
        }
        JUMP_ALWAYS
    }

    #[inline(never)]
    fn walk_stmt_other(&mut self, stmt: Stmt) -> u8 {
        let ast = self.ast;
        match ast.kind_data(stmt.node_id()) {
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
                    match ast.for_statement_init_data(init) {
                        ForStatementInitData::VariableDeclaration(decl) => {
                            self.walk_variable_declaration(decl, true);
                        }
                        ForStatementInitData::Expr(expr) => {
                            self.walk_expr(expr);
                        }
                    }
                }
                if let Some(test) = statement.test(ast) {
                    self.walk_non_escaping_expr(test);
                }
                if let Some(update) = statement.update(ast) {
                    self.walk_expr(update);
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
                self.walk_for_left(statement.left(ast));
                self.walk_expr(statement.right(ast));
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
                self.walk_for_left(statement.left(ast));
                self.walk_expr(statement.right(ast));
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
                self.walk_non_escaping_expr(statement.test(ast));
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
                self.walk_non_escaping_expr(statement.test(ast));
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
                self.walk_expr(statement.argument(ast));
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
                self.walk_expr(statement.object(ast));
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
                match ast.export_default_declaration_kind_data(inner) {
                    ExportDefaultDeclarationKindData::Function(function) => {
                        let _ = self.walk_function(function);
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
            NodeKindData::DebuggerStatement(_)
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
    fn walk_for_left(&mut self, left: swc_next_ecma_ast::ForStatementLeft) {
        let ast = self.ast;
        match ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(decl, true);
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                match ast.assignment_target_data(target) {
                    AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                        match ast.simple_assignment_target_data(simple) {
                            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                                self.order.leaf(ident.node_id());
                            }
                            SimpleAssignmentTargetData::MemberExpression(member) => {
                                self.walk_member_expression(member, true);
                                if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
                                    self.record_global_object_write(member);
                                }
                                if self.flag(SCAN_TRACK_GLOBALS) {
                                    self.declarations.unmark_member_global(ast, member);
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
                let _ = self.walk_variable_declaration(decl, false);
            }
            DeclData::Function(function) => {
                let _ = self.walk_function(function);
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
        let (non_final_jump, _) = self.walk_stmt_list::<false>(stmts);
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
        if self.flag(SCAN_VAR_BLOCKS) && self.top_level_state != TopLevelState::TopLevel {
            for id in body.iter() {
                if let NodeKindData::VariableDeclaration(declaration) =
                    ast.kind_data(ast.get_node_in_sub_range(id).node_id())
                    && declaration.kind(ast) == VariableKind::Var
                {
                    self.declarations
                        .var_blocks
                        .insert(declaration.node_id(), block.node_id());
                }
            }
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
        let binding = match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(ident) => {
                self.order.leaf(ident.node_id());
                Some(ident)
            }
            _ => {
                complex = true;
                self.walk_binding_pattern_id(pattern.node_id());
                None
            }
        };
        if let Some(initializer) = parameter.initializer(ast) {
            complex = true;
            self.walk_expr(initializer);
            // A call that passes no argument gives the parameter its
            // default, as `root` in `((root = globalThis) => {})()`.
            if self.flag(SCAN_GLOBAL_OBJECT_WRITES)
                && let Some(binding) = binding
                && let Some(symbol) = self.semantic.symbol_of(binding.node_id())
            {
                self.record_global_value(GlobalTarget::Binding(symbol), initializer);
            }
        }
        complex
    }

    fn walk_function(&mut self, function: Function) -> u8 {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        let saved_fn = self.enclosing_fn;
        let saved_this = self.program_this;
        let saved_sloppy_this = self.sloppy_this;
        self.top_level_state = TopLevelState::None;
        self.program_this = self.global_this_function == Some(function.node_id());
        let params = function.params(ast);
        // A method has unique formal parameters.
        let semantic = self.semantic;
        self.sloppy_this = self.flag(SCAN_GLOBAL_OBJECT_WRITES)
            && params.kind(ast) == FormalParameterKind::FormalParameters
            && semantic
                .scope_of(function.node_id())
                .is_some_and(|scope| !semantic.scope(scope).flags.contains(ScopeFlags::STRICT));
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
        self.program_this = saved_this;
        self.sloppy_this = saved_sloppy_this;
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
                            if let NodeKindData::ReturnStatement(ret) =
                                ast.kind_data(stmts.get_node(ast, 0).unwrap().node_id())
                            {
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
        JUMP_NONE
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
                if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
                    self.record_global_escape(expr);
                }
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
                            self.walk_expr(expr);
                        }
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key.node_id()) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    let _ = self.walk_function(method.value(ast));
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
                            self.walk_expr(expr);
                        }
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key.node_id()) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    if let Some(value) = prop.value(ast) {
                        let saved_this = (self.program_this, self.sloppy_this);
                        (self.program_this, self.sloppy_this) = (false, false);
                        self.walk_expr(value);
                        (self.program_this, self.sloppy_this) = saved_this;
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    let saved_this = (self.program_this, self.sloppy_this);
                    (self.program_this, self.sloppy_this) = (false, false);
                    self.walk_static_block(block);
                    (self.program_this, self.sloppy_this) = saved_this;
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
        self.walk_expr(decorator.expression(self.ast));
        self.order.finish(decorator.node_id(), start);
    }

    #[inline(never)]
    fn walk_variable_declaration(
        &mut self,
        declaration: VariableDeclaration,
        in_loop_head: bool,
    ) -> u8 {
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
            if let Some(mut init_expr) = init {
                loop {
                    match ast.expr_data(init_expr) {
                        ExprData::ParenthesizedExpression(paren) => {
                            init_expr = paren.expression(ast);
                        }
                        ExprData::IdentifierReference(ident) => {
                            let init_id = ident.node_id();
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
                                            .symbol(sym)
                                            .flags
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
                            self.walk_member_expression(member, false);
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::CallExpression(call) => {
                            self.walk_call_expression(call);
                            if collect_inline {
                                let callee = unwrap_parens(ast, call.callee(ast));
                                if matches!(
                                    ast.expr_data(callee),
                                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                                ) {
                                    self.declarations.iife_inits.push(call);
                                }
                            }
                            maybe_primitive = false;
                            break;
                        }
                        ExprData::Function(func) => {
                            let _ = self.walk_function(func);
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
                            self.walk_expr_complex(init_expr);
                            maybe_primitive = check_typeof_var
                                && (collect_inline || Value::of(ast, init_expr).is_some());
                            break;
                        }
                        ExprData::TemplateLiteral(_) => {
                            self.walk_expr_other(init_expr);
                            maybe_primitive =
                                check_typeof_var && Value::of(ast, init_expr).is_some();
                            break;
                        }
                        _ => {
                            self.walk_expr_complex(init_expr);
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
                if self.flag(SCAN_GLOBAL_OBJECT_WRITES)
                    && let Some(symbol) = symbol
                    && let Some(init) = init
                {
                    self.record_global_value(GlobalTarget::Binding(symbol), init);
                }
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
                self.declarations
                    .record_declarator(symbol, binding_id, entry, declarator_tag);
            }
        }
        JUMP_NONE
    }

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
    fn walk_expr_non_leaf(&mut self, expr: Expr, data: ExprData) {
        match data {
            ExprData::CallExpression(call) => self.walk_call_expression(call),
            ExprData::MemberExpression(member) => self.walk_member_expression(member, false),
            _ => self.walk_expr_complex(expr),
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
                self.walk_member_expression(member, true);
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
                ExprData::LogicalExpression(logical) => {
                    if self.flag(SCAN_BRANCHES) {
                        let start = self.order.tick();
                        self.walk_non_escaping_expr(logical.left(ast));
                        self.walk_non_escaping_expr(logical.right(ast));
                        self.declarations.branches.push((logical.node_id(), start));
                        return;
                    }
                    self.walk_non_escaping_expr(logical.left(ast));
                    expr = logical.right(ast);
                }
                ExprData::UnaryExpression(unary)
                    if !matches!(
                        unary.operator(ast),
                        UnaryOperator::Delete | UnaryOperator::Typeof
                    ) =>
                {
                    expr = unary.argument(ast);
                }
                ExprData::ConditionalExpression(cond) => {
                    let scan_branches = self.flag(SCAN_BRANCHES);
                    let start = if scan_branches { self.order.tick() } else { 0 };
                    self.walk_non_escaping_expr(cond.test(ast));
                    self.walk_non_escaping_expr(cond.consequent(ast));
                    self.walk_non_escaping_expr(cond.alternate(ast));
                    if self.flag(SCAN_CONDITIONALS) {
                        self.declarations.branches.push((cond.node_id(), start));
                    }
                    return;
                }
                _ => {
                    self.walk_expr_complex(expr);
                    return;
                }
            }
        }
    }

    #[inline(always)]
    fn walk_argument(&mut self, arg: Argument) {
        let ast = self.ast;
        let expr = match ast.argument_data(arg) {
            ArgumentData::Expr(expr) => expr,
            ArgumentData::SpreadElement(spread) => spread.argument(ast),
        };
        let data = ast.expr_data(expr);
        if let ExprData::IdentifierReference(ident) = data {
            self.order.leaf(ident.node_id());
        } else if !is_fast_leaf_literal(data) {
            self.walk_expr_non_leaf(expr, data);
        }
    }

    #[inline(never)]
    fn walk_arguments(&mut self, args: SubRange<Argument>) {
        let ast = self.ast;
        for id in args.iter() {
            self.walk_argument(ast.get_node_in_sub_range(id));
        }
    }

    #[inline(never)]
    fn walk_member_call_with_args(&mut self, member: MemberExpression, args: SubRange<Argument>) {
        if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
            self.record_global_member_call(member, args);
        }
        self.walk_member_expression(member, true);
        if args.len() == 1 {
            let ast = self.ast;
            let arg = ast.get_node_in_sub_range(args.first().unwrap());
            let expr = match ast.argument_data(arg) {
                ArgumentData::Expr(e) => e,
                ArgumentData::SpreadElement(spread) => spread.argument(ast),
            };
            self.walk_expr(expr);
        } else {
            self.walk_arguments(args);
        }
    }

    /// Records what the call of `member` with `args` does with the global
    /// object of a script. The global object stays known as `this` of a
    /// function expression, as in `(function () { this.a = b }).call(this)`,
    /// and in the arguments of the methods of the global `Object` and
    /// `Reflect`, which only read their arguments or define the properties
    /// that `record_global_define` records, except the value and receiver of
    /// `Reflect.set`. Other arguments escape.
    #[inline(never)]
    fn record_global_member_call(&mut self, member: MemberExpression, args: SubRange<Argument>) {
        if self.record_global_this_call(member, args) {
            self.record_global_argument_escapes(args, 1);
            return;
        }
        let ast = self.ast;
        if let (Some(method), ExprData::IdentifierReference(object)) = (
            crate::compress::calls::property_name(ast, member),
            ast.expr_data(unwrap_parens(ast, member.object(ast))),
        ) && let object_name @ ("Object" | "Reflect") = ast.get_utf8(object.name(ast))
            && self
                .semantic
                .reference_of(object.node_id())
                .is_some_and(|id| self.semantic.reference(id).symbol.is_none())
        {
            // `Reflect.apply` and `Reflect.construct` give their arguments
            // to a function.
            if !matches!(method, "apply" | "construct") {
                // Each call that defines a property has two arguments or more.
                if args.len() > 1 {
                    self.record_global_define(object_name, method, args);
                }
                // `Reflect.set(a, "b", globalThis)` stores its value on `a`,
                // and `Reflect.set(a, "b", c, globalThis)` can write `b` of
                // its receiver.
                if object_name == "Reflect" && method == "set" {
                    self.record_global_argument_escapes(args, 2);
                }
                return;
            }
        }
        if !self.external_call(Expr::MemberExpression(member), args) {
            self.record_global_argument_escapes(args, 0);
        }
    }

    /// Records the function expression that a call such as
    /// `(function () { this.a = b }).call(this)` or `.apply(globalThis, c)`
    /// gives the global object as `this`, before the walk enters it, and
    /// returns whether it records one.
    #[inline(never)]
    fn record_global_this_call(
        &mut self,
        member: MemberExpression,
        args: SubRange<Argument>,
    ) -> bool {
        let ast = self.ast;
        if let ExprData::Function(function) = ast.expr_data(unwrap_parens(ast, member.object(ast)))
            && matches!(
                crate::compress::calls::property_name(ast, member),
                Some("call" | "apply")
            )
            && let ArgumentData::Expr(receiver) =
                ast.argument_data(ast.get_node_in_sub_range(args.first().unwrap()))
            && self.is_global_object(unwrap_parens(ast, receiver))
        {
            self.global_this_function = Some(function.node_id());
            return true;
        }
        false
    }

    /// Records the properties that the call of `method` of the global
    /// `Object` or `Reflect` defines on its first argument, which can be the
    /// global object of a script: `a` in `Object.assign(globalThis, { a })`,
    /// `Object.defineProperty(globalThis, "a", b)`,
    /// `Object.defineProperties(globalThis, { a: b })`, or
    /// `Reflect.set(globalThis, "a", b)`. The method name can
    /// be a string, as in `Object["assign"]`.
    #[inline(never)]
    fn record_global_define(&mut self, object: &str, method: &str, args: SubRange<Argument>) {
        let ast = self.ast;
        let valid = match object {
            "Object" => matches!(method, "assign" | "defineProperty" | "defineProperties"),
            _ => matches!(method, "defineProperty" | "set"),
        };
        if !valid {
            return;
        }
        let mut args = args
            .iter()
            .map(|id| ast.argument_data(ast.get_node_in_sub_range(id)));
        let Some(ArgumentData::Expr(target)) = args.next() else {
            return;
        };
        // `defineProperty` and `set` write the key that their second
        // argument names.
        let key = matches!(method, "defineProperty" | "set");
        // `Object.assign` copies the keys of each source.
        let sources = if method == "assign" { usize::MAX } else { 1 };
        for arg in args.take(sources) {
            let arg = match arg {
                ArgumentData::Expr(arg) => arg,
                ArgumentData::SpreadElement(spread) => spread.argument(ast),
            };
            let write = if key {
                GlobalWrite::Key(arg)
            } else {
                GlobalWrite::Keys(arg)
            };
            self.record_global_value(GlobalTarget::Write(write), target);
        }
    }

    #[inline(always)]
    fn record_ident_call(&mut self, call: CallExpression, callee_id: NodeId, arg_len: usize) {
        let ast = self.ast;
        if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(call.node_id())) {
            self.record_noinline(callee_id);
        }
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations.safe_global_reads.insert(callee_id);
        }
        if self.flag(SCAN_CALLEES) {
            let optional = call.optional(ast);
            if !optional {
                self.declarations.callees.insert(callee_id);
            }
            self.declarations
                .callee_calls
                .push(CalleeCall::new(callee_id, call, arg_len, optional));
        }
    }

    fn walk_call_expression(&mut self, call: CallExpression) {
        let ast = self.ast;
        let callee = call.callee(ast);
        let args = call.arguments(ast);
        match ast.expr_data(callee) {
            ExprData::IdentifierReference(ident) => {
                let callee_id = ident.node_id();
                self.order.leaf(callee_id);
                self.record_ident_call(call, callee_id, args.len());
                if self.flag(SCAN_GLOBAL_OBJECT_WRITES)
                    && !args.is_empty()
                    && !self.external_call(callee, args)
                {
                    self.record_global_argument_escapes(args, 0);
                }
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
            ExprData::MemberExpression(member) => {
                if args.is_empty() {
                    self.walk_member_expression(member, true);
                } else {
                    self.walk_member_call_with_args(member, args);
                }
            }
            _ => {
                self.walk_other_call(call, callee, args);
            }
        }
    }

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
            self.walk_member_expression(member, false);
        } else if let ExprData::CallExpression(call) = data {
            self.walk_call_expression(call);
        } else if let ExprData::AssignmentExpression(assignment) = data {
            self.walk_assignment_inner(assignment, false);
        } else {
            self.walk_expr_complex(expr);
        }
    }

    #[inline(never)]
    fn walk_expr_complex(&mut self, mut expr: Expr) {
        let ast = self.ast;
        let mut data = ast.expr_data(expr);
        loop {
            match data {
                ExprData::MemberExpression(member) => {
                    self.walk_member_expression(member, false);
                    return;
                }
                ExprData::CallExpression(call) => {
                    self.walk_call_expression(call);
                    return;
                }
                ExprData::BinaryExpression(binary) => {
                    let left_is_ident = self.walk_safe_global_expr(binary.left(ast));
                    let mut right = binary.right(ast);
                    let right_is_ident = loop {
                        let right_data = ast.expr_data(right);
                        if let ExprData::IdentifierReference(ident) = right_data {
                            let right_id = ident.node_id();
                            self.order.leaf(right_id);
                            if self.flag(SCAN_TRACK_GLOBALS) {
                                self.declarations.safe_global_reads.insert(right_id);
                            }
                            break true;
                        }
                        if is_fast_leaf_literal(right_data) {
                            break false;
                        }
                        if let ExprData::MemberExpression(member) = right_data {
                            self.walk_member_expression(member, true);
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
                        expr = right;
                        data = right_data;
                        break false;
                    };
                    if expr.node_id() == right.node_id() {
                        continue;
                    }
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
                ExprData::LogicalExpression(logical) => {
                    let is_and = logical.operator(ast) == LogicalOperator::And;
                    if self.flag(SCAN_BRANCHES) {
                        let start = self.order.tick();
                        if is_and {
                            self.walk_non_escaping_expr(logical.left(ast));
                        } else {
                            self.walk_expr(logical.left(ast));
                        }
                        self.walk_expr(logical.right(ast));
                        self.declarations.branches.push((logical.node_id(), start));
                        return;
                    }
                    if is_and {
                        self.walk_non_escaping_expr(logical.left(ast));
                    } else {
                        self.walk_expr(logical.left(ast));
                    }
                    expr = logical.right(ast);
                }
                ExprData::AssignmentExpression(assignment) => {
                    self.walk_assignment_inner(assignment, false);
                    return;
                }
                ExprData::UnaryExpression(unary) => {
                    let argument = unary.argument(ast);
                    match unary.operator(ast) {
                        UnaryOperator::Delete => {
                            self.walk_expr(argument);
                            let argument = unwrap_parens(ast, argument);
                            if self.flag(SCAN_REDUCE_FUNCS) {
                                self.declarations.deleted.insert(argument.node_id());
                            }
                            if self.flag(SCAN_TRACK_GLOBALS)
                                && let ExprData::MemberExpression(member) = ast.expr_data(argument)
                            {
                                self.declarations.unmark_member_global(ast, member);
                                self.sync_member_len_mask();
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
                            self.walk_non_escaping_expr(argument);
                            return;
                        }
                    }
                }
                ExprData::UpdateExpression(update) => {
                    let arg = update.argument(ast);
                    match ast.simple_assignment_target_data(arg) {
                        SimpleAssignmentTargetData::IdentifierReference(ident) => {
                            self.order.leaf(ident.node_id());
                        }
                        SimpleAssignmentTargetData::MemberExpression(member) => {
                            self.walk_member_expression(member, true);
                            if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
                                self.record_global_object_write(member);
                            }
                            if self.flag(SCAN_TRACK_GLOBALS) {
                                self.declarations.unmark_member_global(ast, member);
                                self.sync_member_len_mask();
                            }
                        }
                        _ => self.walk_expr_fallback(arg.node_id()),
                    }
                    return;
                }
                ExprData::ConditionalExpression(cond) => {
                    self.walk_conditional_expression(cond);
                    return;
                }
                ExprData::ParenthesizedExpression(paren) => {
                    expr = paren.expression(ast);
                }
                ExprData::ChainExpression(chain) => {
                    expr = chain.expression(ast);
                }
                ExprData::ArrayExpression(arr) => {
                    let escapes = self.flag(SCAN_GLOBAL_OBJECT_WRITES);
                    for id in arr.elements(ast).iter() {
                        if let Some(elem) = ast.get_node_in_sub_range(id) {
                            self.walk_argument(elem);
                            if escapes && let ArgumentData::Expr(elem) = ast.argument_data(elem) {
                                self.record_global_escape(elem);
                            }
                        }
                    }
                    return;
                }
                ExprData::ObjectExpression(obj) => {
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
                                    self.walk_expr_non_leaf(val, val_data);
                                }
                                if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
                                    self.record_global_escape(val);
                                }
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                self.walk_expr(spread.argument(ast));
                            }
                        }
                    }
                    return;
                }
                ExprData::NewExpression(new_expr) => {
                    let _ = self.walk_safe_global_expr(new_expr.callee(ast));
                    let args = new_expr.arguments(ast);
                    if !args.is_empty() {
                        self.walk_arguments(args);
                        if self.flag(SCAN_GLOBAL_OBJECT_WRITES)
                            && !self.external_call(new_expr.callee(ast), args)
                        {
                            self.record_global_argument_escapes(args, 0);
                        }
                    }
                    return;
                }
                ExprData::SequenceExpression(seq) => {
                    self.walk_sequence_expression(seq);
                    return;
                }
                _ => {
                    self.walk_expr_other(expr);
                    return;
                }
            }
            data = ast.expr_data(expr);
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
    fn walk_expr_other(&mut self, expr: Expr) {
        let ast = self.ast;
        match ast.expr_data(expr) {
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
                let _ = self.walk_function(func);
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
            _ => {
                self.walk_expr_fallback(expr.node_id());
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
                    self.walk_member_expression(member, true);
                    if self.flag(SCAN_GLOBAL_OBJECT_WRITES) {
                        self.record_global_object_write(member);
                    }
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
                    self.declarations
                        .unmark_binding_pattern_member_global(ast, element);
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
                .unmark_binding_pattern_member_global(ast, left);
            self.declarations.unmark_expr_member_global(ast, right);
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
                .unmark_binding_pattern_member_global(ast, arg);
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
                self.declarations.unmark_expr_member_global(ast, expr);
            }
            self.declarations
                .unmark_binding_pattern_member_global(ast, value);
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
        let _ = self.walk_stmt(node);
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
        let _ = self.walk_function(function);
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
        let collect_write_only =
            options.unused && !options.keep_fn_names && !options.keep_class_names;
        let collect_writes = collect_write_only || (options.unused && options.collapse_vars);
        let collect_property_writes = options.unused && options.pristine_globals;
        let track_callees = options.reduce_funcs || options.inline || options.side_effects;
        if node_count >= 512 {
            if track_callees {
                declarations.callees = IdSet::with_capacity(node_count);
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
        // `resolve_noinline` follows the aliases that a plain assignment
        // writes.
        if collect_writes || has_noinline {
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
        if options.top_level && ast.source_type() != SourceType::Module {
            flags |= SCAN_GLOBAL_OBJECT_WRITES;
        }
        if options.reduce_vars && options.evaluate {
            flags |= SCAN_EQ_BINARIES;
        }
        // Constant `var` bindings in blocks are inlined with `reduce_vars`.
        if options.reduce_vars {
            flags |= SCAN_VAR_BLOCKS;
        }
        let mut scan = Scan {
            ast,
            semantic,
            order: TreeOrder::with_capacity(node_count),
            flags,
            member_len_mask: if track_globals { member_len_mask(0) } else { 0 },
            top_level_state: TopLevelState::None,
            async_generator: false,
            program_this: true,
            global_this_function: None,
            sloppy_this: false,
            enclosing_fn: None,
            unused_assignments: Vec::new(),
            noinline_callees: Vec::new(),
            global_aliases: Vec::new(),
            global_copies: Vec::new(),
            global_escapes: IdSet::default(),
            declarations,
        };
        scan.walk_program(ast.root_program());
        if !scan.noinline_callees.is_empty() {
            scan.resolve_noinline();
        }
        if !scan.global_aliases.is_empty() {
            scan.resolve_global_aliases();
        }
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
