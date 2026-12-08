//! Moving values into the reads that follow them (`collapse_vars`).
//!
//! The initializer of a local variable that is read once replaces the read,
//! and an assignment to a local variable replaces the first read of the
//! variable that follows it, when nothing that runs in between can observe
//! or change the move. The analysis phase finds the variables and the reads.
//! The traversal moves values when it exits the node that owns a statement
//! list or a sequence, so the statements and items are final. One forward
//! scan keeps the values that later code can take on a stack, and each
//! target takes the most recent values first, so chains such as
//! `var a = f(), b = a.c; return b.d` collapse in one scan.
//!
//! A value with side effects or reads moves only to a read that runs first
//! in the target, after constants and reads of variables that nothing
//! writes, and with `pristine_globals`, reads of standard globals that the
//! program does not assign, such as `Object.assign`. A value without side effects and reads, such as an array literal
//! or a function expression, can move to any read that the target always
//! runs once. Reads in branches, in loops, and in functions are not
//! targets. A value stays where it would nest more than 256 expressions
//! deep, so that a long chain of moves does not nest too deeply for a
//! parser. A value with comments in the AST stays, and so does a value
//! whose declaration or item follows a `/* #__PURE__ */` or
//! `/* #__NO_SIDE_EFFECTS__ */` annotation: the code generator prints each
//! comment before the first node that starts after it, so the comments
//! would print in front of the target. An annotation could then mark
//! another call as pure, and a bundler comment such as
//! `/* webpackIgnore: true */` would leave its `import()`.

use std::{collections::BTreeMap, ops::Bound};

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionExpression, AssignmentOperator, AssignmentTarget,
    AssignmentTargetData, Ast, AstUtf8, AwaitExpression, BinaryOperator, BindingPatternData, Class,
    CommentKind, DeclData, Expr, ExprData, ForStatementInit, ForStatementInitData,
    ForStatementLeftData, Function, NodeId, NodeKindData, ObjectPropertyKindData, PropertyKey,
    PropertyKeyData, ScopeId, SimpleAssignmentTargetData, Span, Stmt, StmtData, SubRange, SymbolId,
    UnaryOperator, VariableDeclaration, VariableDeclarator, VariableKind, Visit, VisitWith,
    YieldExpression,
};
use swc_next_ecma_semantic::{
    Declaration, NameResolution, Reference, Semantic, SymbolFlags, scope::ScopeKind,
};

use super::{
    Compressor, ParameterStarts,
    booleans::{self, Context, Flags, TRUTHY, UNUSED},
    effects::may_have_side_effects,
    is_global_var, is_initialized,
    order::TreeOrder,
    statements,
    value::{Value, skip_parentheses},
};
use crate::{
    dynamic::DynamicScopes,
    id_set::{IdMap, IdSet},
};

/// The bindings and references that `collapse_vars` uses, decided before the
/// traversal.
#[derive(Default)]
pub(super) struct Collapse {
    /// The only read of each binding whose initializer can move into it, by
    /// binding.
    reads: FxHashMap<NodeId, NodeId>,
    /// The two reads of each binding whose initializer can move into the
    /// first read once the traversal removed the second, by binding.
    pairs: FxHashMap<NodeId, (NodeId, NodeId)>,
    /// The keys of `reads` and `pairs`. Most bindings are neither.
    bindings: IdSet<NodeId>,
    /// Reads that cannot throw, of bindings that no code assigns. A value
    /// that moves past such a read does not change what it reads.
    stable: IdSet<NodeId>,
    /// Reads like `stable` ones, of a `var` of an outer function. A value
    /// that suspends its function can let the outer function run the
    /// declarator of the `var` before the read.
    captured: IdSet<NodeId>,
    /// Reads that a `with` object can bind to its property, which a call
    /// of the read passes as `this`.
    dynamic: IdSet<NodeId>,
    /// Assigned references of local bindings that hold the assigned value
    /// until the next write: not global object properties, function
    /// expression names, constants, or imports.
    assignable: IdSet<NodeId>,
    /// Reads of the standard global objects in `STABLE_NAMESPACES`, whose
    /// static properties, such as `Object.assign`, are data that no value
    /// changes; see `CompressOptions::pristine_globals`.
    namespaces: IdSet<NodeId>,
}

/// Standard globals whose reads are stable when the program does not assign
/// them, with `pristine_globals`. The first `STABLE_NAMESPACES` names also
/// have only data properties, unlike `RegExp`, whose legacy static
/// properties such as `RegExp.$1` change when a regular expression runs.
const STABLE_GLOBALS: [&[u8]; 18] = [
    b"Object", b"Array", b"Math", b"JSON", b"Number", b"String", b"Symbol", b"Reflect", b"Promise",
    b"Boolean", b"Date", b"Error", b"Map", b"Set", b"WeakMap", b"WeakSet", b"RegExp", b"BigInt",
];

/// The number of names at the start of `STABLE_GLOBALS` whose static
/// properties are data.
const STABLE_NAMESPACES: usize = 9;

impl Collapse {
    /// Whether `read` cannot throw and reads a binding that no code
    /// assigns, so code that runs before or after it cannot change it.
    pub(super) fn is_stable(&self, read: NodeId) -> bool {
        self.stable.contains(read)
    }

    /// Records the read of each binding whose initializer can move into it,
    /// and the bindings with a second read that the traversal can remove.
    pub(super) fn set_reads(
        &mut self,
        reads: FxHashMap<NodeId, NodeId>,
        pairs: FxHashMap<NodeId, (NodeId, NodeId)>,
    ) {
        for &binding in reads.keys().chain(pairs.keys()) {
            self.bindings.insert(binding);
        }
        self.reads = reads;
        self.pairs = pairs;
    }
}

/// Collects `Collapse` within the symbol and reference scans of the analysis.
#[derive(Default)]
pub(super) struct Builder {
    /// Symbols that a reference writes.
    written: IdSet<SymbolId>,
    /// Symbols that cannot be read before they are initialized, with the
    /// tree position from which their reads are initialized, and the
    /// function of a parameter.
    initialized: IdMap<SymbolId, (u32, Option<ScopeId>)>,
    /// The declaration scopes of `var` names. A declarator writes its name
    /// without a write reference.
    vars: IdMap<SymbolId, ScopeId>,
    /// Symbols whose writes `collapse_vars` can move.
    assignable: IdSet<SymbolId>,
    /// Reads of initialized symbols, which are stable if nothing writes the
    /// symbol.
    reads: Vec<(NodeId, SymbolId, bool)>,
    /// Whether reads of `STABLE_GLOBALS` can be stable.
    pristine_globals: bool,
    /// Reads of `STABLE_GLOBALS`, with the index of the name.
    global_reads: Vec<(NodeId, usize)>,
    /// The `STABLE_GLOBALS` names that the program assigns.
    written_globals: u32,
}

impl Builder {
    pub(super) fn new(pristine_globals: bool) -> Self {
        Self {
            pristine_globals,
            ..Self::default()
        }
    }

    /// Classifies a symbol with a single declaration that dynamic lookup
    /// cannot see.
    pub(super) fn symbol(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        starts: &mut ParameterStarts<'_>,
        symbol: SymbolId,
        flags: SymbolFlags,
        declaration: Declaration,
    ) {
        let scope = semantic.scope(declaration.scope);
        if is_global_var(scope.kind, declaration.flags) {
            return;
        }
        // A write to a function expression's name is ignored outside strict
        // code. An assignment in place of `__proto__` in `{ __proto__ }`
        // would set the prototype.
        if flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::BLOCK_SCOPED_VAR
                | SymbolFlags::PARAMETER
                | SymbolFlags::CATCH_VAR
                | SymbolFlags::FUNCTION,
        ) && !flags.intersects(
            SymbolFlags::FUNCTION_EXPRESSION
                | SymbolFlags::CONST_VAR
                | SymbolFlags::CLASS
                | SymbolFlags::CLASS_EXPRESSION
                | SymbolFlags::IMPORT
                | SymbolFlags::IMPORT_EQUALS,
        ) && ast.get_wtf8(semantic.symbol(symbol).name).as_bytes() != b"__proto__"
        {
            self.assignable.insert(symbol);
        }
        // A function declaration of a script is also a property of the
        // global object, which other code can assign, so its reads are not
        // stable. A call can resume a generator, which then runs the
        // declarators of its `var` names; they are not write references.
        if !is_initialized(flags)
            || scope.kind == ScopeKind::Global && declaration.flags.contains(SymbolFlags::FUNCTION)
            || flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                && in_generator(ast, semantic, declaration.scope)
        {
            return;
        }
        let initialized = if declaration
            .flags
            .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
        {
            starts
                .get(ast, semantic, flags, declaration.scope)
                .map(|start| (start, Some(declaration.scope)))
        } else {
            Some((0, None))
        };
        if let Some(initialized) = initialized {
            self.initialized.insert(symbol, initialized);
        }
        if flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
            && !declaration
                .flags
                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
        {
            self.vars.insert(symbol, declaration.scope);
        }
    }

    /// Records a reference.
    pub(super) fn reference(
        &mut self,
        ast: &Ast<'_>,
        order: &TreeOrder,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        collapse: &mut Collapse,
        reference: Reference,
    ) {
        if reference.flags.is_read() && dynamic.shadows(reference.scope) {
            collapse.dynamic.insert(reference.node);
        }
        if self.pristine_globals
            && reference.resolution() == NameResolution::Unresolved
            && let Some(index) = STABLE_GLOBALS
                .iter()
                .position(|name| *name == ast.get_utf8(reference.name).as_bytes())
        {
            if reference.flags.is_write() {
                self.written_globals |= 1 << index;
            } else if !dynamic.shadows(reference.scope)
                && matches!(
                    ast.kind_data(reference.node),
                    NodeKindData::IdentifierReference(_)
                )
            {
                self.global_reads.push((reference.node, index));
            }
        }
        let NameResolution::Resolved(symbol) = reference.resolution() else {
            return;
        };
        if reference.flags.is_write() {
            self.written.insert(symbol);
            if self.assignable.contains(symbol) {
                collapse.assignable.insert(reference.node);
            }
        } else if reference.flags.is_read()
            && self.initialized.get(symbol).is_some_and(|(start, _)| {
                *start == 0 || order.extent(reference.node).start >= *start
            })
        {
            let captured = self
                .vars
                .get(symbol)
                .is_some_and(|&declared| in_nested_function(semantic, reference.scope, declared));
            self.reads.push((reference.node, symbol, captured));
        }
    }

    /// Records the reads of symbols that nothing writes as stable.
    ///
    /// `arguments` aliases the parameters of the functions in
    /// `own_arguments` outside strict code, so code that reaches it can
    /// write them.
    pub(super) fn finish(
        self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        own_arguments: &IdSet<NodeId>,
        collapse: &mut Collapse,
    ) {
        // A direct `eval` or a `with` statement can assign any global.
        let written = if dynamic.is_empty() {
            self.written_globals | patched_globals(ast, &self.global_reads)
        } else {
            u32::MAX
        };
        for (node, index) in self.global_reads {
            if written & (1 << index) == 0 {
                collapse.stable.insert(node);
                if index < STABLE_NAMESPACES {
                    collapse.namespaces.insert(node);
                }
            }
        }
        for (node, symbol, captured) in self.reads {
            if self.written.contains(symbol) {
                continue;
            }
            if let Some((_, Some(function))) = self.initialized.get(symbol)
                && own_arguments.contains(semantic.scope(*function).node)
            {
                continue;
            }
            if captured {
                collapse.captured.insert(node);
            } else {
                collapse.stable.insert(node);
            }
        }
    }
}

/// The indices of the `STABLE_GLOBALS` in `reads` whose static properties
/// the program can change: it assigns, updates, or deletes a property of
/// one, as in `Object.keys = a`, or through a property named after one, as
/// in `globalThis.Object = a` and `globalThis.Object.keys = a`, or lets the
/// global escape, as in `const O = Object` or
/// `Object.defineProperty(Object, "keys", a)`. A global read that a member
/// access, a call, `new`, `typeof`, or a binary operator takes does not
/// escape.
fn patched_globals(ast: &Ast<'_>, reads: &[(NodeId, usize)]) -> u32 {
    let mut finder = Patched {
        ast,
        reads: reads.iter().copied().collect(),
        parents: Vec::new(),
        patched: 0,
    };
    ast.root_program().visit_with(&mut finder);
    finder.patched
}

/// Finds the globals that `patched_globals` returns.
struct Patched<'a, 'b> {
    ast: &'b Ast<'a>,
    reads: FxHashMap<NodeId, usize>,
    /// The nodes around the current node, innermost last.
    parents: Vec<NodeKindData>,
    patched: u32,
}

impl Patched<'_, '_> {
    /// The parent of the node at `depth` in `parents`, past parentheses.
    fn parent(&self, mut depth: usize) -> Option<(usize, NodeKindData)> {
        while depth > 0 {
            depth -= 1;
            let node = self.parents[depth];
            if !matches!(node, NodeKindData::ParenthesizedExpression(_)) {
                return Some((depth, node));
            }
        }
        None
    }

    /// Whether `member`, whose parent is at `depth`, is written.
    fn written(&self, member: NodeId, depth: usize) -> bool {
        let ast = self.ast;
        let is_member = |target: AssignmentTarget| {
            matches!(ast.assignment_target_data(target),
                AssignmentTargetData::SimpleAssignmentTarget(target)
                    if matches!(ast.simple_assignment_target_data(target),
                        SimpleAssignmentTargetData::MemberExpression(written)
                            if written.node_id() == member))
        };
        match self.parent(depth) {
            Some((_, NodeKindData::AssignmentExpression(assignment))) => {
                is_member(assignment.left(ast))
            }
            Some((_, NodeKindData::ForInStatement(statement))) => {
                matches!(ast.for_statement_left_data(statement.left(ast)),
                    ForStatementLeftData::AssignmentTarget(target) if is_member(target))
            }
            Some((_, NodeKindData::ForOfStatement(statement))) => {
                matches!(ast.for_statement_left_data(statement.left(ast)),
                    ForStatementLeftData::AssignmentTarget(target) if is_member(target))
            }
            Some((_, NodeKindData::UnaryExpression(unary))) => {
                unary.operator(ast) == UnaryOperator::Delete
            }
            Some((
                _,
                NodeKindData::UpdateExpression(_)
                | NodeKindData::ArrayPattern(_)
                | NodeKindData::ObjectPattern(_)
                | NodeKindData::AssignmentPattern(_)
                | NodeKindData::BindingRestElement(_)
                | NodeKindData::BindingProperty(_),
            )) => true,
            _ => false,
        }
    }
}

impl<'a> Visit<'a> for Patched<'a, '_> {
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        match node {
            // `globalThis.Object = a` replaces a global, and
            // `globalThis.Object.assign = a` changes one of its properties.
            NodeKindData::AssignmentExpression(assignment) => {
                if let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(assignment.left(ast))
                    && let SimpleAssignmentTargetData::MemberExpression(member) =
                        ast.simple_assignment_target_data(target)
                {
                    let object = match ast.expr_data(skip_parentheses(ast, member.object(ast))) {
                        ExprData::MemberExpression(object) => Some(object),
                        _ => None,
                    };
                    for member in std::iter::once(member).chain(object) {
                        if let PropertyKeyData::IdentifierName(name) =
                            ast.property_key_data(member.property(ast))
                            && let Some(index) = STABLE_GLOBALS.iter().position(|global| {
                                *global == ast.get_utf8(name.name(ast)).as_bytes()
                            })
                        {
                            self.patched |= 1 << index;
                        }
                    }
                }
            }
            NodeKindData::IdentifierReference(reference) => {
                if let Some(&index) = self.reads.get(&reference.node_id()) {
                    let read = reference.node_id();
                    let escapes = match self.parent(self.parents.len()) {
                        Some((depth, NodeKindData::MemberExpression(member))) => {
                            skip_parentheses(ast, member.object(ast)).node_id() != read
                                || self.written(member.node_id(), depth)
                        }
                        Some((_, NodeKindData::CallExpression(call))) => {
                            skip_parentheses(ast, call.callee(ast)).node_id() != read
                        }
                        Some((_, NodeKindData::NewExpression(new))) => {
                            skip_parentheses(ast, new.callee(ast)).node_id() != read
                        }
                        Some((_, NodeKindData::UnaryExpression(unary))) => {
                            unary.operator(ast) != UnaryOperator::Typeof
                        }
                        Some((_, NodeKindData::BinaryExpression(_))) => false,
                        _ => true,
                    };
                    if escapes {
                        self.patched |= 1 << index;
                    }
                }
            }
            _ => {}
        }
        self.parents.push(node);
    }

    fn leave_node(&mut self, _node: NodeKindData) {
        self.parents.pop();
    }
}

/// Whether `scope` is in a function or a class static block that is nested
/// in `declared`.
fn in_nested_function(semantic: &Semantic<'_>, scope: ScopeId, declared: ScopeId) -> bool {
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        if id == declared {
            return false;
        }
        let scope = semantic.scope(id);
        if matches!(scope.kind, ScopeKind::Function | ScopeKind::StaticBlock) {
            return true;
        }
        ancestor = scope.parent;
    }
    false
}

/// Whether `scope` is in the body of a generator function, outside nested
/// functions and class static blocks.
fn in_generator(ast: &Ast<'_>, semantic: &Semantic<'_>, scope: ScopeId) -> bool {
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        let scope = semantic.scope(id);
        match scope.kind {
            ScopeKind::Block | ScopeKind::FunctionBody | ScopeKind::With => {
                ancestor = scope.parent;
            }
            ScopeKind::Function => {
                return matches!(ast.kind_data(scope.node),
                    NodeKindData::Function(function) if function.generator(ast));
            }
            _ => return false,
        }
    }
    false
}

/// A declarator or an expression item of a statement list or a sequence.
#[derive(Clone, Copy)]
enum Item {
    Declarator(VariableDeclarator),
    Expr(Expr),
}

/// A value that a read in later code can take.
#[derive(Clone, Copy)]
struct Pending {
    /// The index of the item that holds the value.
    item: usize,
    search: Search,
}

/// The read to replace, and the value that replaces it.
#[derive(Clone, Copy)]
struct Search {
    target: Option<Target>,
    /// A declarator's initializer, or an assignment.
    value: Expr,
    /// Whether the value must run before any other code of the target. A
    /// value without side effects and reads can run later.
    strict: bool,
    /// Whether the value can replace a callee or a tag: a member expression
    /// there would pass its object as `this`.
    callee: bool,
    /// Whether the value can suspend its function with `await` or `yield`.
    suspends: bool,
    /// The nesting depth of the value; see `nesting`.
    depth: u32,
}

#[derive(Clone, Copy)]
enum Target {
    /// The only read of a variable.
    Read(NodeId),
    /// The first read of an assigned name. Items of one list or sequence
    /// are in one scope, so the name resolves to the assigned binding.
    Name(AstUtf8),
    /// The reads of the values in `PureReads`, which one walk moves
    /// together.
    Pure,
}

/// The values without side effects and reads that one walk moves into a
/// target, by read. Each such value moves into its read wherever the target
/// always runs it, so one walk finds them all.
#[derive(Default)]
pub(super) struct PureReads {
    reads: FxHashMap<NodeId, (Search, (u32, usize))>,
    /// The keys in `Buffers::pure` of the values that moved.
    moved: Vec<(u32, usize)>,
}

impl Search {
    fn matches(&self, ast: &Ast<'_>, expr: Expr) -> bool {
        let ExprData::IdentifierReference(reference) = ast.expr_data(expr) else {
            return false;
        };
        match self.target {
            Some(Target::Read(node)) => expr.node_id() == node,
            Some(Target::Name(name)) => ast.get_utf8(reference.name(ast)) == ast.get_utf8(name),
            Some(Target::Pure) | None => false,
        }
    }
}

/// The result of evaluating an expression in search of the read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// The read was replaced. Holds the expression that replaces the walked
    /// one, if it is not the walked one.
    Found(Option<Expr>),
    /// The expression has no effects that a moved value can observe or
    /// change.
    Clean,
    /// The expression may have such effects.
    Dirty,
    /// The read cannot be replaced.
    Fail,
}

/// Reusable buffers of a statement list scan.
#[derive(Default)]
pub(super) struct Buffers {
    /// The statements of the list, with merged blocks flattened. Removed
    /// statements are `None`.
    statements: Vec<Option<Stmt>>,
    /// The items of the declarations and expression statements, and of a
    /// sequence. Items whose values moved are `None`.
    items: Vec<Option<Item>>,
    /// The statement of each item.
    owners: Vec<usize>,
    /// Pending values that must run before other code of their target, in
    /// order.
    strict: Vec<Pending>,
    /// Pending values without side effects and reads, by the offset of
    /// their read and their item. A target only searches the values whose
    /// read is in its range, so values whose read comes much later cost
    /// nothing in each statement before it.
    pure: BTreeMap<(u32, usize), Pending>,
    /// Whether the list is the body of a function, a program, or a class
    /// static block, whose function declarations are initialized when the
    /// scope is entered.
    scope_list: bool,
}

impl Buffers {
    fn clear(&mut self) {
        self.statements.clear();
        self.items.clear();
        self.owners.clear();
        self.strict.clear();
        self.pure.clear();
    }

    fn is_empty(&self) -> bool {
        self.strict.is_empty() && self.pure.is_empty()
    }

    fn push(&mut self, ast: &Ast<'_>, item: Item, owner: usize, pending: Option<Option<Search>>) {
        let index = self.items.len();
        self.items.push(Some(item));
        self.owners.push(owner);
        match pending {
            Some(Some(search)) => {
                let pending = Pending {
                    item: index,
                    search,
                };
                match search.target {
                    Some(Target::Read(read)) if !search.strict => {
                        self.pure.insert((ast.span(read).start, index), pending);
                    }
                    _ => self.strict.push(pending),
                }
            }
            Some(None) => {}
            // Code that later values cannot move past, except values
            // without side effects and reads.
            None => self.strict.clear(),
        }
    }
}

impl Compressor {
    /// Moves values into later reads of a statement list, and returns the new
    /// list if a statement was removed or replaced.
    ///
    /// With `scope_list`, the list is the body of a function, a program, or
    /// a class static block. Its function declarations do nothing when they
    /// run, so values move past them, as they would after `hoist_funs` moved
    /// the declarations.
    pub(super) fn collapse_list(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
    ) -> Option<SubRange<Stmt>> {
        // One statement can only move values between its own items.
        if list.len() < 2
            && list.first().is_none_or(|id| {
                !has_items(ast, ast.get_node_in_sub_range(id), self.options.blocks)
            })
        {
            return None;
        }
        if !self.has_pending(ast, list) {
            return None;
        }
        let mut buffers = std::mem::take(&mut self.collapse_buffers);
        buffers.clear();
        buffers.scope_list = scope_list;
        self.flatten(ast, list, &mut buffers.statements);
        let mut changed = false;
        for index in 0..buffers.statements.len() {
            changed |= self.collapse_statement(ast, &mut buffers, index);
        }
        let list = changed.then(|| rebuild(ast, &mut buffers));
        self.collapse_buffers = buffers;
        // A declaration whose declarators all moved is removed, so the `var`
        // names of the function cannot join it; see `vars::declare`.
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && scope
                .target
                .is_some_and(|target| target.declarators(ast).is_empty())
        {
            scope.target = None;
        }
        list
    }

    /// Moves assignments into later reads of the sequences that a compressed
    /// statement list built in the leading expressions of its statements,
    /// as the traversal moves them in other sequences. Splitting
    /// `if (a) b = c; else return; if (b) d()` and joining the assignment
    /// into the next test builds `if (b = c, b) d()`.
    pub(super) fn collapse_leading_sequences(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) {
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            let (expr, flags) = match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(statement) => {
                    (statement.expression(ast), TRUTHY | UNUSED)
                }
                StmtData::IfStatement(statement) => (statement.test(ast), TRUTHY),
                StmtData::ReturnStatement(statement) => match statement.argument(ast) {
                    Some(argument) => (argument, 0),
                    None => continue,
                },
                StmtData::ThrowStatement(statement) => (statement.argument(ast), 0),
                StmtData::SwitchStatement(statement) => (statement.discriminant(ast), 0),
                StmtData::ForStatement(statement) => match statement
                    .init(ast)
                    .map(|init| ast.for_statement_init_data(init))
                {
                    Some(ForStatementInitData::Expr(init)) => (init, TRUTHY | UNUSED),
                    _ => continue,
                },
                StmtData::ForInStatement(statement) => (statement.right(ast), 0),
                StmtData::ForOfStatement(statement) => (statement.right(ast), 0),
                _ => continue,
            };
            if !matches!(ast.expr_data(expr), ExprData::SequenceExpression(_)) {
                continue;
            }
            let context = Context::at(ast, expr, flags);
            let Some(collapsed) = self.collapse_sequence(ast, expr, context) else {
                continue;
            };
            match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(statement) => {
                    statement.set_expression(ast, collapsed)
                }
                StmtData::IfStatement(statement) => statement.set_test(ast, collapsed),
                StmtData::ReturnStatement(statement) => {
                    statement.set_argument(ast, Some(collapsed))
                }
                StmtData::ThrowStatement(statement) => statement.set_argument(ast, collapsed),
                StmtData::SwitchStatement(statement) => {
                    statement.set_discriminant(ast, collapsed);
                }
                StmtData::ForStatement(statement) => {
                    statement.set_init(ast, Some(ForStatementInit::Expr(collapsed)));
                }
                StmtData::ForInStatement(statement) => statement.set_right(ast, collapsed),
                StmtData::ForOfStatement(statement) => statement.set_right(ast, collapsed),
                _ => unreachable!(),
            }
        }
    }

    /// Whether a statement of `list`, or of a block that it merges, holds a
    /// value that later code could take. Most lists hold none.
    fn has_pending(&self, ast: &Ast<'_>, list: SubRange<Stmt>) -> bool {
        list.iter().any(|id| {
            let statement = ast.get_node_in_sub_range(id);
            match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(expression_statement) => {
                    let expression = expression_statement.expression(ast);
                    match ast.expr_data(expression) {
                        ExprData::SequenceExpression(sequence) => {
                            sequence.expressions(ast).iter().any(|id| {
                                self.pending_assignment(ast, ast.get_node_in_sub_range(id))
                                    .is_some()
                            })
                        }
                        _ => self.pending_assignment(ast, expression).is_some(),
                    }
                }
                StmtData::Declaration(declaration) => {
                    matches!(ast.decl_data(declaration), DeclData::VariableDeclaration(declaration)
                    if declaration.declarators(ast).iter().any(|id| {
                        matches!(
                            ast.binding_pattern_data(ast.get_node_in_sub_range(id).id(ast)),
                            BindingPatternData::BindingIdentifier(binding)
                                if self.candidates.collapse.bindings.contains(binding.node_id())
                        )
                    }))
                }
                StmtData::BlockStatement(block) if self.options.blocks => {
                    !statements::declares_lexical(ast, block)
                        && self.has_pending(ast, block.body(ast))
                }
                _ => false,
            }
        })
    }

    /// Appends the statements of `list`, with the statements of the blocks
    /// that the statement list merges.
    fn flatten(&self, ast: &Ast<'_>, list: SubRange<Stmt>, statements: &mut Vec<Option<Stmt>>) {
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            match ast.stmt_data(statement) {
                StmtData::BlockStatement(block)
                    if self.options.blocks && !statements::declares_lexical(ast, block) =>
                {
                    self.flatten(ast, block.body(ast), statements);
                }
                _ => statements.push(Some(statement)),
            }
        }
    }

    /// Moves pending values into the statement at `index`, and adds its
    /// items to the pending values. Returns whether the statement changed.
    fn collapse_statement(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
    ) -> bool {
        let Some(statement) = buffers.statements[index] else {
            return false;
        };
        let mut changed = false;
        match ast.stmt_data(statement) {
            StmtData::EmptyStatement(_) => {}
            StmtData::Declaration(declaration)
                if buffers.scope_list
                    && matches!(ast.decl_data(declaration), DeclData::Function(_)) => {}
            StmtData::ExpressionStatement(expression_statement) => {
                let expression = expression_statement.expression(ast);
                if let Some(collapsed) =
                    self.collapse_into(ast, buffers, expression, TRUTHY | UNUSED)
                {
                    changed = true;
                    if collapsed != expression {
                        expression_statement.set_expression(ast, collapsed);
                    }
                    // An empty statement replaces a statement with nothing
                    // to evaluate.
                    if (self.options.side_effects || self.options.negate_iife)
                        && let Some(replacement) = self.drop_statement_values(ast, statement)
                    {
                        buffers.statements[index] = Some(replacement);
                        return true;
                    }
                }
                self.push_expression_items(
                    ast,
                    buffers,
                    index,
                    expression_statement.expression(ast),
                );
            }
            StmtData::Declaration(declaration)
                if let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration)
                    && matches!(
                        declaration.kind(ast),
                        VariableKind::Var | VariableKind::Let | VariableKind::Const
                    )
                    && !declaration.declare(ast) =>
            {
                for id in declaration.declarators(ast).iter() {
                    let declarator = ast.get_node_in_sub_range(id);
                    if let Some(init) = declarator.init(ast)
                        && let Some(collapsed) = self.collapse_into(ast, buffers, init, 0)
                    {
                        changed = true;
                        if collapsed != init {
                            declarator.set_init(ast, Some(collapsed));
                        }
                        // An unused binding whose initializer lost its side
                        // effects is removed, as a later pass would.
                        if self.removable(ast, declarator) {
                            buffers.push(ast, Item::Declarator(declarator), index, Some(None));
                            *buffers.items.last_mut().unwrap() = None;
                            continue;
                        }
                    }
                    let pending = self.pending_declarator(ast, declaration, declarator);
                    buffers.push(ast, Item::Declarator(declarator), index, pending);
                }
            }
            _ => {
                if buffers.is_empty() {
                    return false;
                }
                changed = self.collapse_leading(ast, buffers, index, statement);
                // A rewritten `if` can become an expression statement.
                if let Some(replacement) = buffers.statements[index]
                    && replacement != statement
                    && let StmtData::ExpressionStatement(expression_statement) =
                        ast.stmt_data(replacement)
                {
                    let expression = expression_statement.expression(ast);
                    self.push_expression_items(ast, buffers, index, expression);
                } else {
                    buffers.strict.clear();
                    buffers.pure.clear();
                }
            }
        }
        changed
    }

    /// Adds the items of the expression of the expression statement at
    /// `index` to the pending values.
    fn push_expression_items(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
        expression: Expr,
    ) {
        if let ExprData::SequenceExpression(sequence) = ast.expr_data(expression) {
            for id in sequence.expressions(ast).iter() {
                let item = ast.get_node_in_sub_range(id);
                let pending = self.pending_item(ast, buffers, item);
                buffers.push(ast, Item::Expr(item), index, pending);
            }
        } else {
            let pending = self.pending_item(ast, buffers, expression);
            buffers.push(ast, Item::Expr(expression), index, pending);
        }
    }

    /// Moves pending values into the expression that a statement other than
    /// a declaration or an expression statement runs first.
    fn collapse_leading(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
        statement: Stmt,
    ) -> bool {
        match ast.stmt_data(statement) {
            StmtData::IfStatement(if_statement) => {
                let test = if_statement.test(ast);
                let Some(collapsed) = self.collapse_into(ast, buffers, test, TRUTHY) else {
                    return false;
                };
                if collapsed != test {
                    if_statement.set_test(ast, collapsed);
                }
                // The `if` was compressed with its old test.
                if self.options.conditionals
                    && let Some(replacement) = self.compress_if(ast, statement)
                {
                    let replacement = if self.options.side_effects || self.options.negate_iife {
                        self.drop_statement_values(ast, replacement)
                            .unwrap_or(replacement)
                    } else {
                        replacement
                    };
                    buffers.statements[index] = Some(replacement);
                }
                true
            }
            StmtData::ReturnStatement(return_statement) => {
                let Some(argument) = return_statement.argument(ast) else {
                    return false;
                };
                let Some(collapsed) = self.collapse_into(ast, buffers, argument, 0) else {
                    return false;
                };
                return_statement.set_argument(ast, Some(collapsed));
                true
            }
            StmtData::ThrowStatement(throw_statement) => {
                let argument = throw_statement.argument(ast);
                let Some(collapsed) = self.collapse_into(ast, buffers, argument, 0) else {
                    return false;
                };
                throw_statement.set_argument(ast, collapsed);
                true
            }
            StmtData::SwitchStatement(switch_statement) => {
                let discriminant = switch_statement.discriminant(ast);
                let Some(collapsed) = self.collapse_into(ast, buffers, discriminant, 0) else {
                    return false;
                };
                switch_statement.set_discriminant(ast, collapsed);
                true
            }
            StmtData::ForStatement(for_statement) => {
                match for_statement
                    .init(ast)
                    .map(|init| ast.for_statement_init_data(init))
                {
                    Some(ForStatementInitData::Expr(init)) => {
                        let Some(collapsed) =
                            self.collapse_into(ast, buffers, init, TRUTHY | UNUSED)
                        else {
                            return false;
                        };
                        for_statement.set_init(ast, Some(ForStatementInit::Expr(collapsed)));
                        true
                    }
                    // A lexical declaration is in the scope of the loop, where
                    // a moved value could read its names.
                    Some(ForStatementInitData::VariableDeclaration(declaration))
                        if declaration.kind(ast) == VariableKind::Var =>
                    {
                        self.collapse_first_init(ast, buffers, declaration)
                    }
                    _ => false,
                }
            }
            StmtData::ForInStatement(for_in) => {
                if !is_plain_loop_left(ast, ast.for_statement_left_data(for_in.left(ast))) {
                    return false;
                }
                let right = for_in.right(ast);
                let Some(collapsed) = self.collapse_into(ast, buffers, right, 0) else {
                    return false;
                };
                for_in.set_right(ast, collapsed);
                true
            }
            StmtData::ForOfStatement(for_of) => {
                if !is_plain_loop_left(ast, ast.for_statement_left_data(for_of.left(ast))) {
                    return false;
                }
                let right = for_of.right(ast);
                let Some(collapsed) = self.collapse_into(ast, buffers, right, 0) else {
                    return false;
                };
                for_of.set_right(ast, collapsed);
                true
            }
            _ => false,
        }
    }

    /// Moves pending values into the first initializer of a `var`
    /// declaration in a loop head. Later initializers run after a write.
    fn collapse_first_init(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        declaration: VariableDeclaration,
    ) -> bool {
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            let Some(init) = declarator.init(ast) else {
                if matches!(
                    ast.binding_pattern_data(declarator.id(ast)),
                    BindingPatternData::BindingIdentifier(_)
                ) {
                    continue;
                }
                return false;
            };
            let Some(collapsed) = self.collapse_into(ast, buffers, init, 0) else {
                return false;
            };
            declarator.set_init(ast, Some(collapsed));
            return true;
        }
        false
    }

    /// Moves the pending values into reads in `target`. Returns the
    /// expression that replaces `target` if a value moved.
    ///
    /// Values without side effects and reads move first, as if an earlier
    /// pass had moved them. The others move most recent first: a value that
    /// stays runs before `target`, so an older value cannot move past it.
    ///
    /// `flags` describe how the statement uses the value of `target`; see
    /// `booleans::child_flags`.
    fn collapse_into(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        target: Expr,
        flags: Flags,
    ) -> Option<Expr> {
        let mut current = target;
        let mut collapsed = false;
        // Values without side effects and reads can only move into a read
        // in `target`: a read in a value that moved into it was searched in
        // the statement of the value. One walk moves them all.
        let span = ast.span(target.node_id());
        // A sequence that ends with a value that moved from earlier code has
        // a span that ends before it starts and does not cover its reads, so
        // all values are searched.
        let range = if span.start <= span.end {
            (
                Bound::Included((span.start, 0)),
                Bound::Excluded((span.end, 0)),
            )
        } else {
            (Bound::Unbounded, Bound::Unbounded)
        };
        let reads: FxHashMap<_, _> = buffers
            .pure
            .range(range)
            .filter_map(|(&key, pending)| match pending.search.target {
                Some(Target::Read(read)) => Some((read, (pending.search, key))),
                _ => None,
            })
            .collect();
        if !reads.is_empty() {
            let search = Search {
                target: Some(Target::Pure),
                value: target,
                strict: false,
                callee: true,
                suspends: false,
                depth: 0,
            };
            // Compressing a sequence again can move values in it.
            let outer = std::mem::replace(
                &mut self.collapse_pure,
                PureReads {
                    reads,
                    moved: Vec::new(),
                },
            );
            let walk = self.walk(ast, &search, current, flags);
            let pure = std::mem::replace(&mut self.collapse_pure, outer);
            if let Walk::Found(replacement) = walk {
                collapsed = true;
                if let Some(replacement) = replacement {
                    current = replacement;
                }
                for key in pure.moved {
                    if let Some(pending) = buffers.pure.remove(&key) {
                        buffers.items[pending.item] = None;
                    }
                }
            }
        }
        // A value that stays runs before `target`, so an older value
        // cannot move past it.
        while let Some(&pending) = buffers.strict.last() {
            // Moved values come from code before `target`, so a read after
            // its end is not in it, unless the span is inverted as above.
            let span = ast.span(current.node_id());
            if let Some(Target::Read(read)) = pending.search.target
                && span.start <= span.end
                && ast.span(read).start >= span.end
            {
                break;
            }
            let Walk::Found(replacement) = self.walk(ast, &pending.search, current, flags) else {
                break;
            };
            collapsed = true;
            if let Some(replacement) = replacement {
                current = replacement;
            }
            buffers.strict.pop();
            buffers.items[pending.item] = None;
        }
        collapsed.then_some(current)
    }

    /// The value of a declarator that a later read can take: `Some(None)`
    /// for a `var` declarator without initializer, which runs no code, and
    /// `None` for a declarator that later values cannot move past.
    fn pending_declarator(
        &self,
        ast: &Ast<'_>,
        declaration: VariableDeclaration,
        declarator: VariableDeclarator,
    ) -> Option<Option<Search>> {
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            return None;
        };
        let Some(init) = declarator.init(ast) else {
            return (declaration.kind(ast) == VariableKind::Var).then_some(None);
        };
        // An anonymous function or class takes its name from the binding.
        if crate::mangle::takes_name(
            ast,
            init,
            self.options.keep_fnames,
            self.options.keep_classnames,
        ) {
            return None;
        }
        let collapse = &self.candidates.collapse;
        if !collapse.bindings.contains(binding.node_id()) {
            return None;
        }
        let read = match collapse.reads.get(&binding.node_id()) {
            Some(&read) => read,
            // The second read is the repeated read of a conditional, which
            // the rewrite removed.
            None => {
                let &(read, repeated) = collapse.pairs.get(&binding.node_id())?;
                if !self.removed_reads.borrow().contains(repeated) {
                    return None;
                }
                read
            }
        };
        let start = ast.span(declaration.node_id()).start;
        if has_comments(ast, ast.span(declarator.node_id()), start) {
            return None;
        }
        Some(Some(Search {
            target: Some(Target::Read(read)),
            value: init,
            strict: may_have_side_effects(ast, init),
            callee: !is_member(ast, init)
                && !collapse
                    .dynamic
                    .contains(skip_parentheses(ast, init).node_id()),
            suspends: suspends(ast, init),
            depth: nesting(ast, init),
        }))
    }

    /// The value of an expression item that a later read can take:
    /// `Some(None)` for an item without effects, which values can move
    /// past, and `None` for other items that are not assignments to a local
    /// variable.
    fn pending_item(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &Buffers,
        item: Expr,
    ) -> Option<Option<Search>> {
        if let Some(search) = self.pending_assignment(ast, item) {
            return Some(Some(search));
        }
        // Only values that must run first stop at an item.
        let waiting = !buffers.strict.is_empty();
        let suspends = buffers.strict.iter().any(|pending| pending.search.suspends);
        (waiting && self.is_clean(ast, item, suspends)).then_some(None)
    }

    /// The assignment to a local variable that a later read can take.
    fn pending_assignment(&self, ast: &Ast<'_>, item: Expr) -> Option<Search> {
        let ExprData::AssignmentExpression(assignment) = ast.expr_data(skip_parentheses(ast, item))
        else {
            return None;
        };
        let AssignmentTargetData::SimpleAssignmentTarget(target) =
            ast.assignment_target_data(assignment.left(ast))
        else {
            return None;
        };
        let SimpleAssignmentTargetData::IdentifierReference(reference) =
            ast.simple_assignment_target_data(target)
        else {
            return None;
        };
        let span = ast.span(item.node_id());
        if !self
            .candidates
            .collapse
            .assignable
            .contains(reference.node_id())
            || has_comments(ast, span, span.start)
        {
            return None;
        }
        Some(Search {
            target: Some(Target::Name(reference.name(ast))),
            value: item,
            strict: true,
            callee: true,
            suspends: suspends(ast, item),
            depth: nesting(ast, item),
        })
    }

    /// Moves assignments into later reads of the items of a sequence, and
    /// returns the expression that replaces `node` if an item moved.
    /// `context` is how the value of the sequence is used.
    pub(super) fn collapse_sequence(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        context: Context,
    ) -> Option<Expr> {
        let ExprData::SequenceExpression(sequence) = ast.expr_data(node) else {
            return None;
        };
        let expressions = sequence.expressions(ast);
        let count = expressions.len();
        // Most sequences have no assignment to move.
        if !expressions.iter().take(count - 1).any(|id| {
            self.pending_assignment(ast, ast.get_node_in_sub_range(id))
                .is_some()
        }) {
            return None;
        }
        // Moved values can contain sequences, so the buffers are local.
        let mut buffers = Buffers::default();
        let mut changed = false;
        let flags = context.flags();
        for id in expressions.iter() {
            let mut item = ast.get_node_in_sub_range(id);
            let item_flags = booleans::child_flags(ast, node, flags, item);
            if let Some(collapsed) = self.collapse_into(ast, &mut buffers, item, item_flags) {
                changed = true;
                item = collapsed;
            }
            let pending = self.pending_item(ast, &buffers, item);
            buffers.push(ast, Item::Expr(item), 0, pending);
        }
        if !changed {
            return None;
        }
        let kept: Vec<_> = buffers
            .items
            .iter()
            .filter_map(|item| match item {
                Some(Item::Expr(expr)) => Some(*expr),
                _ => None,
            })
            .collect();
        Some(statements::sequence(ast, &kept))
    }

    /// Whether `expr` has no effects that a moved value can observe or
    /// change, for a value that `suspends` its function or not. Nothing is
    /// replaced.
    fn is_clean(&mut self, ast: &mut Ast<'_>, expr: Expr, suspends: bool) -> bool {
        let search = Search {
            target: None,
            value: expr,
            strict: true,
            callee: true,
            suspends,
            depth: 0,
        };
        self.walk(ast, &search, expr, 0) == Walk::Clean
    }

    /// Evaluates `expr` in order in search of the read, and replaces the
    /// read if every expression that runs before it allows the move.
    /// Expressions that may not run are not searched. Ancestors of a
    /// replaced read are compressed again, as the traversal would compress
    /// them with the new child.
    ///
    /// `flags` describe how the value of `expr` is used, so the compressed
    /// ancestors and the moved value use the context that the traversal
    /// would have given them.
    fn walk(&mut self, ast: &mut Ast<'_>, search: &Search, expr: Expr, flags: Flags) -> Walk {
        // A walk for several reads goes on after a replaced read, and
        // compresses `expr` again once.
        let mut found = false;
        self.collapse_depth += 1;
        let mut walk = self.walk_expr(ast, search, expr, flags, &mut found);
        if found {
            walk = Walk::Found(self.recompress(ast, expr, flags));
        }
        self.collapse_depth -= 1;
        walk
    }

    /// Walks `expr` for `walk`. A walk for several reads sets `found` when it
    /// replaced a read in a child of `expr`.
    fn walk_expr(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        flags: Flags,
        found: &mut bool,
    ) -> Walk {
        if let Some(value) = self.found(ast, search, expr) {
            let value = self.move_unnamed(ast, value, expr);
            return Walk::Found(Some(self.compress_moved(ast, value, flags)));
        }
        let several = matches!(search.target, Some(Target::Pure));
        // Walks a child that always runs, and applies its replacement.
        macro_rules! visit {
            ($child:expr, $new:ident => $apply:expr) => {
                visit!(@walk, $child, $new => $apply);
            };
            // A callee, a tag, or a `typeof` operand, where a sequence or a
            // conditional must not become a bare reference.
            (reference $child:expr, $new:ident => $apply:expr) => {
                visit!(@walk_reference, $child, $new => $apply);
            };
            (@$method:ident, $child:expr, $new:ident => $apply:expr) => {
                let child = $child;
                let child_flags = booleans::child_flags(ast, expr, flags, child);
                match self.$method(ast, search, child, child_flags) {
                    Walk::Found(replacement) => {
                        if let Some($new) = replacement {
                            $apply;
                        }
                        if !several {
                            return Walk::Found(self.recompress(ast, expr, flags));
                        }
                        *found = true;
                    }
                    // A value without effects moves past effects.
                    Walk::Clean => {}
                    Walk::Dirty if !search.strict => {}
                    _ => return Walk::Fail,
                }
            };
        }
        // An effect before later children.
        macro_rules! effect {
            () => {
                if search.strict {
                    return Walk::Fail;
                }
            };
        }
        // A child that may not run. It is not searched.
        macro_rules! maybe {
            ($child:expr) => {
                if search.strict && !self.is_clean(ast, $child, search.suspends) {
                    return Walk::Fail;
                }
            };
        }
        // Call arguments, which run in order.
        macro_rules! arguments {
            ($arguments:expr) => {
                let arguments = $arguments;
                for id in arguments.iter() {
                    match ast.argument_data(ast.get_node_in_sub_range(id)) {
                        ArgumentData::Expr(argument) => {
                            visit!(argument, new => arguments.replace_slot(ast, id, Argument::Expr(new)));
                        }
                        // Spread runs the iterator protocol.
                        ArgumentData::SpreadElement(spread) => {
                            visit!(spread.argument(ast), new => spread.set_argument(ast, new));
                            effect!();
                        }
                    }
                }
            };
        }
        match ast.expr_data(expr) {
            ExprData::IdentifierReference(_) => {
                let collapse = &self.candidates.collapse;
                return if collapse.stable.contains(expr.node_id())
                    || !search.suspends && collapse.captured.contains(expr.node_id())
                {
                    Walk::Clean
                } else {
                    Walk::Dirty
                };
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => return Walk::Clean,
            ExprData::ParenthesizedExpression(parenthesized) => {
                visit!(parenthesized.expression(ast), new => parenthesized.set_expression(ast, new));
            }
            ExprData::SequenceExpression(sequence) => {
                let expressions = sequence.expressions(ast);
                for id in expressions.iter() {
                    let item = ast.get_node_in_sub_range(id);
                    visit!(item, new => expressions.replace_slot(ast, id, new));
                }
            }
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Delete => return Walk::Dirty,
                UnaryOperator::Typeof => {
                    // `typeof` does not throw for an undeclared name, which
                    // the value would read.
                    if self.refuses(ast, search, unary.argument(ast), |value| {
                        matches!(
                            ast.expr_data(skip_parentheses(ast, value.value)),
                            ExprData::IdentifierReference(_)
                        )
                    }) {
                        return Walk::Fail;
                    }
                    visit!(reference unary.argument(ast), new => unary.set_argument(ast, new));
                }
                UnaryOperator::Void | UnaryOperator::LogicalNot => {
                    visit!(unary.argument(ast), new => unary.set_argument(ast, new));
                }
                // Numeric conversion can call `valueOf`.
                UnaryOperator::Negate | UnaryOperator::Positive | UnaryOperator::BitwiseNot => {
                    visit!(unary.argument(ast), new => unary.set_argument(ast, new));
                    if Value::of(ast, expr).is_none() {
                        return Walk::Dirty;
                    }
                }
            },
            ExprData::BinaryExpression(binary) => {
                visit!(binary.left(ast), new => binary.set_left(ast, new));
                visit!(binary.right(ast), new => binary.set_right(ast, new));
                // Other operators convert their operands.
                if !matches!(
                    binary.operator(ast),
                    BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual
                ) && Value::of(ast, expr).is_none()
                {
                    return Walk::Dirty;
                }
            }
            ExprData::LogicalExpression(logical) => {
                visit!(logical.left(ast), new => logical.set_left(ast, new));
                maybe!(logical.right(ast));
            }
            ExprData::ConditionalExpression(conditional) => {
                visit!(conditional.test(ast), new => conditional.set_test(ast, new));
                maybe!(conditional.consequent(ast));
                maybe!(conditional.alternate(ast));
            }
            ExprData::AssignmentExpression(assignment) => {
                let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(assignment.left(ast))
                else {
                    return Walk::Dirty;
                };
                let compound = assignment.operator(ast) != AssignmentOperator::Assign;
                match ast.simple_assignment_target_data(target) {
                    // A compound assignment reads the target first.
                    SimpleAssignmentTargetData::IdentifierReference(_) => {
                        if compound {
                            effect!();
                        }
                    }
                    SimpleAssignmentTargetData::MemberExpression(member) => {
                        // Like terser, `a = b; a.c = d` keeps its form.
                        if self.refuses(ast, search, member.object(ast), |value| {
                            assigns_identifier(ast, value.value)
                        }) {
                            return Walk::Fail;
                        }
                        visit!(member.object(ast), new => member.set_object(ast, new));
                        if member.computed(ast)
                            && let PropertyKeyData::Expr(key) =
                                ast.property_key_data(member.property(ast))
                        {
                            visit!(key, new => member.set_property(ast, PropertyKey::Expr(new)));
                        }
                        if compound {
                            effect!();
                        }
                    }
                    _ => return Walk::Dirty,
                }
                // The right side of a logical assignment may not run.
                if matches!(
                    assignment.operator(ast),
                    AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::NullishAssign
                ) {
                    maybe!(assignment.right(ast));
                } else {
                    visit!(assignment.right(ast), new => assignment.set_right(ast, new));
                }
                return Walk::Dirty;
            }
            ExprData::MemberExpression(member) => {
                // An optional link is in a chain, which is walked separately.
                if member.optional(ast) {
                    return Walk::Dirty;
                }
                visit!(member.object(ast), new => member.set_object(ast, new));
                if member.computed(ast)
                    && let PropertyKeyData::Expr(key) = ast.property_key_data(member.property(ast))
                {
                    visit!(key, new => member.set_property(ast, PropertyKey::Expr(new)));
                }
                // A static property of a standard global object, such as
                // `Object.assign`, is data.
                if !member.computed(ast)
                    && self
                        .candidates
                        .collapse
                        .namespaces
                        .contains(skip_parentheses(ast, member.object(ast)).node_id())
                {
                    return Walk::Clean;
                }
                // A getter can run.
                return Walk::Dirty;
            }
            ExprData::CallExpression(call) => {
                if call.optional(ast) {
                    return Walk::Dirty;
                }
                let callee = call.callee(ast);
                // A `super` call evaluates its arguments first.
                if !matches!(ast.expr_data(callee), ExprData::Super(_)) {
                    if self.refuses(ast, search, callee, |value| !value.callee) {
                        return Walk::Fail;
                    }
                    visit!(reference callee, new => call.set_callee(ast, new));
                }
                arguments!(call.arguments(ast));
                return Walk::Dirty;
            }
            ExprData::NewExpression(new_expression) => {
                visit!(new_expression.callee(ast), new => new_expression.set_callee(ast, new));
                arguments!(new_expression.arguments(ast));
                return Walk::Dirty;
            }
            ExprData::ChainExpression(chain) => {
                // The parts before the first optional link always run.
                let mut node = chain.expression(ast);
                let mut head = None;
                loop {
                    match ast.expr_data(node) {
                        ExprData::MemberExpression(member) => {
                            if member.optional(ast) {
                                head = Some(node);
                            }
                            node = member.object(ast);
                        }
                        ExprData::CallExpression(call) => {
                            if call.optional(ast) {
                                head = Some(node);
                            }
                            node = call.callee(ast);
                        }
                        _ => break,
                    }
                }
                match head.map(|head| ast.expr_data(head)) {
                    Some(ExprData::MemberExpression(member)) => {
                        visit!(member.object(ast), new => member.set_object(ast, new));
                    }
                    Some(ExprData::CallExpression(call)) => {
                        let callee = call.callee(ast);
                        if self.refuses(ast, search, callee, |value| !value.callee) {
                            return Walk::Fail;
                        }
                        visit!(reference callee, new => call.set_callee(ast, new));
                    }
                    _ => {}
                }
                return Walk::Dirty;
            }
            ExprData::TaggedTemplateExpression(tagged) => {
                let tag = tagged.tag(ast);
                if self.refuses(ast, search, tag, |value| !value.callee) {
                    return Walk::Fail;
                }
                visit!(reference tag, new => tagged.set_tag(ast, new));
                let expressions = tagged.quasi(ast).expressions(ast);
                for id in expressions.iter() {
                    let item = ast.get_node_in_sub_range(id);
                    visit!(item, new => expressions.replace_slot(ast, id, new));
                }
                return Walk::Dirty;
            }
            ExprData::TemplateLiteral(template) => {
                let expressions = template.expressions(ast);
                for id in expressions.iter() {
                    let item = ast.get_node_in_sub_range(id);
                    visit!(item, new => expressions.replace_slot(ast, id, new));
                    // `ToString` can call user code.
                    if Value::of(ast, ast.get_node_in_sub_range(id)).is_none() {
                        effect!();
                    }
                }
            }
            ExprData::ArrayExpression(array) => {
                let elements = array.elements(ast);
                for id in elements.iter() {
                    let Some(element) = ast.get_node_in_sub_range(id) else {
                        continue;
                    };
                    match ast.argument_data(element) {
                        ArgumentData::Expr(element) => {
                            visit!(element, new => elements.replace_slot(ast, id, Some(Argument::Expr(new))));
                        }
                        ArgumentData::SpreadElement(spread) => {
                            visit!(spread.argument(ast), new => spread.set_argument(ast, new));
                            effect!();
                        }
                    }
                }
            }
            ExprData::ObjectExpression(object) => {
                for id in object.properties(ast).iter() {
                    match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                        ObjectPropertyKindData::ObjectProperty(property) => {
                            if let PropertyKeyData::Expr(key) =
                                ast.property_key_data(property.key(ast))
                            {
                                visit!(key, new => property.set_key(ast, PropertyKey::Expr(new)));
                                // `ToPropertyKey` can call user code.
                                if Value::of(ast, key).is_none() {
                                    effect!();
                                }
                            }
                            visit!(property.value(ast), new => {
                                property.set_value(ast, new);
                                property.set_shorthand(ast, false);
                            });
                        }
                        // Spread runs getters.
                        ObjectPropertyKindData::SpreadElement(spread) => {
                            visit!(spread.argument(ast), new => spread.set_argument(ast, new));
                            effect!();
                        }
                    }
                }
            }
            ExprData::AwaitExpression(await_expression) => {
                visit!(await_expression.argument(ast), new => await_expression.set_argument(ast, new));
                return Walk::Dirty;
            }
            ExprData::YieldExpression(yield_expression) => {
                if let Some(argument) = yield_expression.argument(ast) {
                    visit!(argument, new => yield_expression.set_argument(ast, Some(new)));
                }
                return Walk::Dirty;
            }
            _ => return Walk::Dirty,
        }
        Walk::Clean
    }

    /// The value that replaces `expr` if it is a read that `search` finds.
    /// A walk for several reads finds each read once. A value that would
    /// nest more than `MAX_DEPTH` expressions deep at the read stays, so
    /// that a long chain of moves does not nest too deeply for a parser.
    fn found(&mut self, ast: &Ast<'_>, search: &Search, expr: Expr) -> Option<Expr> {
        let depth = self.collapse_depth;
        let fits = |value: &Search| depth + value.depth <= MAX_DEPTH;
        if !matches!(search.target, Some(Target::Pure)) {
            return (search.matches(ast, expr) && fits(search)).then_some(search.value);
        }
        if !matches!(ast.expr_data(expr), ExprData::IdentifierReference(_)) {
            return None;
        }
        let pure = &mut self.collapse_pure;
        if !pure
            .reads
            .get(&expr.node_id())
            .is_some_and(|(value, _)| fits(value))
        {
            return None;
        }
        let (value, key) = pure.reads.remove(&expr.node_id())?;
        pure.moved.push(key);
        Some(value.value)
    }

    /// Whether `expr`, which can be in parentheses, is a read that `search`
    /// finds and whose value `refuse` keeps out of its position. A walk for
    /// several reads keeps that read and goes on.
    fn refuses(
        &mut self,
        ast: &Ast<'_>,
        search: &Search,
        expr: Expr,
        refuse: impl Fn(&Search) -> bool,
    ) -> bool {
        let expr = skip_parentheses(ast, expr);
        if !matches!(search.target, Some(Target::Pure)) {
            return search.matches(ast, expr) && refuse(search);
        }
        let pure = &mut self.collapse_pure.reads;
        if pure
            .get(&expr.node_id())
            .is_some_and(|(value, _)| refuse(value))
        {
            pure.remove(&expr.node_id());
        }
        false
    }

    /// Walks a callee, a tag, or a `typeof` operand. The traversal removed
    /// its reference position mark, so the walk marks it again for the
    /// compression of its replaced read: `(0, a.b)()` keeps the `0` that
    /// keeps `this` undefined.
    fn walk_reference(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        flags: Flags,
    ) -> Walk {
        self.mark_reference_position(ast, expr);
        let walk = self.walk(ast, search, expr, flags);
        self.reference_positions
            .remove(skip_parentheses(ast, expr).node_id());
        walk
    }

    /// Compresses a value that moved to a position with `flags` again, with
    /// the operands whose context changed, as the traversal would have
    /// compressed it there. Moved values come from positions whose value is
    /// used, so only the operands that the new context reaches change.
    pub(super) fn compress_moved(&mut self, ast: &mut Ast<'_>, expr: Expr, flags: Flags) -> Expr {
        if Context::at(ast, expr, flags).flags() == 0 {
            return expr;
        }
        let operand = |this: &mut Self, ast: &mut Ast<'_>, child: Expr| {
            let child_flags = booleans::child_flags(ast, expr, flags, child);
            if child_flags == booleans::child_flags(ast, expr, 0, child) {
                return None;
            }
            let new = this.compress_moved(ast, child, child_flags);
            (new != child).then_some(new)
        };
        match ast.expr_data(expr) {
            ExprData::ConditionalExpression(conditional) => {
                if let Some(new) = operand(self, ast, conditional.consequent(ast)) {
                    conditional.set_consequent(ast, new);
                }
                if let Some(new) = operand(self, ast, conditional.alternate(ast)) {
                    conditional.set_alternate(ast, new);
                }
            }
            ExprData::LogicalExpression(logical) => {
                if let Some(new) = operand(self, ast, logical.left(ast)) {
                    logical.set_left(ast, new);
                }
                if let Some(new) = operand(self, ast, logical.right(ast)) {
                    logical.set_right(ast, new);
                }
            }
            ExprData::SequenceExpression(sequence) => {
                let expressions = sequence.expressions(ast);
                if let Some(id) = expressions.iter().next_back()
                    && let Some(new) = operand(self, ast, ast.get_node_in_sub_range(id))
                {
                    expressions.replace_slot(ast, id, new);
                }
            }
            // The operand of `!` has the same context everywhere.
            _ => {}
        }
        let context = Context::at(ast, expr, flags);
        self.compress_expr(ast, expr, context).unwrap_or(expr)
    }

    /// Compresses an expression whose child was replaced, as its exit hooks
    /// would. Returns the expression that replaces it, if any.
    pub(super) fn recompress(
        &mut self,
        ast: &mut Ast<'_>,
        expr: Expr,
        flags: Flags,
    ) -> Option<Expr> {
        match ast.expr_data(expr) {
            ExprData::BinaryExpression(binary) => self.compress_binary(ast, binary),
            ExprData::MemberExpression(member) if self.options.properties => {
                super::properties::member(ast, member);
            }
            _ => {}
        }
        let context = Context::at(ast, expr, flags);
        let replacement = self.compress_expr(ast, expr, context);
        self.keep_unnamed(ast, expr, replacement)
    }
}

/// Whether a value in `span` keeps its comments only where it is: a
/// comment is in `span`, or a `/* #__PURE__ */` or
/// `/* #__NO_SIDE_EFFECTS__ */` annotation comes directly before `start`,
/// the start of the statement or item that the move removes. The code
/// generator prints each comment before the first node that starts after
/// it, so these comments would print in front of the target.
fn has_comments(ast: &Ast<'_>, span: Span, start: u32) -> bool {
    let comments = ast.comments();
    let first = comments.partition_point(|comment| comment.span.start < span.start);
    if comments
        .get(first)
        .is_some_and(|comment| comment.span.end <= span.end)
    {
        return true;
    }
    // The comments directly before `start`, with only white space between.
    let source = ast.source();
    let mut end = start;
    for comment in comments[..comments.partition_point(|comment| comment.span.end <= start)]
        .iter()
        .rev()
    {
        let gap = source.get(comment.span.end as usize..end as usize);
        if !gap.is_some_and(|gap| gap.chars().all(char::is_whitespace)) {
            break;
        }
        if comment.kind == CommentKind::Block
            && matches!(
                ast.get_utf8(comment.value(source.as_bytes())).trim(),
                "@__PURE__" | "#__PURE__" | "@__NO_SIDE_EFFECTS__" | "#__NO_SIDE_EFFECTS__"
            )
        {
            return true;
        }
        end = comment.span.start;
    }
    false
}

/// Whether a `/* #__PURE__ */` or `/* #__NO_SIDE_EFFECTS__ */` annotation
/// is in `span`, as the code generator recognizes it.
pub(super) fn has_annotation(ast: &Ast<'_>, span: Span) -> bool {
    let comments = ast.comments();
    let first = comments.partition_point(|comment| comment.span.start < span.start);
    comments[first..]
        .iter()
        .take_while(|comment| comment.span.end <= span.end)
        .any(|comment| {
            comment.kind == CommentKind::Block
                && matches!(
                    ast.get_utf8(comment.value(ast.source().as_bytes())).trim(),
                    "@__PURE__" | "#__PURE__" | "@__NO_SIDE_EFFECTS__" | "#__NO_SIDE_EFFECTS__"
                )
        })
}

/// Whether a statement can hold a value that its later items read: a
/// declaration of more than one name, or a block that the list merges.
fn has_items(ast: &Ast<'_>, statement: Stmt, blocks: bool) -> bool {
    match ast.stmt_data(statement) {
        StmtData::Declaration(declaration) => matches!(ast.decl_data(declaration),
            DeclData::VariableDeclaration(declaration) if declaration.declarators(ast).len() > 1),
        StmtData::BlockStatement(_) => blocks,
        _ => false,
    }
}

/// Whether the left side of a `for`-`in` or `for`-`of` loop is evaluated in
/// the scope of the statement list: an assignment target, or a `var`
/// declaration without initializer.
fn is_plain_loop_left(ast: &Ast<'_>, left: ForStatementLeftData) -> bool {
    match left {
        ForStatementLeftData::AssignmentTarget(_) => true,
        ForStatementLeftData::VariableDeclaration(declaration) => {
            declaration.kind(ast) == VariableKind::Var
                && declaration
                    .declarators(ast)
                    .iter()
                    .all(|id| ast.get_node_in_sub_range(id).init(ast).is_none())
        }
    }
}

/// Whether `expr` assigns the value of an identifier.
fn assigns_identifier(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(skip_parentheses(ast, expr)), ExprData::AssignmentExpression(assignment)
    if matches!(
        ast.expr_data(skip_parentheses(ast, assignment.right(ast))),
        ExprData::IdentifierReference(_)
    ))
}

/// Whether `expr` is a member reference, which a call would use as `this`.
fn is_member(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        ast.expr_data(skip_parentheses(ast, expr)),
        ExprData::MemberExpression(_) | ExprData::ChainExpression(_)
    )
}

/// The most expressions that may enclose a moved value and the expressions
/// in it, counted from a statement, so that a long chain of moves, as in
/// `var b = f(a), c = f(b), ...`, does not become expressions nested too
/// deeply for a parser. The chain goes on from the value that stays.
const MAX_DEPTH: u32 = 256;

/// The number of expressions in the longest path of nested expressions in
/// `expr`, outside nested functions and classes.
fn nesting(ast: &Ast<'_>, expr: Expr) -> u32 {
    let mut counter = Nesting {
        ast,
        depth: 0,
        max: 0,
    };
    counter.visit_expr(expr);
    counter.max
}

struct Nesting<'a, 'b> {
    ast: &'b Ast<'a>,
    depth: u32,
    max: u32,
}

impl<'a> Visit<'a> for Nesting<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_expr(&mut self, node: Expr) {
        self.depth += 1;
        self.max = self.max.max(self.depth);
        // Deeper expressions cannot change whether a value fits.
        if self.depth <= MAX_DEPTH {
            node.visit_children_with(self);
        }
        self.depth -= 1;
    }

    fn visit_function(&mut self, _node: Function) {}

    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}

    fn visit_class(&mut self, _node: Class) {}
}

/// Whether `expr` has an `await` or a `yield` outside nested functions.
fn suspends(ast: &Ast<'_>, expr: Expr) -> bool {
    let mut finder = Suspends { ast, found: false };
    expr.visit_with(&mut finder);
    finder.found
}

struct Suspends<'a, 'b> {
    ast: &'b Ast<'a>,
    found: bool,
}

impl<'a> Visit<'a> for Suspends<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_function(&mut self, _node: Function) {}

    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}

    fn visit_await_expression(&mut self, _node: AwaitExpression) {
        self.found = true;
    }

    fn visit_yield_expression(&mut self, _node: YieldExpression) {
        self.found = true;
    }
}

/// Applies the moves of a scan to the declarations and expression statements
/// that held the moved values, and returns the list without removed
/// statements.
fn rebuild(ast: &mut Ast<'_>, buffers: &mut Buffers) -> SubRange<Stmt> {
    let mut start = 0;
    while start < buffers.items.len() {
        let owner = buffers.owners[start];
        let mut end = start;
        while end < buffers.items.len() && buffers.owners[end] == owner {
            end += 1;
        }
        let items = &buffers.items[start..end];
        if items.iter().any(Option::is_none)
            && let Some(statement) = buffers.statements[owner]
        {
            let kept = items.iter().flatten().copied();
            match ast.stmt_data(statement) {
                StmtData::Declaration(declaration) => {
                    let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration)
                    else {
                        unreachable!();
                    };
                    let declarators: Vec<_> = kept
                        .map(|item| match item {
                            Item::Declarator(declarator) => declarator,
                            Item::Expr(_) => unreachable!(),
                        })
                        .collect();
                    // Records of hoisted names read the declarators.
                    let range = ast.add_sub_range(declarators.iter().copied());
                    declaration.set_declarators(ast, range);
                    if declarators.is_empty() {
                        buffers.statements[owner] = None;
                    }
                }
                StmtData::ExpressionStatement(expression_statement) => {
                    let expressions: Vec<_> = kept
                        .map(|item| match item {
                            Item::Expr(expr) => expr,
                            Item::Declarator(_) => unreachable!(),
                        })
                        .collect();
                    if expressions.is_empty() {
                        buffers.statements[owner] = None;
                    } else {
                        let expression = statements::sequence(ast, &expressions);
                        expression_statement.set_expression(ast, expression);
                    }
                }
                _ => unreachable!(),
            }
        }
        start = end;
    }
    ast.add_sub_range(buffers.statements.iter().flatten().copied())
}
