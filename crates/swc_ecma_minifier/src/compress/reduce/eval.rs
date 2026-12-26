//! Constant expression and single-return call evaluation during reduction.
//!
//! Evaluates expressions over known local constants and folds calls to
//! single-return functions whose arguments are all constant.
//!
//! ```js
//! // Before
//! function f() {
//!   function add(a, b) {
//!     return a + b;
//!   }
//!   return add(1, 2);
//! }
//!
//! // After
//! function f() {
//!   return 3;
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, ArrowFunctionBodyData, ArrowFunctionExpression, Ast, BinaryOperator,
    CallExpression, Expr, ExprData, FormalParameterItemData, FormalParameterPatternData,
    FormalParameters, Function, FunctionType, LogicalOperator, MemberExpression, NodeId, NodeKind,
    NodeKindData, ReturnStatement, ScopeId, Stmt, StmtData, SubRange, SymbolId, UnaryOperator,
};
use swc_next_ecma_semantic::{SymbolFlags, scope::ScopeKind};

use super::{
    Context, Declarations, Reduction,
    declarations::{DECL_TAG_FUNCTION, DECL_TAG_MASK},
};
use crate::{
    compress::{
        effects::may_have_side_effects,
        function_context::ContextCheck,
        iife,
        inline::noinline,
        order::Extent,
        quoted_length, substitution_length,
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

pub(super) const MAX_CALL_CONSTANT_DEPTH: u8 = 4;

/// Lazily built index of eligible local function declarations and callee
/// identifier nodes whose calls may fold to constants (`call_constant` /
/// `call_may_become_constant`).
pub(super) struct ConstantCalls {
    /// Non-optional `IdentifierReference` callee nodes whose target is an
    /// eligible local function declaration or a movable non-function binding.
    callees: IdSet<NodeId>,
    /// Symbols of local function declarations that passed cheap shape checks
    /// (and have not been rejected by `uses_function_context`).
    inlinable_symbols: IdSet<SymbolId>,
    /// Lazily verified `(params, returned_expr)` for symbols in
    /// `inlinable_symbols` that have passed `uses_function_context`.
    inlinable_functions: FxHashMap<SymbolId, (FormalParameters, Option<Expr>)>,
    /// Number of `Reduction::record_candidates` already synced into `callees`
    /// and `inlinable_symbols` while `has_record_candidates` is true.
    records_synced: usize,
}

#[derive(Default)]
pub(super) enum ConstantCallsState {
    #[default]
    Uninit,
    Empty {
        records_synced: usize,
    },
    Some(Box<ConstantCalls>),
}

/// Classification of a non-optional `CallExpression` whose callee may fold to
/// a constant.
pub(super) enum PotentialConstantCall {
    /// Direct call to an identifier callee in `ConstantCalls::callees`.
    Ident(NodeId),
    /// Direct inlinable IIFE call (`(function(...) { return ... })(...)`).
    Iife(FormalParameters, Option<Expr>),
}

/// A function that is not async or a generator.
#[derive(Clone, Copy)]
pub(super) enum Callee {
    Function(Function),
    Arrow(ArrowFunctionExpression),
}

impl Callee {
    pub(super) fn node_id(self) -> NodeId {
        match self {
            Self::Function(function) => function.node_id(),
            Self::Arrow(arrow) => arrow.node_id(),
        }
    }
}

/// Result of single-pass constant evaluation.
pub(super) enum Eval<'a> {
    /// The expression evaluates to a constant now.
    Constant(Value<'a>),
    /// The expression is not constant yet, but may become constant when more
    /// bindings are inlined.
    Pending,
    /// The expression is not constant and can never become constant.
    Never,
}

/// Zero-cost abstraction for optional `decide_branches` subexpression memoization
/// inside `Reduction::eval_cached`.
trait EvalCache: Copy {
    fn contains_never(self, node: NodeId) -> bool;
    fn contains_pending(self, node: NodeId) -> bool;
}

#[derive(Clone, Copy)]
struct NoCache;

impl EvalCache for NoCache {
    #[inline(always)]
    fn contains_never(self, _node: NodeId) -> bool {
        false
    }

    #[inline(always)]
    fn contains_pending(self, _node: NodeId) -> bool {
        false
    }
}

impl EvalCache for &super::dead_code::BranchCache {
    #[inline(always)]
    fn contains_never(self, node: NodeId) -> bool {
        super::dead_code::BranchCache::contains_never(self, node)
    }

    #[inline(always)]
    fn contains_pending(self, node: NodeId) -> bool {
        super::dead_code::BranchCache::contains_pending(self, node)
    }
}

/// Result of checking a single-return function body in `build_constant_calls`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyConstness {
    /// Cannot evaluate to a constant.
    Never,
    /// Can become constant without depending on any inner call expression.
    Ready,
    /// Can become constant only if its inner call expression(s) can.
    HasCall,
}

impl Reduction {
    /// A decided `if` or newly unreachable statement can leave a short function
    /// body with a single live return. Inspect only affected function scopes,
    /// promote each such body once, update the constant-call index, and queue
    /// only the enclosing scopes of newly eligible call sites for rechecking.
    #[cold]
    #[inline(never)]
    pub(super) fn resolve_returns(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
        if_start: usize,
        has_unreachable: bool,
    ) -> bool {
        let semantic = context.semantic;
        if !has_unreachable {
            self.decided_if_starts[if_start..].sort_unstable();
        }
        let new_if_starts = &self.decided_if_starts[if_start..];
        let mut resolved_symbols: Vec<(NodeId, SymbolId, Option<Expr>)> = Vec::new();
        let mut resolved_anons: Vec<NodeId> = Vec::new();
        let mut added = false;

        let simple_params = |params: FormalParameters| {
            params.rest(ast).is_none()
                && params.items(ast).iter().all(|id| {
                    matches!(
                        ast.formal_parameter_item_data(ast.get_node_in_sub_range(id)),
                        FormalParameterItemData::FormalParameter(param)
                            if matches!(
                                ast.formal_parameter_pattern_data(param.pattern(ast)),
                                FormalParameterPatternData::BindingIdentifier(_)
                            )
                    )
                })
        };

        for scope in semantic.scopes() {
            if scope.kind != ScopeKind::Function {
                continue;
            }
            let node = scope.node;
            if self
                .reduced_returns
                .as_deref()
                .is_some_and(|map| map.contains_key(&node))
            {
                continue;
            }
            if !has_unreachable {
                let extent = context.order.extent(node);
                let next = new_if_starts.partition_point(|&start| start < extent.start);
                if new_if_starts
                    .get(next)
                    .is_none_or(|&start| start >= extent.end)
                {
                    continue;
                }
            }
            let (params, value, declared_symbol) = match ast.kind_data(node) {
                NodeKindData::Function(function) => {
                    if function.r#async(ast) || function.generator(ast) {
                        continue;
                    }
                    let body = function.body(ast);
                    let stmts = body.body(ast);
                    if !(1..=4).contains(&stmts.len()) || !body.directives(ast).is_empty() {
                        continue;
                    }
                    let first = stmts.get_node(ast, 0).unwrap();
                    match ast.node_kind(first.node_id()) {
                        NodeKind::IfStatement => {}
                        NodeKind::ReturnStatement if stmts.len() > 1 => {}
                        _ => continue,
                    }
                    let Some(Some(ret)) = self.live_return(ast, stmts) else {
                        continue;
                    };
                    let value = ret.argument(ast);
                    let params = function.params(ast);
                    if function.function_type(ast) == FunctionType::FunctionDeclaration {
                        let Some(id) = function.id(ast) else {
                            continue;
                        };
                        let binding = id.node_id();
                        let Some(symbol) = semantic.symbol_of(binding) else {
                            continue;
                        };
                        let Some(idx) = declarations.function_index(symbol) else {
                            continue;
                        };
                        let (rec_binding, rec_fn, param_list) = declarations.function_list[idx];
                        if rec_binding != binding
                            || rec_fn.is_none_or(|f| f.node_id() != node)
                            || !param_list.all_simple(&declarations.param_symbols)
                        {
                            continue;
                        }
                        declarations
                            .wrapper_functions
                            .push((binding, function, param_list, value));
                        (params, value, Some((binding, symbol)))
                    } else if function.id(ast).is_none()
                        && simple_params(params)
                        && !ContextCheck::blocks_inline_body(ast, false, params, value)
                    {
                        (params, value, None)
                    } else {
                        continue;
                    }
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    if arrow.r#async(ast) {
                        continue;
                    }
                    let ArrowFunctionBodyData::FunctionBody(body) =
                        ast.arrow_function_body_data(arrow.body(ast))
                    else {
                        continue;
                    };
                    let stmts = body.body(ast);
                    if !(1..=4).contains(&stmts.len()) || !body.directives(ast).is_empty() {
                        continue;
                    }
                    let first = stmts.get_node(ast, 0).unwrap();
                    match ast.node_kind(first.node_id()) {
                        NodeKind::IfStatement => {}
                        NodeKind::ReturnStatement if stmts.len() > 1 => {}
                        _ => continue,
                    }
                    let params = arrow.params(ast);
                    if !simple_params(params) {
                        continue;
                    }
                    let Some(Some(ret)) = self.live_return(ast, stmts) else {
                        continue;
                    };
                    let value = ret.argument(ast);
                    if ContextCheck::blocks_inline_body(ast, true, params, value) {
                        continue;
                    }
                    (params, value, None)
                }
                _ => continue,
            };
            self.reduced_returns
                .get_or_insert_with(Default::default)
                .insert(node, (params, value));
            if let Some((binding, symbol)) = declared_symbol {
                resolved_symbols.push((binding, symbol, value));
            } else {
                resolved_anons.push(node);
            }
            added = true;
        }
        if !added {
            return false;
        }
        self.queue_resolved_return_rechecks(
            ast,
            context,
            declarations,
            &resolved_symbols,
            &resolved_anons,
        );
        true
    }

    #[cold]
    #[inline(never)]
    fn queue_resolved_return_rechecks(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        resolved_symbols: &[(NodeId, SymbolId, Option<Expr>)],
        resolved_anons: &[NodeId],
    ) {
        let semantic = context.semantic;
        let mut new_extents: Vec<Extent> = Vec::new();
        let push_extent = |scope_id: ScopeId, extents: &mut Vec<Extent>| {
            let mut current = Some(scope_id);
            while let Some(id) = current {
                let scope = semantic.scope(id);
                if matches!(
                    scope.kind,
                    ScopeKind::Function
                        | ScopeKind::Class
                        | ScopeKind::StaticBlock
                        | ScopeKind::Module
                        | ScopeKind::Global
                ) {
                    let extent = context.order.extent(scope.node);
                    if extent.start != 0 {
                        if !extents.contains(&extent) {
                            extents.push(extent);
                        }
                        break;
                    }
                }
                current = scope.parent;
            }
        };

        // Fast incremental patch when only named functions resolved, none of
        // their uses sit inside a 1-statement wrapper, and `constant_calls` is
        // already built. Avoids rescanning all existing wrappers on cascades.
        let mut patched = false;
        if resolved_anons.is_empty() && !resolved_symbols.is_empty() {
            let has_dynamic = !context.dynamic.is_empty();
            let mut can_patch =
                matches!(self.constant_calls.get_mut(), ConstantCallsState::Some(_));
            if can_patch {
                let empty = IdSet::default();
                let mut eligible = Vec::with_capacity(resolved_symbols.len());
                for &(binding, symbol, value) in resolved_symbols {
                    let constness = match value {
                        Some(expr) => {
                            let ConstantCallsState::Some(cc) = self.constant_calls.get_mut() else {
                                unreachable!()
                            };
                            let inlinable = std::mem::take(&mut cc.inlinable_symbols);
                            let res =
                                self.body_constness(ast, context, expr, Some((&inlinable, &empty)));
                            if let ConstantCallsState::Some(cc) = self.constant_calls.get_mut() {
                                cc.inlinable_symbols = inlinable;
                            }
                            res
                        }
                        None => BodyConstness::Ready,
                    };
                    if constness == BodyConstness::HasCall {
                        can_patch = false;
                        break;
                    }
                    if constness == BodyConstness::Never {
                        continue;
                    }
                    if !context.in_function.contains(symbol)
                        || context.not_read_only.contains(symbol)
                        || semantic.uses(symbol).is_empty()
                    {
                        continue;
                    }
                    let flags = semantic.symbol_flags(symbol);
                    if !flags.contains(SymbolFlags::FUNCTION)
                        || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                        || (has_dynamic && context.dynamic.contains(semantic, symbol))
                        || semantic.declaration_ids(symbol).len() != 1
                    {
                        continue;
                    }
                    let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
                    if declaration.node != binding
                        || !matches!(
                            semantic.scope(declaration.scope).kind,
                            ScopeKind::Function | ScopeKind::FunctionBody
                        )
                    {
                        continue;
                    }
                    // If a caller is a 1-statement function declaration or a
                    // previously reduced wrapper, its constness may now become
                    // Ready and needs a full `ConstantCalls` rebuild.
                    for &use_id in semantic.uses(symbol) {
                        let reference = semantic.reference(use_id);
                        if reference.symbol == Some(symbol)
                            && declarations.callees.contains(reference.node)
                        {
                            let mut sid = Some(reference.scope);
                            while let Some(id) = sid {
                                let scope = semantic.scope(id);
                                if scope.kind == ScopeKind::Function {
                                    if let NodeKindData::Function(f) = ast.kind_data(scope.node)
                                        && (f.body(ast).body(ast).len() == 1
                                            || self
                                                .reduced_returns
                                                .as_deref()
                                                .is_some_and(|map| map.contains_key(&scope.node)))
                                    {
                                        can_patch = false;
                                    }
                                    break;
                                }
                                sid = scope.parent;
                            }
                            if !can_patch {
                                break;
                            }
                        }
                    }
                    if !can_patch {
                        break;
                    }
                    eligible.push(symbol);
                }
                if can_patch {
                    if let ConstantCallsState::Some(cc) = self.constant_calls.get_mut() {
                        for symbol in eligible {
                            cc.inlinable_symbols.insert(symbol);
                            for &use_id in semantic.uses(symbol) {
                                let reference = semantic.reference(use_id);
                                if reference.symbol == Some(symbol)
                                    && declarations.callees.contains(reference.node)
                                {
                                    cc.callees.insert(reference.node);
                                    push_extent(reference.scope, &mut new_extents);
                                }
                            }
                        }
                    }
                    patched = true;
                }
            }
        }

        if !patched {
            let prev_inlinable = match self.constant_calls.get_mut() {
                ConstantCallsState::Some(cc) => std::mem::take(&mut cc.inlinable_symbols),
                _ => IdSet::default(),
            };
            *self.constant_calls.get_mut() = ConstantCallsState::Uninit;
            self.ensure_constant_calls(ast, context, declarations);

            if let ConstantCallsState::Some(cc) = self.constant_calls.get_mut() {
                for symbol in cc.inlinable_symbols.iter() {
                    if prev_inlinable.contains(symbol) {
                        continue;
                    }
                    for &use_id in semantic.uses(symbol) {
                        let reference = semantic.reference(use_id);
                        if reference.symbol == Some(symbol)
                            && declarations.callees.contains(reference.node)
                        {
                            push_extent(reference.scope, &mut new_extents);
                        }
                    }
                }
            }
            for &node in resolved_anons {
                if let Some(parent) = semantic
                    .scope_of(node)
                    .and_then(|id| semantic.scope(id).parent)
                {
                    push_extent(parent, &mut new_extents);
                }
            }
        }

        for extent in new_extents {
            if !self.recheck_extents.contains(&extent) {
                self.recheck_extents.push(extent);
            }
        }
        if context.options.reduce_vars && self.inline_ran && !self.recheck_extents.is_empty() {
            self.recollect_inline_candidates_in_extents(ast, context, declarations);
        }
    }

    /// Follow only decided tests. Any other live statement can have effects
    /// or prevent the return from running. A block with no live statements
    /// falls through (`Some(None)`), unlike an unsupported block (`None`).
    fn live_return(&self, ast: &Ast<'_>, list: SubRange<Stmt>) -> Option<Option<ReturnStatement>> {
        let mut result = None;
        for id in list.iter() {
            let mut stmt = ast.get_node_in_sub_range(id);
            while !self.dead.contains(stmt.node_id()) {
                match ast.stmt_data(stmt) {
                    StmtData::IfStatement(branch) => {
                        if self.kept_tests.contains(stmt.node_id()) {
                            return None;
                        }
                        stmt = if *self.branches.get(&stmt.node_id())? {
                            branch.consequent(ast)
                        } else if let Some(other) = branch.alternate(ast) {
                            other
                        } else {
                            break;
                        };
                    }
                    StmtData::BlockStatement(block) if result.is_none() => {
                        result = self.live_return(ast, block.body(ast))?;
                        break;
                    }
                    StmtData::ReturnStatement(ret) if result.is_none() => {
                        result = Some(ret);
                        break;
                    }
                    _ => return None,
                }
            }
        }
        Some(result)
    }

    fn function_return(
        &self,
        ast: &Ast<'_>,
        function: Function,
    ) -> Option<(FormalParameters, Option<Expr>)> {
        let body = function.body(ast);
        if iife::is_empty_body(ast, body) {
            return Some((function.params(ast), None));
        }
        iife::returned_value(ast, body)
            .map(|value| (function.params(ast), Some(value)))
            .or_else(|| {
                self.reduced_returns
                    .as_deref()
                    .and_then(|map| map.get(&function.node_id()).copied())
            })
    }

    fn inlinable_callee(
        &self,
        ast: &Ast<'_>,
        callee: Expr,
    ) -> Option<(FormalParameters, Option<Expr>)> {
        iife::inlinable(ast, callee)
            .map(|(params, value)| (params, Some(value)))
            .or_else(|| {
                self.reduced_returns
                    .as_deref()
                    .and_then(|map| map.get(&callee.node_id()).copied())
            })
    }

    /// Classifies `call` if it is a non-optional call whose callee is an
    /// eligible local function declaration, a movable non-function binding, or
    /// an inlinable IIFE.
    #[inline]
    pub(super) fn classify_potential_constant_call(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> Option<PotentialConstantCall> {
        if call.optional(ast) {
            return None;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => {
                let callee_id = callee.node_id();
                self.is_candidate_callee(ast, context, declarations, callee_id)
                    .then_some(PotentialConstantCall::Ident(callee_id))
            }
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                let (params, value) = self.inlinable_callee(ast, callee)?;
                Some(PotentialConstantCall::Iife(params, value))
            }
            _ => None,
        }
    }

    /// Returns whether `callee_id` is in `ConstantCalls::callees`, initializing
    /// or syncing lazily.
    #[inline]
    pub(super) fn is_candidate_callee(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        callee_id: NodeId,
    ) -> bool {
        let state = self.constant_calls.borrow();
        let needs_sync = self.has_record_candidates;
        match &*state {
            ConstantCallsState::Some(cc)
                if !needs_sync || self.record_candidates.len() <= cc.records_synced =>
            {
                return cc.callees.contains(callee_id);
            }
            ConstantCallsState::Empty { records_synced }
                if !needs_sync || self.record_candidates.len() <= *records_synced =>
            {
                return false;
            }
            _ => {}
        }
        drop(state);
        self.is_candidate_callee_slow(ast, context, declarations, callee_id)
    }

    #[cold]
    #[inline(never)]
    fn is_candidate_callee_slow(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        callee_id: NodeId,
    ) -> bool {
        self.ensure_constant_calls(ast, context, declarations);
        match &*self.constant_calls.borrow() {
            ConstantCallsState::Some(cc) => cc.callees.contains(callee_id),
            _ => false,
        }
    }

    #[cold]
    #[inline(never)]
    fn ensure_constant_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let is_uninit = matches!(&*self.constant_calls.borrow(), ConstantCallsState::Uninit);
        if is_uninit {
            let built = self.build_constant_calls(ast, context, declarations);
            *self.constant_calls.borrow_mut() = built;
        } else {
            self.sync_constant_calls_records(ast, context, declarations);
        }
    }

    #[cold]
    #[inline(never)]
    fn build_constant_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> ConstantCallsState {
        let semantic = context.semantic;
        let has_dynamic = !context.dynamic.is_empty();
        let records_synced = if self.has_record_candidates {
            self.record_candidates.len()
        } else {
            0
        };
        let mut inlinable_symbols = IdSet::default();
        let mut callees = IdSet::default();
        let mut has_callees = false;
        let mut call_wrappers: Vec<(SymbolId, Expr)> = Vec::new();
        let mut call_wrapper_symbols = IdSet::default();

        let mut record_symbol_callees = |symbol: SymbolId, callees: &mut IdSet<NodeId>| {
            for &use_id in semantic.uses(symbol) {
                let reference = semantic.reference(use_id);
                if declarations.callees.contains(reference.node) && reference.symbol == Some(symbol)
                {
                    if !has_callees && ast.node_count() >= 512 {
                        *callees = IdSet::with_capacity(ast.node_count());
                    }
                    callees.insert(reference.node);
                    has_callees = true;
                }
            }
        };

        // Pass 1: reject non-constant bodies before touching `Semantic`, accept
        // call-free constant bodies directly, and defer call-containing bodies
        // to Pass 2 so wrappers around non-inlinable functions are rejected
        // without scanning their uses.
        for &(binding, _, _, returned_value) in &declarations.wrapper_functions {
            let constness = match returned_value {
                Some(value) => self.body_constness(ast, context, value, None),
                // An empty body, or a body that `resolve_returns` reduced.
                None => BodyConstness::Ready,
            };
            if constness == BodyConstness::Never {
                continue;
            }
            let Some(symbol) = semantic.symbol_of(binding) else {
                continue;
            };
            if !context.in_function.contains(symbol)
                || context.not_read_only.contains(symbol)
                || semantic.uses(symbol).is_empty()
            {
                continue;
            }
            let flags = semantic.symbol_flags(symbol);
            if !flags.contains(SymbolFlags::FUNCTION)
                || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || (has_dynamic && context.dynamic.contains(semantic, symbol))
                || semantic.declaration_ids(symbol).len() != 1
            {
                continue;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            if declaration.node != binding
                || !matches!(
                    semantic.scope(declaration.scope).kind,
                    ScopeKind::Function | ScopeKind::FunctionBody
                )
            {
                continue;
            }
            if constness == BodyConstness::Ready {
                inlinable_symbols.insert(symbol);
                record_symbol_callees(symbol, &mut callees);
            } else if let Some(value) = returned_value {
                call_wrapper_symbols.insert(symbol);
                call_wrappers.push((symbol, value));
            }
        }

        // Pass 2: resolve the small subset of single-return functions whose
        // body contains a call expression against `inlinable_symbols`,
        // `moved.may_move`, and inlinable IIFEs (up to call-constant depth 4).
        if !call_wrappers.is_empty() {
            for _ in 0..MAX_CALL_CONSTANT_DEPTH {
                let mut added = false;
                let mut write = 0;
                for read in 0..call_wrappers.len() {
                    let (symbol, value) = call_wrappers[read];
                    match self.body_constness(
                        ast,
                        context,
                        value,
                        Some((&inlinable_symbols, &call_wrapper_symbols)),
                    ) {
                        BodyConstness::Ready => {
                            call_wrapper_symbols.remove(symbol);
                            inlinable_symbols.insert(symbol);
                            record_symbol_callees(symbol, &mut callees);
                            added = true;
                        }
                        BodyConstness::HasCall => {
                            call_wrappers[write] = (symbol, value);
                            write += 1;
                        }
                        BodyConstness::Never => {
                            call_wrapper_symbols.remove(symbol);
                        }
                    }
                }
                call_wrappers.truncate(write);
                if !added || call_wrappers.is_empty() {
                    break;
                }
            }
        }

        if self.moved.has_may_move() {
            declarations.for_each_function_like_symbol(|symbol, raw| {
                if raw & DECL_TAG_MASK != DECL_TAG_FUNCTION
                    && self.moved.may_move(symbol)
                    && !semantic
                        .symbol_flags(symbol)
                        .contains(SymbolFlags::FUNCTION)
                {
                    record_symbol_callees(symbol, &mut callees);
                }
            });
        }

        if !has_callees && inlinable_symbols.is_known_empty() {
            ConstantCallsState::Empty { records_synced }
        } else {
            ConstantCallsState::Some(Box::new(ConstantCalls {
                callees,
                inlinable_symbols,
                inlinable_functions: FxHashMap::default(),
                records_synced,
            }))
        }
    }

    /// Incrementally checks local function declarations that read newly
    /// registered `record_candidates`, so single-return functions reading a
    /// record property (`return obj.x`) are added once `has_record_candidates`
    /// becomes true.
    #[cold]
    #[inline(never)]
    fn sync_constant_calls_records(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let mut state = self.constant_calls.borrow_mut();
        let prev_synced = match &*state {
            ConstantCallsState::Uninit => return,
            ConstantCallsState::Empty { records_synced } => *records_synced,
            ConstantCallsState::Some(cc) => cc.records_synced,
        };
        let target_len = self.record_candidates.len();
        if target_len <= prev_synced {
            return;
        }
        let semantic = context.semantic;
        let mut found_new = false;
        let mut seen_fns = IdSet::default();
        for symbol in self.record_candidate_symbols.iter() {
            for &use_id in semantic.uses(symbol) {
                let reference = semantic.reference(use_id);
                if !self.record_candidate_reads.contains(reference.node) {
                    continue;
                }
                let mut scope_id = reference.scope;
                loop {
                    let scope = semantic.scope(scope_id);
                    if scope.kind == ScopeKind::Function {
                        if let NodeKindData::Function(function) = ast.kind_data(scope.node)
                            && let Some(id) = function.id(ast)
                            && let Some(fn_symbol) = semantic.symbol_of(id.node_id())
                            && seen_fns.insert(fn_symbol)
                        {
                            let already_present = match &*state {
                                ConstantCallsState::Some(cc) => {
                                    cc.inlinable_symbols.contains(fn_symbol)
                                }
                                _ => false,
                            };
                            if !already_present
                                && !context.not_read_only.contains(fn_symbol)
                                && self
                                    .check_inlinable_function_shape(
                                        ast,
                                        context,
                                        declarations,
                                        fn_symbol,
                                    )
                                    .is_some()
                            {
                                found_new = true;
                            }
                        }
                        break;
                    }
                    let Some(parent) = scope.parent else {
                        break;
                    };
                    scope_id = parent;
                }
            }
        }
        if !found_new {
            match &mut *state {
                ConstantCallsState::Empty { records_synced } => *records_synced = target_len,
                ConstantCallsState::Some(cc) => cc.records_synced = target_len,
                ConstantCallsState::Uninit => {}
            }
            return;
        }
        drop(state);
        let rebuilt = self.build_constant_calls(ast, context, declarations);
        *self.constant_calls.borrow_mut() = rebuilt;
    }

    /// Lazily checks the cheap shape preconditions for `symbol` being an
    /// inlinable local function declaration, without walking its body or uses.
    pub(super) fn may_be_inlinable_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> bool {
        let state = self.constant_calls.borrow();
        let needs_sync = self.has_record_candidates;
        match &*state {
            ConstantCallsState::Uninit => {
                drop(state);
                !context.not_read_only.contains(symbol)
                    && self
                        .check_inlinable_function_shape(ast, context, declarations, symbol)
                        .is_some()
            }
            ConstantCallsState::Empty { records_synced }
                if !needs_sync || self.record_candidates.len() <= *records_synced =>
            {
                false
            }
            ConstantCallsState::Some(cc)
                if !needs_sync || self.record_candidates.len() <= cc.records_synced =>
            {
                cc.inlinable_symbols.contains(symbol)
            }
            _ => {
                drop(state);
                self.sync_constant_calls_records(ast, context, declarations);
                match &*self.constant_calls.borrow() {
                    ConstantCallsState::Some(cc) => cc.inlinable_symbols.contains(symbol),
                    _ => false,
                }
            }
        }
    }

    /// Lazily resolves whether `symbol` is an eligible read-only local function
    /// declaration of a function scope that only returns a value without rest
    /// parameters.
    fn inlinable_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> Option<(FormalParameters, Option<Expr>)> {
        let mut state = self.constant_calls.borrow_mut();
        let ConstantCallsState::Some(cc) = &mut *state else {
            return None;
        };
        if !cc.inlinable_symbols.contains(symbol) {
            return None;
        }
        if let Some(&cached) = cc.inlinable_functions.get(&symbol) {
            return Some(cached);
        }
        let declaration = context
            .semantic
            .declaration(context.semantic.symbol_declaration(symbol));
        let result = declarations
            .function(symbol, declaration.node)
            .and_then(|function| {
                if context.not_read_only.contains(symbol)
                    || iife::uses_function_context(ast, function)
                {
                    return None;
                }
                self.function_return(ast, function)
            });
        match result {
            Some(entry) => {
                cc.inlinable_functions.insert(symbol, entry);
            }
            None => {
                cc.inlinable_symbols.remove(symbol);
            }
        }
        result
    }

    /// The value that the function which `expr` calls returns for any
    /// arguments. The arguments can have side effects.
    pub(super) fn returned<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> Eval<'a> {
        if context.options.inline
            && let ExprData::CallExpression(call) = ast.expr_data(expr)
            && let Some(PotentialConstantCall::Ident(callee)) =
                self.classify_potential_constant_call(ast, context, declarations, call)
            && (ast.comments().is_empty() || !noinline(ast, ast.span(call.node_id())))
        {
            self.returned_ident(ast, context, declarations, callee)
        } else {
            Eval::Never
        }
    }

    /// The value that the local function referenced by `callee` returns for
    /// any arguments, after the caller already verified `inline`, non-optional,
    /// non-`noinline`, and `is_candidate_callee(callee)`.
    pub(super) fn returned_ident<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        callee: NodeId,
    ) -> Eval<'a> {
        if let Some(id) = context.semantic.reference_of(callee)
            && let Some(symbol) = context.semantic.reference(id).symbol
            && let Some((_, value)) = self.inlinable_function(ast, context, declarations, symbol)
        {
            value.map_or(Eval::Constant(Value::Undefined), |value| {
                self.eval::<false, false, false>(ast, context, declarations, value)
            })
        } else {
            Eval::Never
        }
    }

    /// The function that a direct identifier callee `(use_id, symbol)` always
    /// runs.
    pub(super) fn called_symbol_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        use_id: swc_next_ecma_semantic::ReferenceId,
        symbol: SymbolId,
    ) -> Option<Callee> {
        let semantic = context.semantic;
        let flags = semantic.symbol_flags(symbol);
        if flags.contains(SymbolFlags::FUNCTION) {
            if context.not_read_only.contains(symbol) {
                return None;
            }
            return self
                .local_function_with_flags(ast, context, declarations, symbol, flags)
                .map(Callee::Function);
        }
        if !self.moved.has_candidate_functions() || !self.moved.may_move(symbol) {
            return None;
        }
        let callee = self.moved.candidate_function(use_id)?;
        match ast.expr_data(callee) {
            ExprData::Function(function) if !function.generator(ast) && !function.r#async(ast) => {
                Some(Callee::Function(function))
            }
            ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
                Some(Callee::Arrow(arrow))
            }
            _ => None,
        }
    }

    /// Evaluates the body of an eligible call given its already-evaluated
    /// constant arguments. Returns `None` if the parameter list is unsupported
    /// (rest/default/destructuring), or `Some(constant_result)` otherwise.
    #[expect(clippy::too_many_arguments)]
    fn eval_call_body<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        params: FormalParameters,
        value: Option<Expr>,
        arg_values: &[Value<'a>],
        outer: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Option<Value<'a>>> {
        if params.rest(ast).is_some() {
            return None;
        }
        let items = params.items(ast);
        // A nested call also reads the parameters of the calls around it.
        let mut values = outer.cloned().unwrap_or_default();
        for (index, id) in items.iter().enumerate() {
            let item = ast.get_node_in_sub_range(id);
            let FormalParameterItemData::FormalParameter(parameter) =
                ast.formal_parameter_item_data(item)
            else {
                return None;
            };
            let FormalParameterPatternData::BindingIdentifier(binding) =
                ast.formal_parameter_pattern_data(parameter.pattern(ast))
            else {
                return None;
            };
            if parameter.initializer(ast).is_some() {
                return None;
            }
            let symbol = context.semantic.symbol_of(binding.node_id())?;
            let argument = arg_values.get(index).copied().unwrap_or(Value::Undefined);
            values.insert(symbol, argument);
        }
        let Some(value) = value else {
            return Some(Some(Value::Undefined));
        };
        let nested = (!values.is_empty()).then_some(&values);
        Some(self.constant_with(ast, context, declarations, value, nested, depth + 1))
    }

    /// The value of a call that `inline` can replace with the value that its
    /// function returns, when the arguments are constants. The traversal
    /// replaces the call, or removes it with its binding, so the value is
    /// known before the traversal; see `iife`.
    #[inline]
    fn call_constant<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        outer: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        if depth >= MAX_CALL_CONSTANT_DEPTH {
            return None;
        }
        let target = self.classify_potential_constant_call(ast, context, declarations, call)?;
        self.call_constant_target(ast, context, declarations, call, target, outer, depth)
    }

    #[expect(clippy::too_many_arguments)]
    #[inline(never)]
    fn call_constant_target<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        target: PotentialConstantCall,
        outer: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        // Evaluate arguments first so calls with non-constant arguments reject
        // immediately without inspecting or resolving the callee body.
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        let mut small_args = [Value::Undefined; 4];
        let mut large_args = Vec::new();
        for (index, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id))
            else {
                return None;
            };
            let val = self.constant_with(ast, context, declarations, argument, outer, depth)?;
            if arg_len <= 4 {
                small_args[index] = val;
            } else {
                large_args.push(val);
            }
        }
        let arg_values: &[Value<'a>] = if arg_len <= 4 {
            &small_args[..arg_len]
        } else {
            &large_args
        };
        let (params, value) = match target {
            PotentialConstantCall::Ident(callee_id) => {
                let semantic = context.semantic;
                let use_id = semantic.reference_of(callee_id)?;
                let symbol = semantic.reference(use_id).symbol?;
                if let Some(inlinable) = self.inlinable_function(ast, context, declarations, symbol)
                {
                    inlinable
                } else if self.moved.has_candidate_functions()
                    && !semantic
                        .symbol_flags(symbol)
                        .contains(SymbolFlags::FUNCTION)
                    && self.moved.may_move(symbol)
                    && let Some(func) = self.moved.candidate_function(use_id)
                {
                    self.inlinable_callee(ast, func)?
                } else {
                    return None;
                }
            }
            PotentialConstantCall::Iife(params, value) => (params, value),
        };
        if !ast.comments().is_empty() && noinline(ast, ast.span(call.node_id())) {
            return None;
        }
        self.eval_call_body(
            ast,
            context,
            declarations,
            params,
            value,
            arg_values,
            outer,
            depth,
        )
        .flatten()
    }

    #[cold]
    #[inline(never)]
    fn eval_call_reduced<'a, const ALLOW_IIFE_PARAMS: bool, const INCLUDE_DORMANT: bool>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        target: PotentialConstantCall,
    ) -> Eval<'a> {
        self.eval_call::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
            ast,
            context,
            declarations,
            call,
            target,
        )
    }

    /// Single-pass evaluation of a `CallExpression` classified by
    /// `classify_potential_constant_call` during `eval::<true, ...>`.
    fn eval_call<'a, const ALLOW_IIFE_PARAMS: bool, const INCLUDE_DORMANT: bool>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        target: PotentialConstantCall,
    ) -> Eval<'a> {
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        let mut small_args = [Value::Undefined; 4];
        let mut large_args = Vec::new();
        let mut saw_pending = false;
        for (index, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id))
            else {
                return Eval::Never;
            };
            match self.eval::<true, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                ast,
                context,
                declarations,
                argument,
            ) {
                Eval::Constant(val) => {
                    if !saw_pending {
                        if arg_len <= 4 {
                            small_args[index] = val;
                        } else {
                            large_args.push(val);
                        }
                    }
                }
                Eval::Pending => {
                    saw_pending = true;
                }
                Eval::Never => return Eval::Never,
            }
        }
        if saw_pending {
            let eligible = match target {
                PotentialConstantCall::Ident(callee_id) => {
                    let semantic = context.semantic;
                    let Some(use_id) = semantic.reference_of(callee_id) else {
                        return Eval::Never;
                    };
                    let Some(symbol) = semantic.reference(use_id).symbol else {
                        return Eval::Never;
                    };
                    self.may_be_inlinable_function(ast, context, declarations, symbol)
                        || (self.moved.has_may_move()
                            && !semantic
                                .symbol_flags(symbol)
                                .contains(SymbolFlags::FUNCTION)
                            && self.moved.may_move(symbol))
                }
                PotentialConstantCall::Iife(_, _) => true,
            };
            return if eligible { Eval::Pending } else { Eval::Never };
        }
        let arg_values: &[Value<'a>] = if arg_len <= 4 {
            &small_args[..arg_len]
        } else {
            &large_args
        };
        let (params, value) = match target {
            PotentialConstantCall::Ident(callee_id) => {
                let semantic = context.semantic;
                let Some(use_id) = semantic.reference_of(callee_id) else {
                    return Eval::Never;
                };
                let Some(symbol) = semantic.reference(use_id).symbol else {
                    return Eval::Never;
                };
                if let Some(inlinable) = self.inlinable_function(ast, context, declarations, symbol)
                {
                    inlinable
                } else if self.moved.has_may_move()
                    && !semantic
                        .symbol_flags(symbol)
                        .contains(SymbolFlags::FUNCTION)
                    && self.moved.may_move(symbol)
                {
                    if let Some(func) = self.moved.candidate_function(use_id) {
                        let Some(inlinable) = self.inlinable_callee(ast, func) else {
                            return Eval::Never;
                        };
                        inlinable
                    } else {
                        return Eval::Pending;
                    }
                } else {
                    return Eval::Never;
                }
            }
            PotentialConstantCall::Iife(params, value) => (params, value),
        };
        if !ast.comments().is_empty() && noinline(ast, ast.span(call.node_id())) {
            return Eval::Never;
        }
        match self.eval_call_body(
            ast,
            context,
            declarations,
            params,
            value,
            arg_values,
            None,
            0,
        ) {
            Some(Some(val)) => Eval::Constant(val),
            Some(None) => Eval::Pending,
            None => Eval::Never,
        }
    }

    /// Whether `call` could evaluate to a constant in `call_constant` once
    /// more bindings are inlined or single-use functions move.
    fn call_may_become_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> bool {
        if self
            .classify_potential_constant_call(ast, context, declarations, call)
            .is_none()
        {
            return false;
        }
        call.arguments(ast).iter().all(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            self.may_become_constant_init(ast, context, declarations, arg)
        })
    }

    /// Whether `expr` can ever evaluate to a constant in `Reduction::constant`,
    /// including calls to local inlinable functions or candidate moved functions.
    pub(super) fn may_become_constant_init(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> bool {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self.may_become_constant_init(
                ast,
                context,
                declarations,
                parenthesized.expression(ast),
            ),
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                (self.has_inlined_members && self.inlined_set.contains(node))
                    || self.global_members.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    false
                } else if options.evaluate {
                    self.may_become_constant_init(ast, context, declarations, unary.argument(ast))
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::BinaryExpression(binary) => {
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) {
                    false
                } else if options.evaluate {
                    self.may_become_constant_init(ast, context, declarations, binary.left(ast))
                        && self.may_become_constant_init(
                            ast,
                            context,
                            declarations,
                            binary.right(ast),
                        )
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::LogicalExpression(logical) => {
                options.dead_code
                    && self.may_become_constant_init(ast, context, declarations, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                options.dead_code
                    && self.may_become_constant_init(
                        ast,
                        context,
                        declarations,
                        conditional.test(ast),
                    )
            }
            ExprData::SequenceExpression(sequence) => {
                if !options.side_effects {
                    return false;
                }
                let mut items = sequence.expressions(ast).iter();
                let Some(last) = items.next_back() else {
                    return false;
                };
                !items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id)))
                    && self.may_become_constant_init(
                        ast,
                        context,
                        declarations,
                        ast.get_node_in_sub_range(last),
                    )
            }
            ExprData::CallExpression(call) => {
                context.dropped_calls.contains(expr.node_id())
                    || options.inline
                        && self.call_may_become_constant(ast, context, declarations, call)
            }
            ExprData::ChainExpression(_) => context.dropped_calls.contains(expr.node_id()),
            ExprData::TemplateLiteral(template) => {
                if template.expressions(ast).is_empty() {
                    Value::of(ast, expr).is_some()
                } else {
                    options.evaluate
                        && template.expressions(ast).iter().all(|id| {
                            self.may_become_constant_init(
                                ast,
                                context,
                                declarations,
                                ast.get_node_in_sub_range(id),
                            )
                        })
                }
            }
            _ => false,
        }
    }

    #[inline]
    pub(super) fn may_inline_record_member(&self, ast: &Ast<'_>, member: MemberExpression) -> bool {
        let object = skip_parentheses(ast, member.object(ast));
        matches!(ast.expr_data(object), ExprData::IdentifierReference(_))
            && self.record_candidate_reads.contains(object.node_id())
    }

    #[inline]
    pub(super) fn may_inline_identifier<
        const ALLOW_IIFE_PARAMS: bool,
        const INCLUDE_DORMANT: bool,
    >(
        &self,
        context: &Context<'_, '_>,
        node: NodeId,
    ) -> bool {
        let allow_params = ALLOW_IIFE_PARAMS && context.options.iife_params;
        let has_candidates =
            self.has_inline_candidates || (INCLUDE_DORMANT && self.dormant_written.is_some());
        if !has_candidates && !allow_params {
            return false;
        }
        if context.options.dead_code {
            if self.inline_candidate_reads.contains(node) {
                return true;
            }
            if !allow_params && !(INCLUDE_DORMANT && self.dormant_written.is_some()) {
                return false;
            }
        }
        let semantic = context.semantic;
        let Some(id) = semantic.reference_of(node) else {
            return false;
        };
        let Some(symbol) = semantic.reference(id).symbol else {
            return false;
        };
        (!context.options.dead_code && self.inline_candidate_symbols.contains(symbol))
            || (INCLUDE_DORMANT
                && self
                    .dormant_written
                    .as_ref()
                    .is_some_and(|dormant| dormant.symbols.contains(symbol)))
            || (allow_params
                && semantic
                    .symbol_flags(symbol)
                    .contains(SymbolFlags::PARAMETER))
    }

    /// Evaluates `expr` in a single pass, reporting whether it is currently a
    /// constant, may become constant once more bindings are inlined, or can
    /// never become constant.
    pub(super) fn eval<
        'a,
        const CALL_MAY_BECOME_CONSTANT: bool,
        const ALLOW_IIFE_PARAMS: bool,
        const INCLUDE_DORMANT: bool,
    >(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> Eval<'a> {
        self.eval_cached::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT, _>(
            ast,
            context,
            declarations,
            expr,
            NoCache,
        )
    }

    /// Evaluates `expr` during `decide_branches`, consulting `cache` for
    /// already-inspected `LogicalExpression` and `ConditionalExpression`
    /// subexpressions so enclosing tests (`if (a && b && c)`, `if (!(a && b))`)
    /// do not re-walk undecided chains.
    #[inline]
    pub(super) fn eval_branch<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        cache: &super::dead_code::BranchCache,
    ) -> Eval<'a> {
        self.eval_cached::<false, false, false, _>(ast, context, declarations, expr, cache)
    }

    fn eval_cached<
        'a,
        const CALL_MAY_BECOME_CONSTANT: bool,
        const ALLOW_IIFE_PARAMS: bool,
        const INCLUDE_DORMANT: bool,
        C: EvalCache,
    >(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        cache: C,
    ) -> Eval<'a> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self
                .eval_cached::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT, C>(
                    ast,
                    context,
                    declarations,
                    parenthesized.expression(ast),
                    cache,
                ),
            ExprData::StringLiteral(literal) => {
                Eval::Constant(Value::String(ast.get_wtf8(literal.value(ast))))
            }
            ExprData::NumericLiteral(literal) => Eval::Constant(Value::Number(literal.value(ast))),
            ExprData::BigIntLiteral(_) => Eval::Constant(Value::BigInt),
            ExprData::BooleanLiteral(literal) => Eval::Constant(Value::Boolean(literal.value(ast))),
            ExprData::NullLiteral(_) => Eval::Constant(Value::Null),
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                if self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if context.globals_filter.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                let may_inline = if CALL_MAY_BECOME_CONSTANT {
                    if ALLOW_IIFE_PARAMS
                        && declarations.iife_calls.is_empty()
                        && !self.moved.has_may_move()
                    {
                        self.may_inline_identifier::<false, INCLUDE_DORMANT>(context, node)
                    } else {
                        self.may_inline_identifier::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            context, node,
                        )
                    }
                } else {
                    self.has_inline_candidates && self.inline_candidate_reads.contains(node)
                };
                if may_inline {
                    Eval::Pending
                } else {
                    Eval::Never
                }
            }
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                if self.has_inlined_members
                    && self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if self.global_members.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if self.has_record_candidates
                    && !member.optional(ast)
                    && self.may_inline_record_member(ast, member)
                {
                    Eval::Pending
                } else {
                    Eval::Never
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                if operator == UnaryOperator::Delete {
                    Eval::Never
                } else if options.evaluate {
                    match self.eval_cached::<
                        CALL_MAY_BECOME_CONSTANT,
                        ALLOW_IIFE_PARAMS,
                        INCLUDE_DORMANT,
                        C,
                    >(
                        ast,
                        context,
                        declarations,
                        unary.argument(ast),
                        cache,
                    ) {
                        Eval::Constant(argument) => {
                            Value::unary(operator, argument).map_or(Eval::Never, Eval::Constant)
                        }
                        other => other,
                    }
                } else {
                    Value::of(ast, expr).map_or(Eval::Never, Eval::Constant)
                }
            }
            ExprData::BinaryExpression(binary) => {
                let operator = binary.operator(ast);
                if matches!(operator, BinaryOperator::In | BinaryOperator::Instanceof) {
                    Eval::Never
                } else if options.evaluate {
                    match self.eval_cached::<
                        CALL_MAY_BECOME_CONSTANT,
                        ALLOW_IIFE_PARAMS,
                        INCLUDE_DORMANT,
                        C,
                    >(ast, context, declarations, binary.left(ast), cache)
                    {
                        Eval::Never => Eval::Never,
                        Eval::Pending => {
                            if matches!(
                                self.eval_cached::<
                                    CALL_MAY_BECOME_CONSTANT,
                                    ALLOW_IIFE_PARAMS,
                                    INCLUDE_DORMANT,
                                    C,
                                >(
                                    ast,
                                    context,
                                    declarations,
                                    binary.right(ast),
                                    cache,
                                ),
                                Eval::Never
                            ) {
                                Eval::Never
                            } else {
                                Eval::Pending
                            }
                        }
                        Eval::Constant(left) => {
                            match self.eval_cached::<
                                CALL_MAY_BECOME_CONSTANT,
                                ALLOW_IIFE_PARAMS,
                                INCLUDE_DORMANT,
                                C,
                            >(
                                ast,
                                context,
                                declarations,
                                binary.right(ast),
                                cache,
                            ) {
                                Eval::Constant(right) => Value::binary(ast, operator, left, right)
                                    .map_or(Eval::Never, Eval::Constant),
                                other => other,
                            }
                        }
                    }
                } else {
                    Value::of(ast, expr).map_or(Eval::Never, Eval::Constant)
                }
            }
            ExprData::LogicalExpression(logical) if options.dead_code => {
                let id = expr.node_id();
                if cache.contains_never(id) {
                    return Eval::Never;
                }
                if cache.contains_pending(id) {
                    return Eval::Pending;
                }
                match self
                    .eval_cached::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT, C>(
                        ast,
                        context,
                        declarations,
                        logical.left(ast),
                        cache,
                    ) {
                    Eval::Constant(left) => match keeps_left(logical.operator(ast), left) {
                        Some(true) => Eval::Constant(left),
                        Some(false) => self.eval_cached::<
                            CALL_MAY_BECOME_CONSTANT,
                            ALLOW_IIFE_PARAMS,
                            INCLUDE_DORMANT,
                            C,
                        >(
                            ast,
                            context,
                            declarations,
                            logical.right(ast),
                            cache,
                        ),
                        None => Eval::Never,
                    },
                    other => other,
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                let id = expr.node_id();
                if cache.contains_never(id) {
                    return Eval::Never;
                }
                if cache.contains_pending(id) {
                    return Eval::Pending;
                }
                match self
                    .eval_cached::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT, C>(
                        ast,
                        context,
                        declarations,
                        conditional.test(ast),
                        cache,
                    ) {
                    Eval::Constant(test) => match test.to_boolean() {
                        Some(true) => self.eval_cached::<
                            CALL_MAY_BECOME_CONSTANT,
                            ALLOW_IIFE_PARAMS,
                            INCLUDE_DORMANT,
                            C,
                        >(
                            ast,
                            context,
                            declarations,
                            conditional.consequent(ast),
                            cache,
                        ),
                        Some(false) => self.eval_cached::<
                            CALL_MAY_BECOME_CONSTANT,
                            ALLOW_IIFE_PARAMS,
                            INCLUDE_DORMANT,
                            C,
                        >(
                            ast,
                            context,
                            declarations,
                            conditional.alternate(ast),
                            cache,
                        ),
                        None => Eval::Never,
                    },
                    other => other,
                }
            }
            ExprData::CallExpression(call) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    Eval::Constant(Value::Undefined)
                } else if options.inline
                    && let Some(target) =
                        self.classify_potential_constant_call(ast, context, declarations, call)
                {
                    if CALL_MAY_BECOME_CONSTANT {
                        self.eval_call::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            call,
                            target,
                        )
                    } else {
                        self.eval_call_reduced::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            call,
                            target,
                        )
                    }
                } else {
                    Eval::Never
                }
            }
            ExprData::ChainExpression(_) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    Eval::Constant(Value::Undefined)
                } else {
                    Eval::Never
                }
            }
            // A template that prints longer as a string is not inlined; see
            // `Compressor::compress_expr`.
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    return Value::of(ast, expr).map_or(Eval::Never, Eval::Constant);
                }
                let mut saw_pending = false;
                let mut evaluated = 0usize;
                let value = |expr| {
                    evaluated += 1;
                    match self.eval_cached::<
                        CALL_MAY_BECOME_CONSTANT,
                        ALLOW_IIFE_PARAMS,
                        INCLUDE_DORMANT,
                        C,
                    >(ast, context, declarations, expr, cache)
                    {
                        Eval::Constant(value) => Some(value),
                        Eval::Pending => {
                            saw_pending = true;
                            None
                        }
                        Eval::Never => None,
                    }
                };
                let cost = |value| substitution_length(value, options.booleans);
                match Value::template(ast, template, value, cost) {
                    Some((value, length)) if !matches!(value, Value::String(text) if quoted_length(text) > length) => {
                        Eval::Constant(value)
                    }
                    None if saw_pending
                        && template.expressions(ast).iter().skip(evaluated).all(|id| {
                            !matches!(
                                self.eval_cached::<
                                    CALL_MAY_BECOME_CONSTANT,
                                    ALLOW_IIFE_PARAMS,
                                    INCLUDE_DORMANT,
                                    C,
                                >(
                                    ast,
                                    context,
                                    declarations,
                                    ast.get_node_in_sub_range(id),
                                    cache,
                                ),
                                Eval::Never
                            )
                        }) =>
                    {
                        Eval::Pending
                    }
                    _ => Eval::Never,
                }
            }
            ExprData::SequenceExpression(sequence) if options.side_effects => {
                let mut items = sequence.expressions(ast).iter();
                let Some(last) = items.next_back() else {
                    return Eval::Never;
                };
                if items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id))) {
                    return Eval::Never;
                }
                self.eval_cached::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT, C>(
                    ast,
                    context,
                    declarations,
                    ast.get_node_in_sub_range(last),
                    cache,
                )
            }
            _ => Eval::Never,
        }
    }

    /// The value of an initializer, as the traversal would compute it.
    pub(super) fn constant<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> Option<Value<'a>> {
        self.constant_with(ast, context, declarations, expr, None, 0)
    }

    /// The value of `expr`, where the reads of the symbols in `params` hold
    /// their values: the arguments of a call that `inline` can replace.
    fn constant_with<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        params: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self.constant_with(
                ast,
                context,
                declarations,
                parenthesized.expression(ast),
                params,
                depth,
            ),
            ExprData::StringLiteral(literal) => {
                Some(Value::String(ast.get_wtf8(literal.value(ast))))
            }
            ExprData::NumericLiteral(literal) => Some(Value::Number(literal.value(ast))),
            ExprData::BigIntLiteral(_) => Some(Value::BigInt),
            ExprData::BooleanLiteral(literal) => Some(Value::Boolean(literal.value(ast))),
            ExprData::NullLiteral(_) => Some(Value::Null),
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                if let Some(params) = params
                    && let Some(id) = context.semantic.reference_of(node)
                    && let Some(symbol) = context.semantic.reference(id).symbol
                    && let Some(&value) = params.get(&symbol)
                {
                    return Some(value);
                }
                if self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Some(constant.value(ast));
                }
                if context.globals_filter.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Some(constant.value(ast));
                }
                None
            }
            ExprData::MemberExpression(_) => {
                let node = expr.node_id();
                if self.has_inlined_members
                    && self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Some(constant.value(ast));
                }
                if self.global_members.contains(node) {
                    context.globals.get(&node).map(|c| c.value(ast))
                } else {
                    None
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                if operator == UnaryOperator::Delete {
                    None
                } else if options.evaluate {
                    let argument = self.constant_with(
                        ast,
                        context,
                        declarations,
                        unary.argument(ast),
                        params,
                        depth,
                    )?;
                    Value::unary(operator, argument)
                } else {
                    Value::of(ast, expr)
                }
            }
            ExprData::BinaryExpression(binary) => {
                let operator = binary.operator(ast);
                if matches!(operator, BinaryOperator::In | BinaryOperator::Instanceof) {
                    None
                } else if options.evaluate {
                    let left = self.constant_with(
                        ast,
                        context,
                        declarations,
                        binary.left(ast),
                        params,
                        depth,
                    )?;
                    let right = self.constant_with(
                        ast,
                        context,
                        declarations,
                        binary.right(ast),
                        params,
                        depth,
                    )?;
                    Value::binary(ast, operator, left, right)
                } else {
                    Value::of(ast, expr)
                }
            }
            ExprData::LogicalExpression(logical) if options.dead_code => {
                let left = self.constant_with(
                    ast,
                    context,
                    declarations,
                    logical.left(ast),
                    params,
                    depth,
                )?;
                if keeps_left(logical.operator(ast), left)? {
                    Some(left)
                } else {
                    self.constant_with(
                        ast,
                        context,
                        declarations,
                        logical.right(ast),
                        params,
                        depth,
                    )
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                let test = self.constant_with(
                    ast,
                    context,
                    declarations,
                    conditional.test(ast),
                    params,
                    depth,
                )?;
                let kept = if test.to_boolean()? {
                    conditional.consequent(ast)
                } else {
                    conditional.alternate(ast)
                };
                self.constant_with(ast, context, declarations, kept, params, depth)
            }
            ExprData::CallExpression(_) | ExprData::ChainExpression(_)
                if context.dropped_calls.contains(expr.node_id()) =>
            {
                Some(Value::Undefined)
            }
            ExprData::CallExpression(call) if options.inline => {
                self.call_constant(ast, context, declarations, call, params, depth)
            }
            // A template that prints longer as a string is not inlined; see
            // `Compressor::compress_expr`.
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    return Value::of(ast, expr);
                }
                let value =
                    |expr| self.constant_with(ast, context, declarations, expr, params, depth);
                let cost = |value| substitution_length(value, options.booleans);
                Value::template(ast, template, value, cost)
                    .filter(|(value, length)| {
                        !matches!(value, Value::String(text) if quoted_length(text) > *length)
                    })
                    .map(|(value, _)| value)
            }
            ExprData::SequenceExpression(sequence) if options.side_effects => {
                let mut items = sequence.expressions(ast).iter();
                let last = ast.get_node_in_sub_range(items.next_back()?);
                if items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id))) {
                    return None;
                }
                self.constant_with(ast, context, declarations, last, params, depth)
            }
            _ => None,
        }
    }

    /// The only declaration of a function that is declared in another function
    /// and that is not async or a generator.
    fn local_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> Option<Function> {
        let flags = context.semantic.symbol_flags(symbol);
        if !flags.contains(SymbolFlags::FUNCTION) {
            return None;
        }
        self.local_function_with_flags(ast, context, declarations, symbol, flags)
    }

    fn local_function_with_flags(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        flags: SymbolFlags,
    ) -> Option<Function> {
        let semantic = context.semantic;
        if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
            || !context.in_function.contains(symbol)
            || (!context.dynamic.is_empty() && context.dynamic.contains(semantic, symbol))
        {
            return None;
        }
        let mut decls = semantic.declarations(symbol);
        let (Some(declaration), None) = (decls.next(), decls.next()) else {
            return None;
        };
        if !matches!(
            semantic.scope(declaration.scope).kind,
            ScopeKind::Function | ScopeKind::FunctionBody
        ) {
            return None;
        }
        let function = declarations.function(symbol, declaration.node)?;
        (!function.generator(ast) && !function.r#async(ast)).then_some(function)
    }

    /// Checks the cheap O(1) shape preconditions for `symbol` being an inlinable
    /// local function declaration.
    fn check_inlinable_function_shape(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> Option<()> {
        let function = self.local_function(ast, context, declarations, symbol)?;
        let (params, value) = self.function_return(ast, function)?;
        if value.is_some_and(|value| !self.may_become_constant_body(ast, context, value)) {
            return None;
        }
        if params.rest(ast).is_some()
            || !params.items(ast).iter().all(|id| {
                let FormalParameterItemData::FormalParameter(parameter) =
                    ast.formal_parameter_item_data(ast.get_node_in_sub_range(id))
                else {
                    return false;
                };
                parameter.initializer(ast).is_none()
                    && matches!(
                        ast.formal_parameter_pattern_data(parameter.pattern(ast)),
                        FormalParameterPatternData::BindingIdentifier(_)
                    )
            })
        {
            return None;
        }
        Some(())
    }

    /// Whether the value of `expr` can become constant when more bindings are
    /// inlined, as `Reduction::constant` computes it. Reads of bindings can.
    pub(super) fn may_become_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> bool {
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.may_become_constant(ast, context, parenthesized.expression(ast))
            }
            ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                (self.has_inlined_members && self.inlined_set.contains(node))
                    || self.global_members.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
            ExprData::UnaryExpression(unary) => {
                unary.operator(ast) != UnaryOperator::Delete
                    && self.may_become_constant(ast, context, unary.argument(ast))
            }
            ExprData::BinaryExpression(binary) => {
                self.may_become_constant(ast, context, binary.left(ast))
                    && self.may_become_constant(ast, context, binary.right(ast))
            }
            ExprData::LogicalExpression(logical) => {
                self.may_become_constant(ast, context, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                self.may_become_constant(ast, context, conditional.test(ast))
            }
            ExprData::SequenceExpression(sequence) => sequence
                .expressions(ast)
                .iter()
                .next_back()
                .is_some_and(|id| {
                    self.may_become_constant(ast, context, ast.get_node_in_sub_range(id))
                }),
            ExprData::CallExpression(_) | ExprData::ChainExpression(_) => {
                context.dropped_calls.contains(expr.node_id())
            }
            ExprData::TemplateLiteral(template) => {
                context.options.evaluate
                    && template.expressions(ast).iter().all(|id| {
                        self.may_become_constant(ast, context, ast.get_node_in_sub_range(id))
                    })
            }
            _ => Value::of(ast, expr).is_some(),
        }
    }

    /// Classifies a single-return function body for `build_constant_calls`.
    ///
    /// When `call_sets` is `None` (Pass 1), rejects non-constant expressions
    /// without touching `Semantic` and marks eligible calls as `HasCall`.
    /// When `call_sets` is `Some((inlinable_symbols, call_wrapper_symbols))`
    /// (Pass 2), validates inner call callees against known inlinable symbols,
    /// pending call wrappers, movable non-function bindings, and inlinable
    /// IIFEs before inspecting call arguments.
    fn body_constness(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
        call_sets: Option<(&IdSet<SymbolId>, &IdSet<SymbolId>)>,
    ) -> BodyConstness {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.body_constness(ast, context, parenthesized.expression(ast), call_sets)
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_) => BodyConstness::Ready,
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                if (self.has_inlined_members && self.inlined_set.contains(node))
                    || self.global_members.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
                {
                    BodyConstness::Ready
                } else {
                    BodyConstness::Never
                }
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    BodyConstness::Never
                } else if options.evaluate {
                    self.body_constness(ast, context, unary.argument(ast), call_sets)
                } else if Value::of(ast, expr).is_some() {
                    BodyConstness::Ready
                } else {
                    BodyConstness::Never
                }
            }
            ExprData::BinaryExpression(binary) => {
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) {
                    BodyConstness::Never
                } else if options.evaluate {
                    let left = self.body_constness(ast, context, binary.left(ast), call_sets);
                    if left == BodyConstness::Never {
                        return BodyConstness::Never;
                    }
                    let right = self.body_constness(ast, context, binary.right(ast), call_sets);
                    if right == BodyConstness::Never {
                        BodyConstness::Never
                    } else if left == BodyConstness::HasCall || right == BodyConstness::HasCall {
                        BodyConstness::HasCall
                    } else {
                        BodyConstness::Ready
                    }
                } else if Value::of(ast, expr).is_some() {
                    BodyConstness::Ready
                } else {
                    BodyConstness::Never
                }
            }
            ExprData::LogicalExpression(logical) => {
                if options.dead_code {
                    self.body_constness(ast, context, logical.left(ast), call_sets)
                } else {
                    BodyConstness::Never
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                if options.dead_code {
                    self.body_constness(ast, context, conditional.test(ast), call_sets)
                } else {
                    BodyConstness::Never
                }
            }
            ExprData::SequenceExpression(sequence) => {
                if !options.side_effects {
                    return BodyConstness::Never;
                }
                match sequence.expressions(ast).iter().next_back() {
                    Some(id) => {
                        self.body_constness(ast, context, ast.get_node_in_sub_range(id), call_sets)
                    }
                    None => BodyConstness::Never,
                }
            }
            ExprData::CallExpression(call) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    return BodyConstness::Ready;
                }
                if !options.inline || call.optional(ast) {
                    return BodyConstness::Never;
                }
                let callee = skip_parentheses(ast, call.callee(ast));
                let Some((inlinable_symbols, call_wrapper_symbols)) = call_sets else {
                    return if matches!(
                        ast.expr_data(callee),
                        ExprData::IdentifierReference(_)
                            | ExprData::Function(_)
                            | ExprData::ArrowFunctionExpression(_)
                    ) {
                        BodyConstness::HasCall
                    } else {
                        BodyConstness::Never
                    };
                };
                let callee_state = match ast.expr_data(callee) {
                    ExprData::IdentifierReference(_) => {
                        let semantic = context.semantic;
                        let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                            return BodyConstness::Never;
                        };
                        let Some(symbol) = semantic.reference(use_id).symbol else {
                            return BodyConstness::Never;
                        };
                        if inlinable_symbols.contains(symbol)
                            || (self.moved.has_may_move()
                                && self.moved.may_move(symbol)
                                && !semantic
                                    .symbol_flags(symbol)
                                    .contains(SymbolFlags::FUNCTION))
                        {
                            BodyConstness::Ready
                        } else if call_wrapper_symbols.contains(symbol) {
                            BodyConstness::HasCall
                        } else {
                            return BodyConstness::Never;
                        }
                    }
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                        if self.inlinable_callee(ast, callee).is_some() =>
                    {
                        BodyConstness::Ready
                    }
                    _ => return BodyConstness::Never,
                };
                let mut result = callee_state;
                for id in call.arguments(ast).iter() {
                    let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        return BodyConstness::Never;
                    };
                    match self.body_constness(ast, context, arg, call_sets) {
                        BodyConstness::Never => return BodyConstness::Never,
                        BodyConstness::HasCall => result = BodyConstness::HasCall,
                        BodyConstness::Ready => {}
                    }
                }
                result
            }
            ExprData::ChainExpression(_) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    BodyConstness::Ready
                } else {
                    BodyConstness::Never
                }
            }
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    if Value::of(ast, expr).is_some() {
                        BodyConstness::Ready
                    } else {
                        BodyConstness::Never
                    }
                } else {
                    let mut has_call = false;
                    for id in template.expressions(ast).iter() {
                        match self.body_constness(
                            ast,
                            context,
                            ast.get_node_in_sub_range(id),
                            call_sets,
                        ) {
                            BodyConstness::Never => return BodyConstness::Never,
                            BodyConstness::HasCall => has_call = true,
                            BodyConstness::Ready => {}
                        }
                    }
                    if has_call {
                        BodyConstness::HasCall
                    } else {
                        BodyConstness::Ready
                    }
                }
            }
            _ => BodyConstness::Never,
        }
    }

    /// Whether the returned value of an inlinable function can ever evaluate to a
    /// constant in `Reduction::constant_with` for some constant parameter values.
    fn may_become_constant_body(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> bool {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.may_become_constant_body(ast, context, parenthesized.expression(ast))
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                (self.has_inlined_members && self.inlined_set.contains(node))
                    || self.global_members.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    false
                } else if options.evaluate {
                    self.may_become_constant_body(ast, context, unary.argument(ast))
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::BinaryExpression(binary) => {
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) {
                    false
                } else if options.evaluate {
                    self.may_become_constant_body(ast, context, binary.left(ast))
                        && self.may_become_constant_body(ast, context, binary.right(ast))
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::LogicalExpression(logical) => {
                options.dead_code && self.may_become_constant_body(ast, context, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                options.dead_code
                    && self.may_become_constant_body(ast, context, conditional.test(ast))
            }
            ExprData::SequenceExpression(sequence) => {
                options.side_effects
                    && sequence
                        .expressions(ast)
                        .iter()
                        .next_back()
                        .is_some_and(|id| {
                            self.may_become_constant_body(
                                ast,
                                context,
                                ast.get_node_in_sub_range(id),
                            )
                        })
            }
            ExprData::CallExpression(call) => {
                context.dropped_calls.contains(expr.node_id())
                    || options.inline
                        && !call.optional(ast)
                        && matches!(
                            ast.expr_data(skip_parentheses(ast, call.callee(ast))),
                            ExprData::IdentifierReference(_)
                                | ExprData::Function(_)
                                | ExprData::ArrowFunctionExpression(_)
                        )
                        && call.arguments(ast).iter().all(|id| {
                            let ArgumentData::Expr(arg) =
                                ast.argument_data(ast.get_node_in_sub_range(id))
                            else {
                                return false;
                            };
                            self.may_become_constant_body(ast, context, arg)
                        })
            }
            ExprData::ChainExpression(_) => context.dropped_calls.contains(expr.node_id()),
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    Value::of(ast, expr).is_some()
                } else {
                    template.expressions(ast).iter().all(|id| {
                        self.may_become_constant_body(ast, context, ast.get_node_in_sub_range(id))
                    })
                }
            }
            _ => false,
        }
    }
}

/// Whether a logical expression evaluates to its left operand, whose value
/// is `left`, or `None` when that is unknown.
pub(in crate::compress) fn keeps_left(operator: LogicalOperator, left: Value<'_>) -> Option<bool> {
    match operator {
        LogicalOperator::And => left.to_boolean().map(|value| !value),
        LogicalOperator::Or => left.to_boolean(),
        LogicalOperator::NullishCoalescing => Some(!matches!(left, Value::Undefined | Value::Null)),
    }
}
