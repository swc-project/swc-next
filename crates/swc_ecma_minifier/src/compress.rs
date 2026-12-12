//! Single-pass AST compression driver and expression-level rewrites.
//!
//! Runs semantic analysis once, plans reductions and mangling upfront, then
//! applies all enabled compression and mangling passes in one bottom-up
//! traversal. Directly handles constant folding (`evaluate`), arrow/method
//! shortening (`arrows`), global constants (`global_defs`), `debugger`
//! removal, and redundant `"use strict"` directives (`directives`).
//!
//! ```js
//! // Before
//! "use strict";
//! const obj = { f(x) { return x + 1 + 2; } };
//! debugger;
//! const u = undefined;
//!
//! // After
//! let obj = { f: (x) => x + 3 }, u = void 0;
//! ```

use std::cell::{Cell, RefCell};

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::{
    Idx,
    wtf8::{Wtf8, Wtf8Buf},
};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, ArrayPattern, ArrowFunctionBody,
    ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentOperator, AssignmentTarget,
    AssignmentTargetData, Ast, AstCtx, AstUtf8, BinaryExpression, BinaryOperator,
    BindingIdentifier, BindingPattern, BindingPatternData, BlockStatement, CallExpression, Class,
    ClassElement, ClassElementData, ClassType, ConditionalExpression, Decl, DeclData, Decorator,
    Directive, DoWhileStatement, ExportDefaultDeclaration, ExportDefaultDeclarationKind,
    ExportDefaultDeclarationKindData, ExportNamedDeclaration, Expr, ExprData, ForInStatement,
    ForOfStatement, ForStatement, ForStatementInit, ForStatementInitData, ForStatementLeft,
    ForStatementLeftData, FormalParameter, FormalParameterItem, FormalParameterItemData,
    FormalParameterPattern, FormalParameterPatternData, FormalParameters, Function, FunctionBody,
    FunctionType, GetSpan, IdentifierReference, IfStatement, JsxAttributeItemData,
    JsxAttributeValueData, JsxChild, JsxChildData, JsxElement, JsxExpression, JsxExpressionData,
    JsxFragment, LabeledStatement, LogicalExpression, LogicalOperator, MemberExpression,
    MetaProperty, MethodDefinitionKind, NewExpression, NodeId, NodeKind, NodeKindData,
    ObjectExpression, ObjectPattern, ObjectProperty, ObjectPropertyKind, ObjectPropertyKindData,
    Program, PropertyKey, PropertyKeyData, PropertyKind, ScopeId, SetSpan, SimpleAssignmentTarget,
    SimpleAssignmentTargetData, SourceType, Span, Stmt, StmtData, SubRange, Super, SwitchStatement,
    SymbolId, TaggedTemplateExpression, TemplateLiteral, ThisExpression, TryStatement,
    TsEnumMemberNameData, TsFunction, TsModuleBodyData, TsModuleDeclaration, UnaryExpression,
    UnaryOperator, VariableDeclaration, VariableDeclarator, VariableKind, Visit, VisitWith,
    WhileStatement, WithStatement,
};
use swc_next_ecma_semantic::{
    AnalyzeOptions, Declaration, NameResolution, Semantic, SymbolFlags, analyze, scope::ScopeKind,
};

use crate::{
    CompressOptions, MangleOptions, dynamic::DynamicScopes, id_set::IdSet, mangle::Renames,
    mangle_props::PropertyRenames,
};

mod booleans;
mod builtins;
mod calls;
mod collapse;
mod comparisons;
mod conditionals;
mod dead_code;
mod declarations;
mod defines;
mod effects;
mod equiv;
mod iife;
mod inline;
mod loops;
mod math;
mod modern;
mod order;
mod parameters;
mod properties;
mod reduce;
mod side_effects;
mod statements;
mod strings;
mod tails;
mod types;
mod value;
mod vars;

use booleans::{
    AND_OPERAND, Branches, Context, KEPT_MEMBER, NAMING_POSITION, NEGATED, REFERENCE_POSITION,
    TRUTHY, TYPEOF_MEMBER, UNUSED,
};
use collapse::Collapse;
use dead_code::Hoisted;
use defines::Defines;
use effects::may_have_side_effects;
use inline::MovedFunctions;
use order::{Extent, TreeOrder};
use reduce::{Constant, Declarations, Reduction};
use statements::StatementList;
use value::Value;
pub(crate) use value::skip_parentheses;

/// Compact map from reference `NodeId` to `SymbolId` for resolved references
/// whose lookup cannot run user code or change between reads.
///
/// Populated in `semantic.iter_references()` order (typically already sorted by
/// `NodeId`) and queried only on the rare conditional and logical-assignment
/// candidates, avoiding both hash-table overhead and a full-AST dense array.
#[derive(Default)]
struct StableBindings {
    entries: Vec<(NodeId, SymbolId)>,
}

impl StableBindings {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
        }
    }

    fn finish(&mut self, sorted: bool) {
        if !sorted {
            self.entries.sort_unstable_by_key(|&(node, _)| node);
        }
    }

    #[inline]
    pub(super) fn get(&self, node: &NodeId) -> Option<&SymbolId> {
        let index = self
            .entries
            .binary_search_by_key(node, |&(id, _)| id)
            .ok()?;
        Some(&self.entries[index].1)
    }
}

/// Compact map from reference `NodeId` to binding `NodeId` for reads of
/// unwritten function-local `var` bindings in scopes that can reach a `typeof`.
#[derive(Default)]
struct TypeofBindings {
    reads: Vec<(NodeId, NodeId)>,
    bindings: IdSet<NodeId>,
}

impl TypeofBindings {
    fn finish(&mut self) {
        if self.reads.len() > 1 {
            self.reads.sort_unstable_by_key(|&(node, _)| node);
        }
        if self.reads.len() > 4 {
            for &(_, binding) in &self.reads {
                self.bindings.insert(binding);
            }
        }
    }

    #[inline]
    pub(super) fn get(&self, node: &NodeId) -> Option<&NodeId> {
        let index = self.reads.binary_search_by_key(node, |&(id, _)| id).ok()?;
        Some(&self.reads[index].1)
    }

    #[inline]
    pub(super) fn tracks_binding(&self, binding: NodeId) -> bool {
        if self.reads.len() <= 4 {
            self.reads.iter().any(|&(_, tracked)| tracked == binding)
        } else {
            self.bindings.contains(binding)
        }
    }

    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.reads.is_empty()
    }
}

fn collect_typeof_symbol(
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    root_program: NodeId,
    symbol_id: SymbolId,
    expected_scope: Option<ScopeId>,
    reads: &mut Vec<(NodeId, NodeId)>,
) {
    let uses = semantic.uses(symbol_id);
    if uses.is_empty() {
        return;
    }
    let mut decls = semantic.declarations(symbol_id);
    let (Some(declaration), None) = (decls.next(), decls.next()) else {
        return;
    };
    if declaration.flags != SymbolFlags::FUNCTION_SCOPED_VAR {
        return;
    }
    if expected_scope.is_some_and(|scope| declaration.scope != scope) {
        return;
    }
    let scope = semantic.scope(declaration.scope);
    if !matches!(scope.kind, ScopeKind::Function | ScopeKind::FunctionBody)
        || scope.node == root_program
    {
        return;
    }
    if !dynamic.is_empty() && dynamic.is_visible(declaration.scope) {
        return;
    }
    if semantic.linked_symbols(symbol_id).nth(1).is_some()
        && semantic
            .linked_symbols(symbol_id)
            .any(|id| semantic.symbol(id).flags.contains(SymbolFlags::CATCH_VAR))
    {
        return;
    }
    if uses
        .iter()
        .any(|&id| semantic.reference(id).flags.is_write())
    {
        return;
    }
    for &id in uses {
        let reference = semantic.reference(id);
        if reference.resolution() == NameResolution::Resolved(symbol_id) {
            reads.push((reference.node, declaration.node));
        }
    }
}

fn collect_typeof_scope(
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    root_program: NodeId,
    scope_id: ScopeId,
    reads: &mut Vec<(NodeId, NodeId)>,
) {
    let has_dynamic = !dynamic.is_empty();
    if !has_dynamic || !dynamic.is_visible(scope_id) {
        for symbol_id in semantic.bindings(scope_id) {
            collect_typeof_symbol(
                semantic,
                dynamic,
                root_program,
                symbol_id,
                Some(scope_id),
                reads,
            );
        }
    }
    if let Some(body_scope) = semantic.scope(scope_id).function_body
        && (!has_dynamic || !dynamic.is_visible(body_scope))
    {
        for symbol_id in semantic.bindings(body_scope) {
            collect_typeof_symbol(
                semantic,
                dynamic,
                root_program,
                symbol_id,
                Some(body_scope),
                reads,
            );
        }
    }
}

#[inline]
fn in_outermost_loop(outermost_loops: &[Extent], extent: Extent) -> bool {
    let index = outermost_loops.partition_point(|loop_extent| loop_extent.start <= extent.start);
    index > 0 && outermost_loops[index - 1].contains(extent)
}

#[derive(Default)]
struct Candidates {
    /// Resolved references whose lookup cannot run user code or change between reads.
    stable_bindings: StableBindings,
    /// Symbols in `stable_bindings` that cannot be mutated after initialization,
    /// so repeated reads across arbitrary code (getters, calls) yield the same value.
    immutable_bindings: IdSet<SymbolId>,
    /// Symbols in `stable_bindings` whose binding can be written without
    /// throwing `TypeError` (excludes `const`, `import`, class names, and
    /// named function expressions).
    writable_bindings: IdSet<SymbolId>,
    nullish_rewrites: FxHashMap<NodeId, modern::NullishRewrite>,
    /// The constant that replaces each read of a global name or property
    /// chain.
    globals: FxHashMap<NodeId, Constant>,
    typeofs: TypeofBindings,
    /// Reads of the global constructors in `builtins::constructor_index` that
    /// no binding, assignment, `eval`, or `with` statement can change.
    constructors: IdSet<NodeId>,
    /// Reads of the global `Math` object that no binding, assignment, property
    /// mutation, `eval`, or `with` statement can change.
    math_reads: IdSet<NodeId>,
    has_math_reads: bool,
    /// Whether the program mentions `String.prototype`, so that the string
    /// methods may not be the built-in ones.
    string_prototype_used: bool,
    /// Whether static methods on the global `Number` object (such as
    /// `Number.isNaN`) are unshadowed and unpatched.
    number_static_safe: bool,
    /// Whether static methods on the global `String` object (such as
    /// `String.fromCharCode`) are unshadowed and unpatched.
    string_static_safe: bool,
    /// Whether the program mentions `Array.prototype`, so that array methods
    /// may not be the built-in ones.
    array_prototype_used: bool,
    unused: IdSet<NodeId>,
    /// Names of function declarations that are removed.
    removed_functions: IdSet<NodeId>,
    /// Unused names of function and class expressions that are removed.
    unused_names: IdSet<NodeId>,
    /// Assignments to dead bindings or their properties, replaced with their values.
    dropped_writes: IdSet<NodeId>,
    /// Names of class declarations that are replaced with their heritage.
    removed_classes: IdSet<NodeId>,
    /// Classes that their heritage keeps; see `reduce::keeps_heritage`.
    kept_heritage: IdSet<NodeId>,
    /// The constant that replaces each read of an inlined binding.
    inlined: FxHashMap<NodeId, Constant>,
    /// Removed bindings whose initializers are constants that are not
    /// folded yet, or are in code that a decided branch skips.
    constant_bindings: IdSet<NodeId>,
    /// Reads that cannot throw and whose removal cannot make a declaration
    /// removable.
    pure_reads: IdSet<NodeId>,
    /// References to bindings declared in functions and not visible to
    /// dynamic lookup. Reading such a binding again right after a read
    /// cannot throw or run code, and resolving it has no effects.
    local_references: IdSet<NodeId>,
    /// Local identifier references whose binding is initialized and never
    /// reassigned, safe as a hoisted member assignment base.
    stable_bases: IdSet<NodeId>,
    /// References to movable local functions with exactly two live uses.
    two_use_functions: IdSet<NodeId>,
    /// Reads in `globals` or `inlined`, which most reads are not.
    replaced: IdSet<NodeId>,
    /// Bindings of `const` declarations that cannot become `let`.
    kept_consts: IdSet<NodeId>,
    /// The parameters that each function keeps, by function node.
    parameters: FxHashMap<NodeId, parameters::Kept>,
    /// The arguments that each call keeps after trimming unused pure trailing
    /// arguments and middle IIFE arguments, by call node.
    trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
    /// Direct calls to trivial multi-call local wrapper functions to inline,
    /// by call node.
    wrapper_calls: FxHashMap<NodeId, reduce::WrapperBody>,
    /// Single-use functions that move to their use.
    moved: MovedFunctions,
    /// Calls and chains that `drop_console` replaces with `void 0`.
    dropped_calls: IdSet<NodeId>,
    /// Branches whose tests the analysis found constant, with whether the
    /// first branch is kept; see `Reduction::branches`. The traversal
    /// removes the other branch even when it cannot fold the test itself,
    /// because the analysis already counts the reads there as removed.
    branches: FxHashMap<NodeId, bool>,
    /// Calls of `pure_funcs`, found before their callees are renamed.
    pure_calls: IdSet<NodeId>,
    /// Function bodies in strict code, whose `"use strict"` directives have
    /// no effect.
    strict_bodies: IdSet<NodeId>,
    /// The bindings of `catch` clauses without uses, which are removed.
    unused_catch_params: IdSet<NodeId>,
    /// Functions whose calls become their values; see `iife`.
    inline: iife::Inline,
    /// Statements after a jump that the traversal removes; see
    /// `Reduction::unreachable`.
    unreachable: IdSet<NodeId>,
    collapse: Collapse,
    property_renames: PropertyRenames,
}

impl Candidates {
    fn build(
        ast: &mut AstCtx<'_>,
        options: &CompressOptions,
        mangle: Option<&MangleOptions>,
    ) -> Self {
        let mut candidates = Self::default();
        if !options.global_defs
            && !options.collapse_vars
            && !options.comparisons
            && !options.conditionals
            && !options.const_to_let
            && !options.iife_params
            && options.keep_fargs
            && !options.pristine_globals
            && !options.reduce_funcs
            && !options.reduce_vars
            && !options.side_effects
            && !options.typeofs
            && !options.unused
            && !options.directives
            && !options.dead_code
            && !options.inline
            && !options.drop_console
            && options.pure_funcs.is_empty()
            && options.defines.is_empty()
            && mangle.is_none()
        {
            return candidates;
        }
        let (ast, semantic) = analyze(ast, AnalyzeOptions::default())
            .semantic
            .into_parts();
        // SAFETY: Candidates only use handles from this AST and its fresh model.
        let ast = unsafe { ast.ast_mut() };
        // Dynamic lookup can observe declarations absent from the static use index.
        let dynamic = DynamicScopes::build(ast, &semantic);
        let renames = if let Some(mangle) = mangle {
            crate::mangle_private::rename(
                ast,
                &semantic,
                mangle.keep_fn_names,
                mangle.keep_class_names,
                &mangle.reserved,
            );
            let renames = Renames::build(ast, &semantic, &dynamic, mangle);
            if let Some(props) = &mangle.props {
                let keep_names = (mangle.keep_fn_names, mangle.keep_class_names);
                candidates.property_renames =
                    PropertyRenames::build(ast, &semantic, props, keep_names);
            }
            renames
        } else {
            Renames::default()
        };
        let track_math = options.pristine_globals && (options.evaluate || options.target >= 2016);
        let track_globals =
            (options.collapse_vars || track_math) && options.pristine_globals && dynamic.is_empty();
        // The analyses that compare positions in the tree take them from the
        // walk that scans the declarations.
        let positions = options.conditionals
            || options.unused
            || options.reduce_vars
            || options.collapse_vars
            || options.reduce_funcs
            || options.side_effects
            || options.iife_params
            || options.inline
            || options.dead_code
            || !options.keep_fargs
            || track_globals;
        let (mut declarations, order) = if positions {
            Declarations::scan(ast, &semantic, options, track_globals)
        } else {
            Default::default()
        };
        let scope_info = ScopeInfo::build(
            ast,
            &semantic,
            options.directives,
            options.collapse_vars || options.conditionals,
            &mut candidates.strict_bodies,
            &mut candidates.kept_heritage,
        );
        let mut collapse = (options.collapse_vars || options.conditionals)
            .then(|| collapse::Builder::new(track_globals));
        let mut starts =
            ParameterStarts::new(&order, scope_info.len(), &declarations.parameter_ends);
        let root_program = ast.root_program().node_id();
        let is_module = ast.source_type() == SourceType::Module;
        let track_stable = options.conditionals && options.target >= 2020;
        let track_immutable = options.conditionals && options.target >= 2021;
        let track_catch_params = options.unused && options.target >= 2019;
        let find_arguments = options.collapse_vars
            || options.conditionals
            || options.reduce_funcs
            || options.iife_params
            || options.side_effects
            || !options.keep_fargs
            || track_immutable;
        let outermost_loops = if track_stable && track_immutable && !declarations.loops.is_empty() {
            let mut stack: Vec<Extent> = Vec::new();
            for &loop_extent in &declarations.loops {
                while stack.last().is_some_and(|&prev| loop_extent.contains(prev)) {
                    stack.pop();
                }
                stack.push(loop_extent);
            }
            debug_assert!(stack.windows(2).all(|pair| pair[0].end <= pair[1].start));
            stack
        } else {
            Vec::new()
        };
        let mut stable_symbols = IdSet::default();
        let mut stable_ref_count = 0usize;
        let mut check_consts = IdSet::default();
        let mut in_function = IdSet::default();
        let mut has_in_function = false;
        // The bindings of `catch` clauses that are identifiers, which are
        // removed when they are unused.
        let mut catch_params = IdSet::default();
        // Functions whose own `arguments` object is referenced.
        let mut own_arguments = IdSet::default();
        // Used names of function and class expressions.
        let mut expression_names = Vec::new();
        // Unused `let` and `const` bindings, which stay when they keep a
        // function in a nested block from binding its name in the enclosing
        // function.
        let mut unused_lexical = Vec::new();
        let mut has_immutable_candidates = false;
        // Parameter symbols that are candidates for `immutable_bindings` once
        // `own_arguments` is known.
        let mut immutable_params = Vec::new();
        let mut symbol_count = 0usize;
        for entry in semantic.iter_symbols() {
            symbol_count = entry.id.index() + 1;
            let flags = entry.symbol.flags;
            if positions {
                declarations.record_block_function(ast, &semantic, entry.id, entry.symbol);
            }
            if find_arguments
                && entry.symbol.name.len() == 9
                && ast.get_wtf8(entry.symbol.name).as_bytes() == b"arguments"
            {
                for &id in semantic.uses(entry.id) {
                    let reference = semantic.reference(id);
                    if reference.resolution() == NameResolution::Resolved(entry.id) {
                        add_own_arguments(ast, &semantic, reference.scope, &mut own_arguments);
                    }
                }
            }
            let mut decls = semantic.declarations(entry.id);
            let has_multiple_decls = decls.len() > 1;
            let first_decl = decls.next();
            let is_dynamic = if dynamic.is_empty() {
                false
            } else {
                first_decl.is_some_and(|decl| {
                    dynamic.is_visible(decl.scope)
                        || (has_multiple_decls
                            && semantic
                                .declarations(entry.id)
                                .skip(1)
                                .any(|d| dynamic.is_visible(d.scope)))
                })
            };
            if options.const_to_let && flags.contains(SymbolFlags::CONST_VAR) {
                declarations::classify_const(
                    &semantic,
                    entry.id,
                    flags,
                    is_dynamic,
                    first_decl,
                    has_multiple_decls,
                    &mut candidates.kept_consts,
                    &mut check_consts,
                );
            }
            // Dynamic lookup can read or write these bindings at any time.
            // Leaving them out of `in_function` also keeps reductions away.
            if is_dynamic {
                continue;
            }
            let Some(declaration) = first_decl else {
                continue;
            };
            if has_multiple_decls {
                continue;
            }
            if track_catch_params
                && flags.contains(SymbolFlags::CATCH_VAR)
                && is_catch_param_decl(ast, &semantic, declaration)
            {
                catch_params.insert(entry.id);
            }
            // In `catch (e) { var e = 1 }`, the initializer writes the catch
            // parameter, not the `var` binding, so neither binding has all
            // its writes in its references.
            if semantic.linked_symbols(entry.id).nth(1).is_some()
                && semantic
                    .linked_symbols(entry.id)
                    .any(|id| semantic.symbol(id).flags.contains(SymbolFlags::CATCH_VAR))
            {
                continue;
            }
            let uses = semantic.uses(entry.id);
            if !uses.is_empty()
                && let Some(collapse) = &mut collapse
            {
                collapse.symbol(
                    ast,
                    &semantic,
                    &scope_info,
                    &mut starts,
                    entry.id,
                    entry.symbol.name,
                    flags,
                    declaration,
                );
            }
            if options.unused
                && (!options.keep_fn_names && flags.contains(SymbolFlags::FUNCTION_EXPRESSION)
                    || !options.keep_class_names && flags.contains(SymbolFlags::CLASS_EXPRESSION))
            {
                if uses.is_empty() {
                    candidates.unused_names.insert(declaration.node);
                } else {
                    expression_names.push((entry.id, declaration.node));
                }
            }
            let top_level = scope_info.top_level(declaration.scope);
            if track_stable && (!top_level || is_module) && !uses.is_empty() {
                stable_symbols.insert(entry.id);
                stable_ref_count += uses.len();
                if track_immutable {
                    if !flags.intersects(
                        SymbolFlags::CONST_VAR
                            | SymbolFlags::IMPORT
                            | SymbolFlags::IMPORT_EQUALS
                            | SymbolFlags::FUNCTION_EXPRESSION
                            | SymbolFlags::CLASS_EXPRESSION
                            | SymbolFlags::CLASS,
                    ) {
                        candidates.writable_bindings.insert(entry.id);
                    }
                    if !flags.intersects(SymbolFlags::IMPORT | SymbolFlags::IMPORT_EQUALS)
                        && (!flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                            || (!scope_info.in_generator(declaration.scope)
                                && (outermost_loops.is_empty()
                                    || !in_outermost_loop(
                                        &outermost_loops,
                                        order.extent(declaration.node),
                                    ))))
                    {
                        candidates.immutable_bindings.insert(entry.id);
                        has_immutable_candidates = true;
                        if declaration.flags.contains(SymbolFlags::PARAMETER) {
                            immutable_params
                                .push((entry.id, semantic.scope(declaration.scope).node));
                        }
                    }
                }
            }
            // Exports and `export { a }` specifiers, which are not identifier
            // references, keep a top-level binding.
            let local_binding = !top_level
                || options.top_level
                    && !flags.contains(SymbolFlags::EXPORTED)
                    && uses.iter().all(|&id| {
                        ast.node_kind(semantic.reference(id).node) == NodeKind::IdentifierReference
                    });
            if local_binding {
                in_function.insert(entry.id);
                has_in_function = true;
                if options.conditionals
                    && flags.contains(SymbolFlags::BLOCK_SCOPED_VAR)
                    && !uses.is_empty()
                    && ast.node_kind(semantic.scope(declaration.scope).node)
                        != NodeKind::SwitchStatement
                    && let Some(decl) = declarations.statement(entry.id, declaration.node)
                    && uses
                        .iter()
                        .all(|&id| !semantic.reference(id).flags.is_write())
                {
                    let decl_scope = declaration.scope;
                    let end = decl.extent.end;
                    for &id in uses {
                        let reference = semantic.reference(id);
                        if reference.resolution() == NameResolution::Resolved(entry.id)
                            && reference.flags.is_read_only()
                            && order.start(reference.node) >= end
                            && !crosses_closure_or_class(&semantic, reference.scope, decl_scope)
                        {
                            candidates.stable_bases.insert(reference.node);
                        }
                    }
                }
                if options.unused && uses.is_empty() {
                    if flags.contains(SymbolFlags::BLOCK_SCOPED_VAR) {
                        unused_lexical.push((entry.symbol.name, declaration.node));
                    } else {
                        candidates.unused.insert(declaration.node);
                    }
                }
            }
        }
        let node_count = ast.node_count();
        let has_stable_symbols = stable_ref_count > 0;
        if has_stable_symbols {
            candidates.stable_bindings = StableBindings::with_capacity(stable_ref_count);
        }
        let track_local_refs =
            (options.conditionals || options.comparisons || options.evaluate) && has_in_function;
        if track_local_refs {
            candidates.local_references = IdSet::with_capacity(node_count);
        }
        let mut stable_sorted = true;
        let mut last_stable_node = NodeId::from_usize(0);
        let mut kept_const_symbols = IdSet::default();
        // Constructor names that the program assigns.
        let mut written_constructors = 0u32;
        let mut constructor_reads: Vec<(NodeId, u8)> = Vec::new();
        let mut math_written = false;
        let mut math_candidates = Vec::new();
        let defines = Defines::new(ast, &options.defines);
        let has_define_names = !defines.names.is_empty();
        let has_define_chains = !defines.chains.is_empty();
        let mut console = IdSet::default();
        let mut chain_roots = IdSet::default();
        // Symbols with a use that does not only read them, such as a write.
        let mut not_read_only = IdSet::default();
        for entry in semantic.iter_references() {
            let reference = entry.reference;
            if !reference.flags.is_read_only() {
                for candidate in semantic.reference_candidates(entry.id) {
                    not_read_only.insert(candidate);
                }
            }
            let resolution = reference.resolution();
            let unresolved_name = match resolution {
                NameResolution::Unresolved => {
                    let name = ast.get_utf8(reference.name);
                    if find_arguments && name == "arguments" {
                        add_own_arguments(ast, &semantic, reference.scope, &mut own_arguments);
                    }
                    Some(name)
                }
                NameResolution::Uncertain { .. } => {
                    if find_arguments
                        && reference.name.len() == 9
                        && ast.get_utf8(reference.name) == "arguments"
                    {
                        add_own_arguments(ast, &semantic, reference.scope, &mut own_arguments);
                    }
                    None
                }
                NameResolution::Resolved(_) => None,
            };
            if let Some(collapse) = &mut collapse {
                collapse.reference(
                    ast,
                    &dynamic,
                    &mut candidates.collapse,
                    reference,
                    unresolved_name,
                );
            }
            match resolution {
                NameResolution::Unresolved => {
                    let name = unresolved_name.unwrap();
                    if options.pristine_globals
                        && let Some(index) = builtins::constructor_index(name.as_bytes())
                    {
                        if reference.flags.is_write() {
                            written_constructors |= 1u32 << index;
                        } else if !dynamic.shadows(reference.scope)
                            && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                        {
                            constructor_reads.push((reference.node, index as u8));
                        }
                    }
                    if track_math && dynamic.is_empty() && name == "Math" {
                        if reference.flags.is_write() {
                            math_written = true;
                        } else if !dynamic.shadows(reference.scope)
                            && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                        {
                            math_candidates.push(reference.node);
                        }
                    }
                    if reference.flags.is_read_only() && !dynamic.shadows(reference.scope) {
                        if options.drop_console && name == "console" {
                            console.insert(reference.node);
                        }
                        if has_define_chains && defines.is_chain_root(name) {
                            chain_roots.insert(reference.node);
                        }
                        let global =
                            if has_define_names && let Some(&constant) = defines.names.get(name) {
                                constant
                            } else if !options.global_defs {
                                continue;
                            } else {
                                match name {
                                    "undefined" => Constant::Undefined,
                                    "Infinity" => Constant::Number(f64::INFINITY),
                                    "NaN" => Constant::Number(f64::NAN),
                                    _ => continue,
                                }
                            };
                        candidates.globals.insert(reference.node, global);
                        candidates.replaced.insert(reference.node);
                    }
                }
                NameResolution::Resolved(symbol) => {
                    if has_stable_symbols && stable_symbols.contains(symbol) {
                        if reference.node < last_stable_node {
                            stable_sorted = false;
                        }
                        last_stable_node = reference.node;
                        candidates
                            .stable_bindings
                            .entries
                            .push((reference.node, symbol));
                    }
                    if has_immutable_candidates && reference.flags.is_write() {
                        candidates.immutable_bindings.remove(symbol);
                    }
                    if options.const_to_let
                        && (reference.flags.is_write() && check_consts.contains(symbol)
                            || is_module
                                && check_consts.contains(symbol)
                                && ast.node_kind(reference.node) == NodeKind::IdentifierName)
                    {
                        kept_const_symbols.insert(symbol);
                    }
                    if track_local_refs && in_function.contains(symbol) {
                        candidates.local_references.insert(reference.node);
                    }
                }
                NameResolution::Uncertain { .. } => {
                    if has_immutable_candidates && reference.flags.is_write() {
                        for candidate in semantic.reference_candidates(entry.id) {
                            candidates.immutable_bindings.remove(candidate);
                        }
                    }
                    if options.const_to_let
                        && (reference.flags.is_write()
                            || is_module
                                && ast.node_kind(reference.node) == NodeKind::IdentifierName)
                    {
                        for candidate in semantic.reference_candidates(entry.id) {
                            if check_consts.contains(candidate) {
                                kept_const_symbols.insert(candidate);
                            }
                        }
                    }
                }
            }
        }
        candidates.stable_bindings.finish(stable_sorted);
        for symbol in kept_const_symbols.iter() {
            for declaration in semantic.declarations(symbol) {
                candidates.kept_consts.insert(declaration.node);
            }
        }
        candidates.string_prototype_used =
            declarations.patched_globals & (1 << collapse::STRING_INDEX) != 0;
        let mut number_static_safe = declarations.patched_globals & (1 << collapse::NUMBER_INDEX)
            == 0
            && dynamic.is_empty()
            && written_constructors & (1u32 << builtins::NUMBER) == 0;
        let mut string_static_safe = !candidates.string_prototype_used
            && dynamic.is_empty()
            && written_constructors & (1u32 << builtins::STRING) == 0;
        written_constructors |= if track_globals {
            declarations.patched_numeric_globals
        } else {
            builtins::NUMERIC_GLOBALS_MASK
        };
        for (node, index) in constructor_reads {
            if written_constructors & (1u32 << index) == 0 {
                candidates.constructors.insert(node);
                let index = usize::from(index);
                if index == builtins::NUMBER && !declarations.safe_global_reads.contains(node) {
                    number_static_safe = false;
                } else if index == builtins::STRING
                    && !declarations.safe_global_reads.contains(node)
                {
                    string_static_safe = false;
                }
            }
        }
        candidates.number_static_safe = number_static_safe;
        candidates.string_static_safe = string_static_safe;
        for (symbol, function) in immutable_params {
            if own_arguments.contains(function) {
                candidates.immutable_bindings.remove(symbol);
            }
        }
        candidates.array_prototype_used =
            !track_globals || declarations.patched_globals & (1 << collapse::ARRAY_INDEX) != 0;
        if !math_candidates.is_empty()
            && !math_written
            && declarations.patched_globals & (1 << collapse::MATH_INDEX) == 0
            && math_candidates
                .iter()
                .all(|&node| declarations.safe_global_reads.contains(node))
        {
            candidates.has_math_reads = true;
            for node in math_candidates {
                candidates.math_reads.insert(node);
            }
        }
        if let Some(collapse) = collapse {
            collapse.finish(
                &semantic,
                &order,
                &scope_info,
                &dynamic,
                &own_arguments,
                node_count,
                declarations.patched_globals,
                &declarations.safe_global_reads,
                &mut candidates.collapse,
            );
            if options.conditionals {
                candidates.stable_bases.extend_intersection(
                    &candidates.local_references,
                    candidates.collapse.stable(),
                );
            }
        }

        if !defines.chains.is_empty() {
            for (node, constant) in defines.chain_reads(ast, &chain_roots) {
                candidates.globals.insert(node, constant);
                candidates.replaced.insert(node);
            }
        }
        // User constants that writes and `delete` operands keep. Writes to
        // properties of `undefined`, `NaN`, and `Infinity` behave the same
        // after the replacement, and the traversal keeps `delete` operands.
        if !options.defines.is_empty() {
            for node in defines::kept_reads(ast) {
                if candidates.globals.remove(&node).is_some() {
                    candidates.replaced.remove(node);
                }
            }
        }

        // Removed calls do not evaluate their arguments.
        let mut removed_code = if options.drop_console {
            calls::console_calls(ast, &console)
        } else {
            Vec::new()
        };
        for &node in &removed_code {
            candidates.dropped_calls.insert(node);
        }

        let mut removed_returns = Vec::new();
        if options.conditionals && options.target >= 2020 {
            let removable_temp = |symbol| {
                options.unused
                    && in_function.contains(symbol)
                    && semantic.uses(symbol).len() == 3
                    && semantic
                        .declarations(symbol)
                        .next()
                        .and_then(|decl| declarations.statement(symbol, decl.node))
                        .is_some_and(|decl| decl.kind == VariableKind::Var)
            };
            for &(node, _) in &declarations.branches {
                if let NodeKindData::ConditionalExpression(conditional) = ast.kind_data(node)
                    && let Some(rewrite) = modern::NullishRewrite::plan(
                        ast,
                        &candidates,
                        conditional,
                        removable_temp,
                        &mut removed_code,
                    )
                {
                    candidates.nullish_rewrites.insert(node, rewrite);
                }
            }
            modern::plan_return_guards(
                ast,
                &mut candidates,
                &declarations.statement_lists,
                removable_temp,
                &mut removed_code,
                &mut removed_returns,
            );
            if !candidates.nullish_rewrites.is_empty() {
                declarations
                    .branches
                    .retain(|(node, _)| !candidates.nullish_rewrites.contains_key(node));
            }
        }
        let name_length = |ast: &Ast<'_>, node: NodeId| match semantic
            .symbol_of(node)
            .and_then(|symbol| renames.symbol_slot(symbol))
        {
            Some(slot) => renames.names[slot].len() as usize,
            None => match ast.kind_data(node) {
                NodeKindData::BindingIdentifier(binding) => ast.get_utf8(binding.name(ast)).len(),
                _ => usize::MAX / 4,
            },
        };
        let context = reduce::Context {
            semantic: &semantic,
            options,
            in_function: &in_function,
            globals: &candidates.globals,
            globals_set: &candidates.replaced,
            name_length: &name_length,
            renames: &renames,
            removed_code: &removed_code,
            dropped_calls: &candidates.dropped_calls,
            dynamic: &dynamic,
            own_arguments: &own_arguments,
            order: &order,
            not_read_only: &not_read_only,
        };
        let mut reduction = Reduction::build(ast, &context, &mut declarations);
        // One scan of the symbols collects the reads that `collapse_vars` can
        // target and, with `side_effects`, the reads of initialized bindings
        // that cannot throw. The latter join the dropped reads, which become
        // `pure_reads`.
        let collect_pure = options.side_effects && symbol_count > 0;
        if options.collapse_vars || collect_pure {
            let mut grew = false;
            let drop_fn_expr_names = options.unused && !options.keep_fn_names;
            let has_dynamic = !dynamic.is_empty();
            for entry in semantic.iter_symbols() {
                if options.collapse_vars {
                    reduction.collect_collapse_read(
                        ast,
                        &context,
                        &declarations,
                        entry.id,
                        entry.symbol,
                    );
                }
                if !collect_pure {
                    continue;
                }
                let uses = semantic.uses(entry.id);
                if uses.is_empty() {
                    continue;
                }
                let flags = entry.symbol.flags;
                if !is_initialized(flags)
                    // A function expression loses an unused name.
                    || (drop_fn_expr_names && flags.contains(SymbolFlags::FUNCTION_EXPRESSION))
                    || reduction.removable.contains(entry.id)
                    // An unused `catch` binding is removed.
                    || catch_params.contains(entry.id)
                {
                    continue;
                }
                let start = if !has_dynamic && !flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
                    if !flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR) {
                        0
                    } else {
                        let scope = semantic.declaration(entry.symbol.declaration).scope;
                        match starts.get(ast, &semantic, flags, scope) {
                            Some(start) => start,
                            None => continue,
                        }
                    }
                } else {
                    let mut param_scope = None;
                    let mut excluded = false;
                    for declaration in semantic.declarations(entry.id) {
                        if (has_dynamic && dynamic.is_visible(declaration.scope))
                            || (declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                                && semantic.scope(declaration.scope).kind == ScopeKind::Global)
                        {
                            excluded = true;
                            break;
                        }
                        if param_scope.is_none()
                            && declaration
                                .flags
                                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                        {
                            param_scope = Some(declaration.scope);
                        }
                    }
                    if excluded {
                        continue;
                    }
                    match param_scope {
                        Some(scope) => match starts.get(ast, &semantic, flags, scope) {
                            Some(start) => start,
                            None => continue,
                        },
                        None => {
                            if flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR) {
                                continue;
                            }
                            0
                        }
                    }
                };
                if !grew {
                    reduction.dropped_reads.grow_to(node_count);
                    grew = true;
                }
                if start == 0 {
                    for &ref_id in uses {
                        let reference = semantic.reference(ref_id);
                        if reference.resolution() == NameResolution::Resolved(entry.id)
                            && reference.flags.is_read_only()
                        {
                            reduction.dropped_reads.insert(reference.node);
                        }
                    }
                } else {
                    for &ref_id in uses {
                        let reference = semantic.reference(ref_id);
                        if reference.resolution() == NameResolution::Resolved(entry.id)
                            && reference.flags.is_read_only()
                            && order.start(reference.node) >= start
                        {
                            reduction.dropped_reads.insert(reference.node);
                        }
                    }
                }
            }
            if options.collapse_vars && options.unused {
                reduction.collect_single_read_writes(ast, &context, &declarations);
            }
        }
        if options.conditionals && options.reduce_funcs {
            for symbol in reduction.moved.pending_symbols() {
                let mut uses = reduction.live_uses(&semantic, symbol);
                if let (Some(a), Some(b), None) = (uses.next(), uses.next(), uses.next()) {
                    candidates
                        .two_use_functions
                        .insert(semantic.reference(a).node);
                    candidates
                        .two_use_functions
                        .insert(semantic.reference(b).node);
                }
            }
        }
        for (name, node) in unused_lexical {
            if !reduction.blocks_function(ast, name) {
                candidates.unused.insert(node);
            }
        }
        // A name whose uses are all in removed code, such as the `console`
        // calls that `drop_console` removes, is unused.
        for (symbol, node) in expression_names {
            if !reduction.is_used(&semantic, symbol) {
                candidates.unused_names.insert(node);
            }
        }
        for symbol in catch_params.iter() {
            if !reduction.is_used(&semantic, symbol)
                && let Some(declaration) = semantic.declarations(symbol).next()
                && !redeclares_catch_param(ast, &semantic, symbol, declaration.scope)
            {
                candidates.unused_catch_params.insert(declaration.node);
            }
        }
        if options.inline {
            candidates.inline = iife::Inline::build(
                ast,
                &semantic,
                &dynamic,
                &not_read_only,
                &declarations,
                &reduction,
            );
        }
        candidates.moved = std::mem::take(&mut reduction.moved);
        candidates.removed_functions = reduction.functions;
        candidates.dropped_writes = std::mem::take(&mut reduction.dropped_writes);
        candidates.removed_classes = std::mem::take(&mut reduction.classes);
        // The analysis removed these reads with the unused values that hold
        // them.
        candidates.pure_reads = std::mem::take(&mut reduction.dropped_reads);
        candidates.unused.extend(&reduction.removed);
        candidates.unused.extend(&reduction.extracted);
        candidates.replaced.extend(&reduction.inlined_set);
        candidates.inlined = reduction.inlined;
        candidates.constant_bindings = reduction.constant_bindings;
        candidates.branches = std::mem::take(&mut reduction.branches);
        candidates.unreachable = std::mem::take(&mut reduction.unreachable);
        for node in removed_returns {
            candidates.unreachable.insert(node);
        }
        candidates.parameters = std::mem::take(&mut reduction.parameters);
        candidates.trimmed_args = std::mem::take(&mut reduction.trimmed_args);
        candidates.wrapper_calls = std::mem::take(&mut reduction.wrapper_calls);
        candidates.collapse.set_reads(
            reduction.collapse_reads,
            reduction.collapse_pairs,
            reduction.single_writes,
        );

        if !options.pure_funcs.is_empty() {
            let mut pure_roots = IdSet::default();
            let mut has_pure_roots = false;
            for entry in semantic.iter_references() {
                let reference = entry.reference;
                let name = ast.get_utf8(reference.name);
                if !reference.flags.is_read_only()
                    || !options
                        .pure_funcs
                        .iter()
                        .any(|callee| callee.split('.').next() == Some(name))
                {
                    continue;
                }
                // Removing the callee could leave its declaration without
                // uses, which only a later pass would remove. A name that
                // `with` or direct `eval` can resolve can name another
                // function.
                let kept = dynamic.shadows(reference.scope)
                    || match reference.resolution() {
                        NameResolution::Resolved(symbol) => reduction.removable.contains(symbol),
                        NameResolution::Uncertain { .. } => true,
                        NameResolution::Unresolved => false,
                    };
                if !kept {
                    pure_roots.insert(reference.node);
                    has_pure_roots = true;
                }
            }
            if has_pure_roots {
                candidates.pure_calls = calls::pure_calls(ast, &pure_roots, &options.pure_funcs);
            }
        }

        if options.typeofs {
            if !positions {
                for entry in semantic.iter_symbols() {
                    collect_typeof_symbol(
                        &semantic,
                        &dynamic,
                        root_program,
                        entry.id,
                        None,
                        &mut candidates.typeofs.reads,
                    );
                }
            } else if let Some(first_fn) = declarations.typeof_fn {
                if declarations.typeof_functions.is_empty()
                    && !candidates.moved.functions.contains(first_fn)
                    && let Some(scope_id) = semantic.scope_of(first_fn)
                    && semantic
                        .scope(scope_id)
                        .parent
                        .and_then(|parent| scope_info.enclosing_function(parent))
                        .is_none_or(|enc| semantic.scope(enc).node == root_program)
                {
                    collect_typeof_scope(
                        &semantic,
                        &dynamic,
                        root_program,
                        scope_id,
                        &mut candidates.typeofs.reads,
                    );
                } else {
                    let mut typeof_scopes = IdSet::default();
                    let mut worklist: Vec<ScopeId> = Vec::new();
                    for fn_node in std::iter::once(first_fn)
                        .chain(declarations.typeof_functions.iter().copied())
                    {
                        if let Some(scope_id) = semantic.scope_of(fn_node) {
                            worklist.push(scope_id);
                        }
                    }
                    while let Some(start) = worklist.pop() {
                        let mut cur = scope_info.enclosing_function(start);
                        while let Some(id) = cur {
                            let scope = semantic.scope(id);
                            if scope.kind == ScopeKind::Function && scope.node != root_program {
                                if !typeof_scopes.insert(id) {
                                    break;
                                }
                                collect_typeof_scope(
                                    &semantic,
                                    &dynamic,
                                    root_program,
                                    id,
                                    &mut candidates.typeofs.reads,
                                );
                                if candidates.moved.functions.contains(scope.node)
                                    && let Some(&target_ref) =
                                        candidates.moved.targets.get(&scope.node)
                                {
                                    worklist.push(semantic.reference(target_ref).scope);
                                }
                            }
                            cur = scope
                                .parent
                                .and_then(|parent| scope_info.enclosing_function(parent));
                        }
                    }
                }
            }
            candidates.typeofs.finish();
        }

        renames.apply(ast, &semantic);
        candidates
    }
}

pub(super) fn compress(
    ast: &mut AstCtx<'_>,
    mut options: CompressOptions,
    mangle: Option<&MangleOptions>,
) {
    options.const_to_let &= options.target >= 2015;
    let candidates = Candidates::build(ast, &options, mangle);
    // SAFETY: Compression keeps all handles within their originating AST.
    let ast = unsafe { ast.ast_mut() };
    let program = ast.root_program();
    let node_flags = if options.collapse_vars || options.inline {
        vec![0; ast.node_count()]
    } else {
        Vec::new()
    };
    let root_flags = if matches!(
        ast.source_type(),
        SourceType::Module | SourceType::Unambiguous
    ) {
        FUNCTION_CAN_SUSPEND
    } else {
        0
    };
    let mut compressor = Compressor {
        options,
        candidates,
        deleted_globals: IdSet::default(),
        deleted_reads: IdSet::default(),
        primitive_bindings: IdSet::default(),
        pending_typeofs: Vec::new(),
        hoisted: Vec::new(),
        unnamed: IdSet::default(),
        statement_list: StatementList::default(),
        collapse_buffers: collapse::Buffers::default(),
        collapse_seq_buffers: collapse::Buffers::default(),
        collapse_pure: collapse::PureReads::default(),
        collapse_depth: 0,
        effects: Cell::default(),
        function_tail: Vec::new(),
        node_flags,
        function_flags: root_flags,
        derived_this: false,
        removed_reads: RefCell::default(),
        bindings: Vec::new(),
        var_scopes: vec![None],
        extracted: IdSet::default(),
        extracted_len: 0,
        trailing: FxHashSet::default(),
        converted_arrows: IdSet::default(),
    };
    compressor.walk_program(ast, program);
    inline::drop_stale_annotations(ast);
}

/// Bit in `Compressor::function_flags`: innermost open function is an async generator.
const FUNCTION_ASYNC_GENERATOR: u8 = 1;
/// Bit in `Compressor::function_flags`: current context can contain `await` or `yield`.
const FUNCTION_CAN_SUSPEND: u8 = 2;

/// Compression and mangling state for one direct bottom-up traversal.
///
/// Children are compressed and renamed before their parent's exit logic, so
/// exit rewrites see final children. Entry checks decide from original syntax,
/// before any child is rewritten.
struct Compressor {
    options: CompressOptions,
    candidates: Candidates,
    /// Global reads and property chains that are `delete` operands, which
    /// are kept. Reads inside the operands, such as computed keys, are
    /// replaced.
    deleted_globals: IdSet<NodeId>,
    /// Reads of inlined bindings that are `delete` operands.
    deleted_reads: IdSet<NodeId>,
    primitive_bindings: IdSet<NodeId>,
    pending_typeofs: Vec<TypeofRewrite>,
    /// Hoisted declarations in open functions. Each function's entries are
    /// dropped when it exits.
    hoisted: Vec<Hoisted>,
    /// The `(0, value)` sequences that `keep_unnamed` builds.
    unnamed: IdSet<NodeId>,
    statement_list: StatementList,
    /// Buffers of `collapse_list`.
    collapse_buffers: collapse::Buffers,
    /// Buffers of `collapse_sequence`.
    collapse_seq_buffers: collapse::Buffers,
    /// The values that the current `collapse_vars` walk for several reads
    /// moves.
    collapse_pure: collapse::PureReads,
    /// The number of expressions that enclose the expression that the
    /// current `collapse_vars` walk visits, from the outermost target.
    collapse_depth: u32,
    /// Buffer of `drop_value`.
    effects: Cell<Vec<Expr>>,
    /// Buffer of `compress_tail`.
    function_tail: Vec<Stmt>,
    /// Per-node persisted position flags (bits `4..=7`) indexed by node id,
    /// populated only on surviving nodes that `collapse_vars` or
    /// `iife::Substitute` may revisit:
    /// - bit `4`: `REFERENCE_POSITION`
    /// - bit `5`: `KEPT_MEMBER`
    /// - bit `6`: `TYPEOF_MEMBER`
    /// - bit `7`: `NAMING_POSITION`
    node_flags: Vec<booleans::Flags>,
    /// Flags for the current execution context (program root, open function,
    /// or static block): `FUNCTION_ASYNC_GENERATOR`, `FUNCTION_CAN_SUSPEND`.
    function_flags: u8,
    /// Whether the innermost open non-arrow function is a derived class
    /// constructor (where `this` may be uninitialized before `super()`).
    derived_this: bool,
    /// Repeated reads of local bindings that the conditionals rewrite
    /// removed, for `collapse_vars`; see `Collapse::pairs`.
    removed_reads: RefCell<booleans::RemovedReads>,
    /// Buffer of binding identifiers.
    bindings: Vec<BindingIdentifier>,
    /// Each open scope of `var` declarations, or `None` where `hoist_vars`
    /// does not apply: the program and class static blocks.
    var_scopes: Vec<Option<vars::Scope>>,
    /// Unused declarators whose initializers can have side effects. When
    /// the traversal exits their statement, each is replaced with the side
    /// effects of its initializer; see `extract_unused`.
    extracted: IdSet<NodeId>,
    /// Number of active entries in `extracted`.
    extracted_len: usize,
    /// Unused declarators with side effects at the end of a declaration
    /// that keeps other declarators. When the statement list that holds the
    /// declaration is compressed, their side effects move into a statement
    /// after it; see `split_trailing`.
    trailing: FxHashSet<NodeId>,
    /// Arrow functions created from IIFEs during this traversal, which are
    /// already verified free of function-context references (`this`,
    /// `arguments`, `super`, `new.target`, direct `eval`, `await`, `yield`).
    converted_arrows: IdSet<NodeId>,
}

/// A `"u" < typeof a` comparison of a local `var` binding.
struct TypeofRewrite {
    binary: BinaryExpression,
    argument: Expr,
    binding: NodeId,
}

/// Whether walking up from `scope` to `target` crosses a function, class, or
/// static block boundary (so code in `scope` could execute before a lexical
/// declarator in `target`).
fn crosses_closure_or_class(semantic: &Semantic<'_>, mut scope: ScopeId, target: ScopeId) -> bool {
    while scope != target {
        let data = semantic.scope(scope);
        if matches!(
            data.kind,
            ScopeKind::Function | ScopeKind::Class | ScopeKind::StaticBlock
        ) {
            return true;
        }
        let Some(parent) = data.parent else {
            return true;
        };
        scope = parent;
    }
    false
}

/// Adds the function whose own `arguments` object a reference in `scope`
/// names. Arrow functions do not have their own.
fn add_own_arguments(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    scope: ScopeId,
    functions: &mut IdSet<NodeId>,
) {
    let mut scope = Some(scope);
    while let Some(id) = scope {
        let entry = semantic.scope(id);
        if entry.kind == ScopeKind::Function
            && entry.flags.arguments_barrier
            && ast.node_kind(entry.node) == NodeKind::Function
        {
            functions.insert(entry.node);
            break;
        }
        scope = entry.parent;
    }
}

/// Whether every declaration of a symbol initializes it before code can read
/// it, so a read cannot throw. Lexical declarations have a temporal dead zone,
/// and imports can be read before their module runs.
fn is_initialized(flags: SymbolFlags) -> bool {
    flags.intersects(
        SymbolFlags::FUNCTION_SCOPED_VAR
            | SymbolFlags::FUNCTION
            | SymbolFlags::PARAMETER
            | SymbolFlags::CATCH_VAR
            | SymbolFlags::FUNCTION_EXPRESSION,
    ) && !flags.intersects(
        SymbolFlags::BLOCK_SCOPED_VAR
            | SymbolFlags::CONST_VAR
            | SymbolFlags::CLASS
            | SymbolFlags::CLASS_EXPRESSION
            | SymbolFlags::IMPORT
            | SymbolFlags::IMPORT_EQUALS,
    )
}

/// Whether a declaration is a `var` in the global scope of a script. Such a
/// binding is a property of the global object, which can be an accessor
/// defined before the script runs.
fn is_global_var(scope: ScopeKind, flags: SymbolFlags) -> bool {
    scope == ScopeKind::Global && flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
}

/// Whether a binding pattern contains any expression (default initializer or
/// computed property key) that could evaluate before a binding is initialized.
fn pattern_has_expr(ast: &Ast<'_>, node: NodeId) -> bool {
    match ast.kind_data(node) {
        NodeKindData::BindingIdentifier(_) => false,
        NodeKindData::AssignmentPattern(_) => true,
        NodeKindData::BindingRestElement(rest) => {
            pattern_has_expr(ast, rest.argument(ast).node_id())
        }
        NodeKindData::ArrayPattern(array) => {
            array.elements(ast).iter().any(|element| {
                ast.get_node_in_sub_range(element)
                    .is_some_and(|el| pattern_has_expr(ast, el.node_id()))
            }) || array
                .rest(ast)
                .is_some_and(|rest| pattern_has_expr(ast, rest.node_id()))
        }
        NodeKindData::ObjectPattern(object) => {
            object.properties(ast).iter().any(|prop| {
                let prop = ast.get_node_in_sub_range(prop);
                prop.computed(ast) || pattern_has_expr(ast, prop.value(ast).node_id())
            }) || object
                .rest(ast)
                .is_some_and(|rest| pattern_has_expr(ast, rest.node_id()))
        }
        _ => true,
    }
}

/// Whether a formal parameter list contains any expression (default
/// initializer, computed destructuring key, or parameter decorator).
fn params_have_expr(ast: &Ast<'_>, params: FormalParameters) -> bool {
    for item in params.items(ast).iter() {
        let item = ast.get_node_in_sub_range(item);
        let FormalParameterItemData::FormalParameter(param) = ast.formal_parameter_item_data(item)
        else {
            return true;
        };
        if param.initializer(ast).is_some() || !param.decorators(ast).is_empty() {
            return true;
        }
        let pattern = param.pattern(ast);
        if !matches!(
            ast.formal_parameter_pattern_data(pattern),
            FormalParameterPatternData::BindingIdentifier(_)
        ) && pattern_has_expr(ast, pattern.node_id())
        {
            return true;
        }
    }
    if let Some(rest) = params.rest(ast) {
        let arg = rest.argument(ast);
        if !matches!(
            ast.formal_parameter_pattern_data(arg),
            FormalParameterPatternData::BindingIdentifier(_)
        ) && pattern_has_expr(ast, arg.node_id())
        {
            return true;
        }
    }
    false
}

/// The tree position from which reads of a parameter or `catch` binding in
/// `scope` are initialized. Returns `Some(0)` when the parameter list or
/// `catch` pattern contains no expressions, so every resolved reference occurs
/// after parameter initialization.
fn parameters_end(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    order: &TreeOrder,
    scope: ScopeId,
) -> Option<u32> {
    let scope_data = semantic.scope(scope);
    let pattern = match ast.kind_data(scope_data.node) {
        NodeKindData::Function(function) => {
            if scope_data.function_body.is_none() {
                return Some(0);
            }
            function.params(ast).node_id()
        }
        NodeKindData::ArrowFunctionExpression(arrow) => {
            let params = arrow.params(ast);
            let has_expr = match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::FunctionBody(_) => scope_data.function_body.is_some(),
                ArrowFunctionBodyData::Expr(_) => params_have_expr(ast, params),
            };
            if !has_expr {
                return Some(0);
            }
            params.node_id()
        }
        NodeKindData::CatchClause(catch) => {
            let param = catch.param(ast)?;
            if matches!(
                ast.binding_pattern_data(param),
                BindingPatternData::BindingIdentifier(_)
            ) || !pattern_has_expr(ast, param.node_id())
            {
                return Some(0);
            }
            param.node_id()
        }
        _ => return None,
    };
    Some(order.extent(pattern).end)
}

/// Per-scope metadata precomputed in one pass over `semantic.iter_scopes()`.
pub(super) struct ScopeInfo {
    entries: Vec<ScopeEntryInfo>,
}

#[derive(Clone, Copy, Default)]
struct ScopeEntryInfo {
    /// Nearest enclosing `ScopeKind::Function` or `ScopeKind::StaticBlock`
    /// scope (including this scope itself), or `None` outside them.
    enclosing_function: Option<ScopeId>,
    /// Whether no enclosing non-program `Function` or `FunctionBody` scope
    /// wraps this scope.
    top_level: bool,
    /// Whether this scope is in the body of a generator function, outside
    /// nested functions and class static blocks.
    in_generator: bool,
    /// Whether this scope is in strict mode.
    strict: bool,
}

impl ScopeInfo {
    fn build(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        collect_directives: bool,
        track_generators: bool,
        strict_bodies: &mut IdSet<NodeId>,
        kept_heritage: &mut IdSet<NodeId>,
    ) -> Self {
        let root_program = ast.root_program().node_id();
        let scopes = semantic.iter_scopes();
        let mut entries: Vec<ScopeEntryInfo> =
            Vec::with_capacity(scopes.size_hint().1.unwrap_or(0));
        let mut has_directives: Option<bool> = None;
        // Scopes are created before their descendants, in id order.
        for entry in scopes {
            let index = entry.id.index();
            let scope = entry.scope;
            let parent = scope.parent.map(|id| entries[id.index()]);
            let top_level = match scope.kind {
                ScopeKind::Function | ScopeKind::FunctionBody => scope.node == root_program,
                _ => parent.is_none_or(|parent| parent.top_level),
            };
            let mut in_generator = false;
            match scope.kind {
                ScopeKind::Block | ScopeKind::FunctionBody | ScopeKind::With => {
                    in_generator = parent.is_some_and(|parent| parent.in_generator);
                }
                ScopeKind::Function => {
                    let parent_strict = collect_directives
                        && parent.is_some_and(|parent| parent.strict)
                        && *has_directives.get_or_insert_with(|| {
                            ast.node_kinds().raw.contains(&NodeKind::Directive)
                        });
                    let check_generator = track_generators
                        && scope.flags.arguments_barrier
                        && scope.node != root_program;
                    if parent_strict || check_generator {
                        match ast.kind_data(scope.node) {
                            NodeKindData::Function(function) => {
                                if check_generator {
                                    in_generator = function.generator(ast);
                                }
                                if parent_strict {
                                    let body = function.body(ast);
                                    if !body.directives(ast).is_empty() {
                                        strict_bodies.insert(body.node_id());
                                    }
                                }
                            }
                            NodeKindData::ArrowFunctionExpression(arrow) if parent_strict => {
                                if let ArrowFunctionBodyData::FunctionBody(body) =
                                    ast.arrow_function_body_data(arrow.body(ast))
                                    && !body.directives(ast).is_empty()
                                {
                                    strict_bodies.insert(body.node_id());
                                }
                            }
                            _ => {}
                        }
                    }
                }
                ScopeKind::Class => {
                    if let NodeKindData::Class(class) = ast.kind_data(scope.node)
                        && reduce::keeps_heritage(ast, semantic, class)
                    {
                        kept_heritage.insert(scope.node);
                    }
                }
                _ => {}
            }
            let enclosing_function = match scope.kind {
                ScopeKind::Function | ScopeKind::StaticBlock => Some(entry.id),
                _ => parent.and_then(|parent| parent.enclosing_function),
            };
            let info = ScopeEntryInfo {
                enclosing_function,
                top_level,
                in_generator,
                strict: scope.flags.strict,
            };
            if index == entries.len() {
                entries.push(info);
            } else {
                entries.resize(index + 1, ScopeEntryInfo::default());
                entries[index] = info;
            }
        }
        Self { entries }
    }

    #[inline]
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub(super) fn top_level(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].top_level
    }

    #[inline]
    pub(super) fn in_generator(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].in_generator
    }

    #[inline]
    pub(super) fn enclosing_function(&self, scope: ScopeId) -> Option<ScopeId> {
        self.entries[scope.index()].enclosing_function
    }
}

/// `parameters_end` for each scope. The parameters of a function share their
/// scope, so each scope is looked up once.
struct ParameterStarts<'o> {
    order: &'o TreeOrder,
    scope_count: usize,
    starts: Vec<u32>,
}

impl<'o> ParameterStarts<'o> {
    const UNCOMPUTED: u32 = u32::MAX;
    const NONE: u32 = u32::MAX - 1;

    /// `parameter_ends` holds the scopes of the functions that the tree walk
    /// found, with their `parameters_end` values.
    fn new(order: &'o TreeOrder, scope_count: usize, parameter_ends: &[(ScopeId, u32)]) -> Self {
        let mut starts = Vec::new();
        if !parameter_ends.is_empty() {
            starts.resize(scope_count, Self::UNCOMPUTED);
            for &(scope, end) in parameter_ends {
                debug_assert!(end < Self::NONE);
                if let Some(start) = starts.get_mut(scope.index()) {
                    *start = end;
                }
            }
        }
        Self {
            order,
            scope_count,
            starts,
        }
    }

    /// The tree position from which reads of a symbol whose declaration with
    /// `flags` is in `scope` are initialized, or `0` when always initialized.
    fn get(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        flags: SymbolFlags,
        scope: ScopeId,
    ) -> Option<u32> {
        if !flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR) {
            return Some(0);
        }
        let index = scope.index();
        if self.starts.is_empty() {
            self.starts = vec![Self::UNCOMPUTED; self.scope_count.max(index + 1)];
        } else if index >= self.starts.len() {
            self.starts.resize(index + 1, Self::UNCOMPUTED);
        }
        let cached = self.starts[index];
        if cached != Self::UNCOMPUTED {
            let start = (cached != Self::NONE).then_some(cached);
            debug_assert_eq!(start, parameters_end(ast, semantic, self.order, scope));
            return start;
        }
        let start = parameters_end(ast, semantic, self.order, scope);
        let encoded = match start {
            Some(end) => {
                debug_assert!(end < Self::NONE);
                end
            }
            None => Self::NONE,
        };
        self.starts[index] = encoded;
        start
    }
}

/// Whether a declared binding starts with a known primitive value.
fn primitive_initializer(ast: &Ast<'_>, declarator: VariableDeclarator) -> bool {
    declarator
        .init(ast)
        .is_none_or(|expr| Value::of(ast, expr).is_some())
}

/// The length of a constant substitution in a template, at most: the code
/// generator can print a number shorter than `reduce::cost` counts, as
/// `1e5` for `100000` or `.5` for `0.5`.
fn substitution_length(value: Value<'_>, booleans: bool) -> usize {
    let length = reduce::cost(value, booleans).unwrap_or(usize::MAX / 4);
    let Value::Number(number) = value else {
        return length;
    };
    if !number.is_finite() {
        return length;
    }
    let mut buffer = zmij_ecma::Buffer::new();
    let text = buffer.format_finite(number.abs());
    let zeros = text.len() - text.trim_end_matches('0').len();
    let compact = if let Some(fraction) = text.strip_prefix("0.") {
        fraction.len() + 1
    } else if zeros > 2 && !text.contains(['.', 'e']) {
        text.len() - zeros + 1 + zeros.to_string().len()
    } else {
        text.len()
    };
    length.min(usize::from(number.is_sign_negative()) + compact)
}

/// The length of `text` printed as a string literal, as the code generator
/// prints it: in the quotes that `text` holds fewer of, with escapes for
/// those quotes, backslashes, line breaks, and some other characters.
fn quoted_length(text: &Wtf8) -> usize {
    let bytes = text.as_bytes();
    let count = |byte: u8| bytes.iter().filter(|&&other| other == byte).count();
    let escapes: usize = bytes
        .iter()
        .map(|byte| match byte {
            b'\\' | b'\n' | b'\r' | 0 | 8 | 11 | 12 => 1,
            7 | 27 => 3,
            _ => 0,
        })
        .sum();
    // `\u2028`, `\u2029`, `\uFEFF`, and lone surrogates take three bytes in
    // WTF-8 and print as six-byte `\uXXXX` escapes.
    let separators = bytes
        .windows(3)
        .filter(|window| {
            matches!(
                window,
                [0xe2, 0x80, 0xa8 | 0xa9] | [0xef, 0xbb, 0xbf] | [0xed, 0xa0..=0xbf, 0x80..=0xbf]
            )
        })
        .count();
    bytes.len() + 2 + count(b'"').min(count(b'\'')) + escapes + 3 * separators
}

/// The printed length of `text` as a template literal quasi (without backticks).
fn template_quasi_length(text: &Wtf8) -> usize {
    let bytes = text.as_bytes();
    let mut extra = 0usize;
    for (i, &byte) in bytes.iter().enumerate() {
        extra += match byte {
            b'`' | b'\\' | b'\r' | 8 | 11 | 12 => 1,
            0 => {
                if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                    3
                } else {
                    1
                }
            }
            7 | 27 => 3,
            b'$' if bytes.get(i + 1) == Some(&b'{') => 1,
            _ => 0,
        };
    }
    let escapes = bytes
        .windows(3)
        .filter(|window| {
            matches!(
                window,
                [0xe2, 0x80, 0xa8 | 0xa9] | [0xef, 0xbb, 0xbf] | [0xed, 0xa0..=0xbf, 0x80..=0xbf]
            )
        })
        .count();
    bytes.len() + extra + 3 * escapes
}

fn number(ast: &mut Ast<'_>, span: Span, value: f64) -> Expr {
    Expr::NumericLiteral(ast.numeric_literal(span, value, None))
}

/// Emits `(0, value)` where a bare expression would keep a reference or acquire a name.
fn unbound_value(ast: &mut Ast<'_>, span: Span, value: Expr) -> Expr {
    let zero = number(ast, span, 0.0);
    let expressions = ast.add_sub_range([zero, value]);
    Expr::SequenceExpression(ast.sequence_expression(span, expressions))
}

fn undefined(ast: &mut Ast<'_>, span: Span) -> Expr {
    let zero = number(ast, span, 0.0);
    Expr::UnaryExpression(ast.unary_expression(span, zero, UnaryOperator::Void))
}

fn is_undefined_string(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(expr), ExprData::StringLiteral(literal)
        if ast.get_wtf8(literal.value(ast)).as_bytes() == b"undefined")
}

/// Whether `declaration` is the identifier that a `catch` clause binds, as `e`
/// in `catch (e) {}`.
fn is_catch_param_decl(ast: &Ast<'_>, semantic: &Semantic<'_>, declaration: Declaration) -> bool {
    let NodeKindData::CatchClause(clause) = ast.kind_data(semantic.scope(declaration.scope).node)
    else {
        return false;
    };
    clause.param(ast).is_some_and(|param| {
        matches!(ast.binding_pattern_data(param),
            BindingPatternData::BindingIdentifier(binding) if binding.node_id() == declaration.node)
    })
}

/// Whether a `var` declaration in the `catch` clause of `scope` writes the
/// name of its binding `symbol`, as in `catch (e) { var e = 1; }`,
/// `catch (e) { var { a: e } = b; }`, and
/// `catch (e) { for (var e in a); }`. Such a declaration writes the binding
/// of the clause, not the variable that it declares, so the binding is
/// kept.
fn redeclares_catch_param(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    symbol: SymbolId,
    scope: ScopeId,
) -> bool {
    struct Redeclaration<'a, 'b> {
        ast: &'b Ast<'a>,
        name: &'b [u8],
        /// The functions and classes around the current node, whose `var`
        /// declarations declare their own bindings.
        depth: usize,
        found: bool,
    }
    /// Finds a binding of the name, also in a pattern, as `{ a: e }`.
    struct Binds<'a, 'b> {
        ast: &'b Ast<'a>,
        name: &'b [u8],
        found: bool,
    }
    impl<'a> Visit<'a> for Binds<'a, '_> {
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        fn enter_node(&mut self, node: NodeKindData) {
            if let NodeKindData::BindingIdentifier(binding) = node {
                self.found |= self.ast.get_utf8(binding.name(self.ast)).as_bytes() == self.name;
            }
        }
    }
    impl Redeclaration<'_, '_> {
        fn declares(&self, declarator: VariableDeclarator) -> bool {
            let mut binds = Binds {
                ast: self.ast,
                name: self.name,
                found: false,
            };
            declarator.id(self.ast).visit_with(&mut binds);
            binds.found
        }

        /// Whether `declaration` is a `var` declaration that declares the
        /// name in a declarator that `writes` accepts.
        fn declares_in(
            &self,
            declaration: VariableDeclaration,
            writes: impl Fn(VariableDeclarator) -> bool,
        ) -> bool {
            self.depth == 0
                && declaration.kind(self.ast) == VariableKind::Var
                && declaration.declarators(self.ast).iter().any(|id| {
                    let declarator = self.ast.get_node_in_sub_range(id);
                    writes(declarator) && self.declares(declarator)
                })
        }
    }
    impl<'a> Visit<'a> for Redeclaration<'a, '_> {
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        fn enter_node(&mut self, node: NodeKindData) {
            let left = match node {
                NodeKindData::Function(_)
                | NodeKindData::ArrowFunctionExpression(_)
                | NodeKindData::Class(_) => {
                    self.depth += 1;
                    return;
                }
                NodeKindData::VariableDeclaration(declaration) => {
                    let ast = self.ast;
                    self.found |=
                        self.declares_in(declaration, |declarator| declarator.init(ast).is_some());
                    return;
                }
                NodeKindData::ForInStatement(statement) => statement.left(self.ast),
                NodeKindData::ForOfStatement(statement) => statement.left(self.ast),
                _ => return,
            };
            if let ForStatementLeftData::VariableDeclaration(declaration) =
                self.ast.for_statement_left_data(left)
            {
                self.found |= self.declares_in(declaration, |_| true);
            }
        }

        fn leave_node(&mut self, node: NodeKindData) {
            if matches!(
                node,
                NodeKindData::Function(_)
                    | NodeKindData::ArrowFunctionExpression(_)
                    | NodeKindData::Class(_)
            ) {
                self.depth -= 1;
            }
        }
    }

    let clause = semantic.scope(scope).node;
    let NodeKindData::CatchClause(clause) = ast.kind_data(clause) else {
        return true;
    };
    let name = ast.get_wtf8(semantic.symbol(symbol).name);
    let mut finder = Redeclaration {
        ast,
        name: name.as_bytes(),
        depth: 0,
        found: false,
    };
    clause.body(ast).visit_with(&mut finder);
    finder.found
}

/// The directives of a body without the `"use strict"` directives that have
/// no effect: all of them in `strict` code, and repeated ones otherwise.
/// Returns `None` when none is removed. A directive that a following string
/// statement would replace is kept.
fn redundant_directives(
    ast: &mut Ast<'_>,
    directives: SubRange<Directive>,
    body: SubRange<Stmt>,
    strict: bool,
) -> Option<SubRange<Directive>> {
    let mut seen = strict;
    let mut kept = Vec::new();
    let mut removed = false;
    for id in directives.iter() {
        let directive = ast.get_node_in_sub_range(id);
        if ast.get_utf8(directive.value(ast)) == "use strict" {
            if seen {
                removed = true;
                continue;
            }
            seen = true;
        }
        kept.push(directive);
    }
    if !removed {
        return None;
    }
    // Without directives, a leading string statement would become one.
    if kept.is_empty()
        && body.get_node(ast, 0).is_some_and(|statement| {
            matches!(ast.stmt_data(statement), StmtData::ExpressionStatement(statement)
                if matches!(ast.expr_data(statement.expression(ast)), ExprData::StringLiteral(_)))
        })
    {
        return None;
    }
    Some(ast.add_sub_range(kept))
}

/// Replaces a method of an object literal that only returns a value with an
/// arrow function, as in `{ a(b) { return b; } }` to `{ a: (b) => b }`, when
/// the method does not read `this`, `arguments`, `super`, or `new.target`,
/// including through direct `eval`. An arrow takes these from its surroundings. The
/// arrow function gets the name of the key too. `__proto__` keeps its
/// method, because `__proto__: a` sets the prototype.
fn method_to_arrow(ast: &mut Ast<'_>, property: ObjectProperty, target: u16) {
    if !property.method(ast) || property.kind(ast) != PropertyKind::Init {
        return;
    }
    let key = property.key(ast);
    let proto = match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(name) => ast.get_utf8(name.name(ast)) == "__proto__",
        PropertyKeyData::Expr(expr) if !property.computed(ast) => {
            matches!(ast.expr_data(expr), ExprData::StringLiteral(literal)
                if ast.get_wtf8(literal.value(ast)).as_bytes() == b"__proto__")
        }
        _ => false,
    };
    if proto {
        return;
    }
    let ExprData::Function(function) = ast.expr_data(property.value(ast)) else {
        return;
    };
    if function.generator(ast)
        || function.id(ast).is_some()
        || (function.r#async(ast) && target < 2017)
    {
        return;
    }
    let body = function.body(ast);
    let statements = body.body(ast);
    if !body.directives(ast).is_empty() || statements.len() != 1 {
        return;
    }
    let Some(StmtData::ReturnStatement(statement)) = statements
        .get_node(ast, 0)
        .map(|statement| ast.stmt_data(statement))
    else {
        return;
    };
    let Some(value) = statement.argument(ast) else {
        return;
    };
    let mut finder = FunctionContext { ast, found: false };
    function.visit_with(&mut finder);
    if finder.found {
        return;
    }
    let span = function.span(ast);
    let r#async = function.r#async(ast);
    let params = function.params(ast);
    let arrow = ast.expr_arrow_function_expression(
        span,
        true,
        r#async,
        None,
        params,
        None,
        ArrowFunctionBody::Expr(value),
    );
    property.set_value(ast, arrow);
    property.set_method(ast, false);
}

/// Finds reads of `this`, `arguments`, `super`, `new.target`, and direct `eval` calls,
/// also in nested functions and classes, which is conservative. Also finds
/// the names `await` and `yield`, which are keywords in an arrow function
/// or a returned value in an async function or a generator.
struct FunctionContext<'a, 'b> {
    ast: &'b Ast<'a>,
    found: bool,
}

impl<'a> Visit<'a> for FunctionContext<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_decl(&mut self, node: Decl) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        self.found = true;
    }

    #[inline]
    fn visit_super(&mut self, _node: Super) {
        self.found = true;
    }

    #[inline]
    fn visit_meta_property(&mut self, _node: MetaProperty) {
        self.found = true;
    }

    #[inline]
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.found {
            return;
        }
        if crate::dynamic::direct_eval(self.ast, node).is_some() {
            self.found = true;
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if !self.found
            && matches!(
                self.ast.get_utf8(node.name(self.ast)),
                "arguments" | "await" | "yield"
            )
        {
            self.found = true;
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.found && matches!(self.ast.get_utf8(node.name(self.ast)), "await" | "yield") {
            self.found = true;
        }
    }
}

/// Finds reads of `this`, `arguments`, `super`, `new.target`, direct `eval`,
/// and the names `await` and `yield` in a function's own context, stopping at
/// nested non-arrow `Function` boundaries, class member bodies, and already
/// verified converted arrows.
struct ArrowContext<'a, 'b> {
    ast: &'b Ast<'a>,
    root: NodeId,
    converted_arrows: &'b IdSet<NodeId>,
    found: bool,
}

impl<'a> Visit<'a> for ArrowContext<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_function(&mut self, node: Function) {
        if self.found || node.node_id() != self.root {
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if self.found || self.converted_arrows.contains(node.node_id()) {
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_class(&mut self, node: Class) {
        if self.found {
            return;
        }
        let ast = self.ast;
        for id in node.decorators(ast).iter() {
            ast.get_node_in_sub_range(id).visit_with(self);
        }
        if let Some(super_class) = node.super_class(ast) {
            super_class.visit_with(self);
        }
        for id in node.body(ast).body(ast).iter() {
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    for id in method.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                    }
                    if method.computed(ast) {
                        method.key(ast).visit_with(self);
                    }
                }
                ClassElementData::PropertyDefinition(property) => {
                    for id in property.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                    }
                    if property.computed(ast) {
                        property.key(ast).visit_with(self);
                    }
                }
                ClassElementData::StaticBlock(_)
                | ClassElementData::TsMethodDefinition(_)
                | ClassElementData::TsIndexSignature(_) => {}
            }
        }
    }

    fn enter_node(&mut self, node: NodeKindData) {
        if self.found {
            return;
        }
        self.found = match node {
            NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::MetaProperty(_) => true,
            NodeKindData::CallExpression(call) => {
                crate::dynamic::direct_eval(self.ast, call).is_some()
            }
            NodeKindData::IdentifierReference(reference) => {
                matches!(
                    self.ast.get_utf8(reference.name(self.ast)),
                    "arguments" | "await" | "yield"
                )
            }
            NodeKindData::BindingIdentifier(binding) => {
                matches!(self.ast.get_utf8(binding.name(self.ast)), "await" | "yield")
            }
            _ => false,
        };
    }
}

/// Whether `params` binds any parameter name more than once (allowed in
/// non-strict `function`, but an early `SyntaxError` in arrow functions).
fn has_duplicate_params(ast: &Ast<'_>, params: FormalParameters) -> bool {
    let items = params.items(ast);
    let rest = params.rest(ast);
    if rest.is_none()
        && items.len() <= 1
        && items.get_node(ast, 0).is_none_or(|item| {
            matches!(
                ast.formal_parameter_item_data(item),
                FormalParameterItemData::FormalParameter(param)
                    if matches!(
                        ast.formal_parameter_pattern_data(param.pattern(ast)),
                        FormalParameterPatternData::BindingIdentifier(_)
                    )
            )
        })
    {
        return false;
    }
    let mut names = Vec::new();
    for id in items.iter() {
        if let FormalParameterItemData::FormalParameter(param) =
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(id))
            && collect_formal_param_names(ast, param.pattern(ast), &mut names)
        {
            return true;
        }
    }
    if let Some(rest) = rest
        && collect_formal_param_names(ast, rest.argument(ast), &mut names)
    {
        return true;
    }
    false
}

fn push_unique_name<'a>(name: &'a str, names: &mut Vec<&'a str>) -> bool {
    if names.contains(&name) {
        return true;
    }
    names.push(name);
    false
}

fn collect_formal_param_names<'a>(
    ast: &Ast<'a>,
    pattern: FormalParameterPattern,
    names: &mut Vec<&'a str>,
) -> bool {
    match ast.formal_parameter_pattern_data(pattern) {
        FormalParameterPatternData::BindingIdentifier(binding) => {
            push_unique_name(ast.get_utf8(binding.name(ast)), names)
        }
        FormalParameterPatternData::ArrayPattern(pattern) => {
            collect_array_pattern_names(ast, pattern, names)
        }
        FormalParameterPatternData::ObjectPattern(pattern) => {
            collect_object_pattern_names(ast, pattern, names)
        }
    }
}

fn collect_binding_pattern_names<'a>(
    ast: &Ast<'a>,
    pattern: BindingPattern,
    names: &mut Vec<&'a str>,
) -> bool {
    match ast.binding_pattern_data(pattern) {
        BindingPatternData::BindingIdentifier(binding) => {
            push_unique_name(ast.get_utf8(binding.name(ast)), names)
        }
        BindingPatternData::AssignmentPattern(pattern) => {
            collect_binding_pattern_names(ast, pattern.left(ast), names)
        }
        BindingPatternData::BindingRestElement(rest) => {
            collect_binding_pattern_names(ast, rest.argument(ast), names)
        }
        BindingPatternData::ArrayPattern(pattern) => {
            collect_array_pattern_names(ast, pattern, names)
        }
        BindingPatternData::ObjectPattern(pattern) => {
            collect_object_pattern_names(ast, pattern, names)
        }
        BindingPatternData::SimpleAssignmentTarget(_) => false,
    }
}

fn collect_array_pattern_names<'a>(
    ast: &Ast<'a>,
    pattern: ArrayPattern,
    names: &mut Vec<&'a str>,
) -> bool {
    for id in pattern.elements(ast).iter() {
        if let Some(element) = ast.get_node_in_sub_range(id)
            && collect_binding_pattern_names(ast, element, names)
        {
            return true;
        }
    }
    if let Some(rest) = pattern.rest(ast)
        && collect_binding_pattern_names(ast, rest.argument(ast), names)
    {
        return true;
    }
    false
}

fn collect_object_pattern_names<'a>(
    ast: &Ast<'a>,
    pattern: ObjectPattern,
    names: &mut Vec<&'a str>,
) -> bool {
    for id in pattern.properties(ast).iter() {
        let property = ast.get_node_in_sub_range(id);
        if collect_binding_pattern_names(ast, property.value(ast), names) {
            return true;
        }
    }
    if let Some(rest) = pattern.rest(ast)
        && collect_binding_pattern_names(ast, rest.argument(ast), names)
    {
        return true;
    }
    false
}

/// Replaces the block body of an arrow function that only returns a value
/// with the value, as in `() => { return a; }` to `() => a`.
fn concise_arrow_body(ast: &mut Ast<'_>, node: ArrowFunctionExpression) {
    if node.expression(ast) {
        return;
    }
    let ArrowFunctionBodyData::FunctionBody(body) = ast.arrow_function_body_data(node.body(ast))
    else {
        return;
    };
    let statements = body.body(ast);
    if !body.directives(ast).is_empty() || statements.len() != 1 {
        return;
    }
    let Some(statement) = statements.get_node(ast, 0) else {
        return;
    };
    let StmtData::ReturnStatement(statement) = ast.stmt_data(statement) else {
        return;
    };
    let Some(value) = statement.argument(ast) else {
        return;
    };
    node.set_expression(ast, true);
    node.set_body(ast, ArrowFunctionBody::Expr(value));
}

/// The name of the identifier that a shorthand binding property binds.
fn binding_name(ast: &Ast<'_>, pattern: BindingPattern) -> Option<AstUtf8> {
    match ast.binding_pattern_data(pattern) {
        BindingPatternData::BindingIdentifier(binding) => Some(binding.name(ast)),
        BindingPatternData::SimpleAssignmentTarget(target) => {
            match ast.simple_assignment_target_data(target) {
                SimpleAssignmentTargetData::IdentifierReference(reference) => {
                    Some(reference.name(ast))
                }
                _ => None,
            }
        }
        BindingPatternData::AssignmentPattern(pattern) => binding_name(ast, pattern.left(ast)),
        _ => None,
    }
}

/// Updates a property's `shorthand` flag after its key or value may have
/// changed: expands `{ a }` when its value no longer matches its key, and
/// emits `{ a }` for `{ a: a }` when `allow_shorthand` is true (excluding
/// `{ __proto__: __proto__ }`, which sets the prototype).
fn update_shorthand(ast: &mut Ast<'_>, node: ObjectProperty, allow_shorthand: bool) {
    let matching_key = if !node.computed(ast)
        && !node.method(ast)
        && node.kind(ast) == PropertyKind::Init
        && let (PropertyKeyData::IdentifierName(key), ExprData::IdentifierReference(value)) = (
            ast.property_key_data(node.key(ast)),
            ast.expr_data(node.value(ast)),
        )
        && ast.get_utf8(key.name(ast)) == ast.get_utf8(value.name(ast))
    {
        Some(key.name(ast))
    } else {
        None
    };
    if node.shorthand(ast) {
        if matching_key.is_none() {
            node.set_shorthand(ast, false);
        }
    } else if allow_shorthand
        && let Some(key_name) = matching_key
        && ast.get_utf8(key_name) != "__proto__"
    {
        node.set_shorthand(ast, true);
    }
}

/// Whether a shorthand property's key still spells `name`.
fn key_is(ast: &Ast<'_>, key: PropertyKey, name: Option<AstUtf8>) -> bool {
    matches!(ast.property_key_data(key), PropertyKeyData::IdentifierName(key)
        if name.is_some_and(|name| ast.get_utf8(name) == ast.get_utf8(key.name(ast))))
}

impl Compressor {
    /// Renames a property key whose name is mangled.
    #[inline]
    fn rename_property(&self, ast: &mut Ast<'_>, key: PropertyKey) {
        let renames = &self.candidates.property_renames;
        if !renames.is_empty() {
            renames.rename_key(ast, key);
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_node_flags(&mut self, index: usize) {
        self.node_flags.resize(index + 1, 0);
    }

    #[inline(always)]
    pub(super) fn set_node_flag(&mut self, id: NodeId, flag: booleans::Flags) {
        let index = id.index();
        if index >= self.node_flags.len() {
            self.grow_node_flags(index);
        }
        self.node_flags[index] |= flag;
    }

    #[inline(always)]
    pub(super) fn node_flags_of(&self, id: NodeId) -> booleans::Flags {
        self.node_flags.get(id.index()).copied().unwrap_or(0)
    }

    #[inline(always)]
    pub(super) fn has_node_flag(&self, id: NodeId, flag: booleans::Flags) -> bool {
        self.node_flags_of(id) & flag != 0
    }

    #[inline(always)]
    pub(super) fn take_node_flag(&mut self, id: NodeId, flag: booleans::Flags) -> bool {
        let Some(slot) = self.node_flags.get_mut(id.index()) else {
            return false;
        };
        let had = *slot & flag != 0;
        if had {
            *slot &= !flag;
        }
        had
    }

    #[inline]
    fn insert_extracted(&mut self, id: NodeId) {
        if self.extracted.insert(id) {
            self.extracted_len += 1;
        }
    }

    #[inline]
    fn remove_extracted(&mut self, id: NodeId) -> bool {
        if self.extracted.remove(id) {
            self.extracted_len -= 1;
            true
        } else {
            false
        }
    }

    fn removable(&self, ast: &Ast<'_>, declarator: VariableDeclarator) -> bool {
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            return false;
        };
        let binding = binding.node_id();
        self.candidates.constant_bindings.contains(binding)
            || self.candidates.moved.declarators.contains(binding)
            || self.candidates.unused.contains(binding)
                && declarator.init(ast).is_none_or(|expr| {
                    // The analysis treats the reads that are replaced with
                    // constants as constants too, and drops the reads of
                    // local bindings that cannot throw; see
                    // `Reduction::container`.
                    let pure = |node: NodeId| {
                        self.candidates.replaced.contains(node)
                            || self.candidates.pure_reads.contains(node)
                    };
                    !effects::may_have_side_effects_with(ast, expr, &pure)
                })
    }

    /// Whether `declarator` binds an unused name with an initializer that
    /// can have side effects, which `removable` keeps. An initializer that
    /// takes its name from the binding keeps it when `keep_fn_names` or
    /// `keep_class_names` keeps the name, as the class in
    /// `let A = class { static { f(this.name) } }`.
    fn extractable(&self, ast: &Ast<'_>, declarator: VariableDeclarator) -> bool {
        matches!(ast.binding_pattern_data(declarator.id(ast)),
            BindingPatternData::BindingIdentifier(binding)
                if self.candidates.unused.contains(binding.node_id()))
            && declarator.init(ast).is_some_and(|init| {
                !crate::mangle::takes_name(
                    ast,
                    init,
                    self.options.keep_fn_names,
                    self.options.keep_class_names,
                )
            })
            && !self.removable(ast, declarator)
    }

    /// Records the declarators of a declaration statement that
    /// `extract_unused` replaces with the side effects of their initializers.
    /// The side effects move into the initializer of the next declarator
    /// that is kept, or into an expression statement when no declarator is
    /// kept. The declarators that no kept initializer follows in a
    /// declaration that keeps others are recorded in `trailing` instead,
    /// which splits the declaration; see `split_declaration`.
    /// The analysis removes the reads in the parts of the initializers that
    /// the side effects leave out, so each recorded declarator must be
    /// replaced.
    ///
    /// The side effects do not move into the initializer of a kept
    /// declarator past a kept `let` declarator without an initializer,
    /// which would initialize its binding before them, or into an
    /// initializer that gives its name to an anonymous function or class
    /// whose name `keep_fn_names` or `keep_class_names` keeps, as in
    /// `let a = function () {}`.
    fn mark_extracted(
        &mut self,
        ast: &Ast<'_>,
        kind: VariableKind,
        declarators: SubRange<VariableDeclarator>,
    ) {
        if !declarators.iter().any(|id| {
            let declarator = ast.get_node_in_sub_range(id);
            matches!(
                ast.binding_pattern_data(declarator.id(ast)),
                BindingPatternData::BindingIdentifier(binding)
                    if self.candidates.unused.contains(binding.node_id())
            ) && declarator.init(ast).is_some()
        }) {
            return;
        }
        let declarators: Vec<_> = declarators
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let extractable: Vec<_> = declarators
            .iter()
            .map(|declarator| self.extractable(ast, *declarator))
            .collect();
        if !extractable.contains(&true) {
            return;
        }
        let all = declarators
            .iter()
            .zip(&extractable)
            .all(|(declarator, extractable)| *extractable || self.removable(ast, *declarator));
        let lexical = kind != VariableKind::Var;
        let (functions, classes) = (self.options.keep_fn_names, self.options.keep_class_names);
        // Whether a kept initializer that can take the side effects follows.
        let mut followed = all;
        for (declarator, extractable) in declarators.iter().zip(extractable).rev() {
            if extractable {
                if followed {
                    self.insert_extracted(declarator.node_id());
                } else {
                    self.trailing.insert(declarator.node_id());
                }
            } else if !self.removable(ast, *declarator) {
                match declarator.init(ast) {
                    Some(init) => {
                        followed = !crate::mangle::takes_name(ast, init, functions, classes);
                    }
                    None if lexical => followed = false,
                    None => {}
                }
            }
        }
    }

    /// Splits the declarations in `list` at the declarators in `trailing`;
    /// see `split_declaration`. Values moved into later reads before the
    /// list is compressed, so a declaration can have lost the declarators
    /// that it kept.
    fn split_trailing(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        if self.trailing.is_empty()
            || !list.iter().any(|id| {
                let statement = ast.get_node_in_sub_range(id);
                if ast.node_kind(statement.node_id()) != NodeKind::VariableDeclaration {
                    return false;
                }
                let StmtData::Declaration(declaration) = ast.stmt_data(statement) else {
                    return false;
                };
                let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration) else {
                    return false;
                };
                declaration.declarators(ast).iter().any(|declarator_id| {
                    self.trailing
                        .contains(&ast.get_node_in_sub_range(declarator_id).node_id())
                })
            })
        {
            return None;
        }
        let statements: Vec<Stmt> = list
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let mut result = Vec::with_capacity(statements.len());
        let mut changed = false;
        for statement in statements {
            if let StmtData::Declaration(declaration) = ast.stmt_data(statement)
                && let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration)
                && let Some(split) = self.split_declaration(ast, statement, declaration)
            {
                changed = true;
                result.extend(split);
                continue;
            }
            result.push(statement);
        }
        changed.then(|| ast.add_sub_range(result))
    }

    /// Replaces the declarators of `declaration`, the declaration of
    /// `statement`, that are in `trailing` with expression statements of
    /// their side effects, between declarations of the declarators before
    /// and after them, as in `let a = 1, b = f(), c` to `let a = 1; f();
    /// let c`. So the side effects run before the later declarators are
    /// initialized. `statement` holds the first kept declarators, and a
    /// declaration that keeps none is removed. Returns the statements that
    /// replace `statement`, or `None` when no declarator is in `trailing`.
    fn split_declaration(
        &mut self,
        ast: &mut Ast<'_>,
        statement: Stmt,
        declaration: VariableDeclaration,
    ) -> Option<Vec<Stmt>> {
        let range = declaration.declarators(ast);
        if !range.iter().any(|id| {
            self.trailing
                .contains(&ast.get_node_in_sub_range(id).node_id())
        }) {
            return None;
        }
        let declarators: Vec<_> = range
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let span = statement.span(ast);
        let kind = declaration.kind(ast);
        let lexical = kind != VariableKind::Var;
        let mut result = Vec::new();
        let mut kept = Vec::new();
        let mut effects = Vec::new();
        let mut reused = false;
        for declarator in declarators.into_iter().map(Some).chain([None]) {
            if let Some(declarator) = declarator
                && self.trailing.remove(&declarator.node_id())
            {
                let init = declarator.init(ast).unwrap();
                let init = if self.options.side_effects {
                    self.drop_value(ast, init)
                } else {
                    Some(init)
                };
                effects.extend(init);
                continue;
            }
            // A `var` declarator without an initializer runs no code.
            if declarator.is_none_or(|declarator| {
                !effects.is_empty() && (lexical || declarator.init(ast).is_some())
            }) {
                if !kept.is_empty() {
                    let declarators = ast.add_sub_range(std::mem::take(&mut kept));
                    if reused {
                        result.push(ast.stmt_decl_variable_declaration(
                            span,
                            kind,
                            declarators,
                            false,
                        ));
                    } else {
                        declaration.set_declarators(ast, declarators);
                        result.push(statement);
                        reused = true;
                    }
                }
                if !effects.is_empty() {
                    let expression = statements::sequence(ast, &effects);
                    result.push(ast.stmt_expression_statement(span, expression));
                    effects.clear();
                }
            }
            kept.extend(declarator);
        }
        if !reused {
            // A removed declaration cannot declare the `var` names of the
            // function; see `vars::declare`.
            let declarators = ast.add_sub_range(kept);
            declaration.set_declarators(ast, declarators);
            if let Some(Some(scope)) = self.var_scopes.last_mut()
                && scope.target == Some(declaration)
            {
                scope.target = None;
            }
        }
        Some(result)
    }

    /// Replaces the declarators that `mark_extracted` recorded with the side
    /// effects of their initializers, after the initializers are compressed.
    /// Returns the expression statement or empty statement that replaces a
    /// declaration without kept declarators.
    fn extract_unused(&mut self, ast: &mut Ast<'_>, node: Stmt, declaration: Decl) -> Option<Stmt> {
        let declaration = match ast.decl_data(declaration) {
            DeclData::VariableDeclaration(declaration) => declaration,
            DeclData::Class(class) => return self.extract_class(ast, node, class),
            _ => return None,
        };
        if self.extracted_len == 0 && self.trailing.is_empty() {
            return None;
        }
        let range = declaration.declarators(ast);
        if !range.iter().any(|id| {
            let id = ast.get_node_in_sub_range(id).node_id();
            self.extracted.contains(id)
                || (!self.trailing.is_empty() && self.trailing.contains(&id))
        }) {
            return None;
        }
        let declarators: Vec<_> = range
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let mut effects = Vec::new();
        let mut kept = Vec::with_capacity(declarators.len());
        for declarator in declarators {
            if self.remove_extracted(declarator.node_id()) {
                let init = declarator.init(ast).unwrap();
                let init = if self.options.side_effects {
                    self.drop_value(ast, init)
                } else {
                    Some(init)
                };
                effects.extend(init);
                continue;
            }
            if !effects.is_empty()
                && let Some(init) = declarator.init(ast)
            {
                effects.push(init);
                let init = statements::sequence(ast, &effects);
                declarator.set_init(ast, Some(init));
                effects.clear();
            }
            kept.push(declarator);
        }
        let span = node.span(ast);
        if kept.is_empty() {
            return Some(if effects.is_empty() {
                ast.stmt_empty_statement(span)
            } else {
                let expression = statements::sequence(ast, &effects);
                ast.stmt_expression_statement(span, expression)
            });
        }
        debug_assert!(effects.is_empty());
        let declarators = ast.add_sub_range(kept);
        declaration.set_declarators(ast, declarators);
        // A `var` declaration is split here, into a block that the statement
        // list merges, and others with the statement list; see
        // `split_trailing`.
        if declaration.kind(ast) != VariableKind::Var {
            return None;
        }
        match self.split_declaration(ast, node, declaration)?.as_slice() {
            [] => Some(ast.stmt_empty_statement(span)),
            [statement] => (*statement != node).then_some(*statement),
            statements => {
                let body = ast.add_sub_range(statements.iter().copied());
                Some(ast.stmt_block_statement(span, body))
            }
        }
    }

    /// Replaces a removed class declaration with the side effects of its
    /// heritage. The analysis removed it only when its members have no side
    /// effects; see `effects::class_members`.
    fn extract_class(&mut self, ast: &mut Ast<'_>, node: Stmt, class: Class) -> Option<Stmt> {
        let binding = class.id(ast)?;
        if !self.candidates.removed_classes.contains(binding.node_id()) {
            return None;
        }
        let span = node.span(ast);
        let heritage = class.super_class(ast).and_then(|heritage| {
            if self.options.side_effects {
                self.drop_value(ast, heritage)
            } else {
                Some(heritage)
            }
        });
        Some(match heritage {
            Some(heritage) => ast.stmt_expression_statement(span, heritage),
            None => ast.stmt_empty_statement(span),
        })
    }

    fn global(&mut self, ast: &mut Ast<'_>, node: Expr) -> Option<Expr> {
        if !self.candidates.replaced.contains(node.node_id()) {
            return None;
        }
        if let Some(constant) = self.candidates.inlined.get(&node.node_id()).copied() {
            // `delete a` becomes `false`; see `exit_expr`.
            if self.deleted_reads.contains(node.node_id()) {
                return None;
            }
            let span = node.span(ast);
            let value = constant.value(ast);
            return self.value_expr(ast, span, value);
        }
        if self.deleted_globals.contains(node.node_id()) {
            return None;
        }
        let value = self.candidates.globals.get(&node.node_id())?.value(ast);
        let span = node.span(ast);
        self.value_expr(ast, span, value)
    }

    /// Marks a conditional, logical, or sequence callee, tag, or operand,
    /// whose kept branch or last item must not become a bare reference.
    #[inline]
    fn mark_reference_position(&mut self, ast: &Ast<'_>, mut expr: Expr) {
        let mut data = ast.expr_data(expr);
        while let ExprData::ParenthesizedExpression(parenthesized) = data {
            expr = parenthesized.expression(ast);
            data = ast.expr_data(expr);
        }
        let marked = match data {
            ExprData::ConditionalExpression(_) => {
                self.options.dead_code
                    || self.options.conditionals
                    || !self.candidates.nullish_rewrites.is_empty()
                        && self
                            .candidates
                            .nullish_rewrites
                            .contains_key(&expr.node_id())
            }
            ExprData::LogicalExpression(_) => {
                self.options.dead_code
                    || !self.candidates.nullish_rewrites.is_empty()
                        && self
                            .candidates
                            .nullish_rewrites
                            .contains_key(&expr.node_id())
            }
            ExprData::SequenceExpression(_) => {
                self.options.side_effects || self.options.collapse_vars
            }
            // A call that `inline` replaces with a reference.
            ExprData::CallExpression(_) => self.options.inline,
            _ => false,
        };
        if marked {
            self.set_node_flag(expr.node_id(), REFERENCE_POSITION);
        }
    }

    /// Records `delete` operands that must keep global/inlined reads intact.
    #[inline]
    fn enter_delete_operand(&mut self, ast: &Ast<'_>, mut argument: Expr) {
        let mut data = ast.expr_data(argument);
        while let ExprData::ParenthesizedExpression(parenthesized) = data {
            argument = parenthesized.expression(ast);
            data = ast.expr_data(argument);
        }
        let id = argument.node_id();
        if self.candidates.replaced.contains(id) {
            if self.candidates.globals.contains_key(&id) {
                self.deleted_globals.insert(id);
            }
            if self.candidates.inlined.contains_key(&id) {
                self.deleted_reads.insert(id);
            }
        }
        if self.options.evaluate && matches!(data, ExprData::MemberExpression(_)) {
            self.deleted_globals.insert(id);
        }
    }

    /// Returns the branch that replaces a conditional or logical expression,
    /// or the value that replaces an inlined call.
    ///
    /// In a reference position, a reference becomes `(0, a.b)`, so the call
    /// receiver stays `undefined`, `delete` still sees a value, and `typeof`
    /// still throws for an undeclared name.
    fn kept_branch(ast: &mut Ast<'_>, node: Expr, kept: Expr, reference_position: bool) -> Expr {
        if !reference_position || !dead_code::is_reference(ast, kept) {
            return kept;
        }
        unbound_value(ast, node.span(ast), kept)
    }

    /// Returns the expression that replaces `node`, given the `replacement`
    /// from compression. In a `NAMING_POSITION`, an anonymous function or
    /// class that a fold or a moved function leaves, as in
    /// `const a = b ? () => 1 : 0`, becomes `(0, value)`, so it does not take
    /// the name that the source does not give it.
    ///
    /// The fold of a sequence, a conditional, or a logical expression keeps
    /// its value unnamed with all options: ECMA-262 names only an anonymous
    /// function or class that is the value itself, so `(0, function () {})`
    /// gets no name, and folding it to `function () {}` would add one. Other
    /// replacements are guarded only when `keep_fn_names` or `keep_class_names`
    /// keeps names.
    fn keep_unnamed(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        replacement: Option<Expr>,
        stored: booleans::Flags,
    ) -> Option<Expr> {
        if stored & NAMING_POSITION == 0 {
            return replacement;
        }
        let data = ast.expr_data(node);
        self.keep_unnamed_slow(ast, node, data, replacement, true)
    }

    #[inline]
    fn keep_unnamed_data(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        data: ExprData,
        replacement: Option<Expr>,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        if ctx & NAMING_POSITION == 0 {
            return replacement;
        }
        self.keep_unnamed_slow(ast, node, data, replacement, false)
    }

    #[cold]
    #[inline(never)]
    fn keep_unnamed_slow(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        data: ExprData,
        replacement: Option<Expr>,
        clear_flag: bool,
    ) -> Option<Expr> {
        let value = replacement.unwrap_or(node);
        let folded = matches!(
            data,
            ExprData::SequenceExpression(_)
                | ExprData::ConditionalExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::MemberExpression(_)
        );
        if !crate::mangle::takes_name(
            ast,
            value,
            self.options.keep_fn_names || folded,
            self.options.keep_class_names || folded,
        ) {
            if clear_flag && replacement.is_some() {
                self.take_node_flag(node.node_id(), NAMING_POSITION);
            }
            return replacement;
        }
        if clear_flag {
            self.take_node_flag(node.node_id(), NAMING_POSITION);
        }
        let sequence = unbound_value(ast, value.span(ast), value);
        self.unnamed.insert(sequence.node_id());
        Some(sequence)
    }

    /// Returns the value that moves into `read`: a `(0, value)` sequence
    /// from `keep_unnamed` becomes `value` where nothing gives it a name.
    pub(super) fn move_unnamed(&self, ast: &Ast<'_>, value: Expr, read: Expr) -> Expr {
        if self.unnamed.contains(value.node_id())
            && !self.has_node_flag(read.node_id(), NAMING_POSITION)
            && let ExprData::SequenceExpression(sequence) = ast.expr_data(value)
            && let Some(id) = sequence.expressions(ast).iter().next_back()
        {
            return ast.get_node_in_sub_range(id);
        }
        value
    }

    fn conditional(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        conditional: ConditionalExpression,
        reference_position: bool,
    ) -> Option<Expr> {
        let test = self.branch_test(ast, node.node_id(), conditional.test(ast))?;
        let kept = if test {
            conditional.consequent(ast)
        } else {
            conditional.alternate(ast)
        };
        Some(Self::kept_branch(ast, node, kept, reference_position))
    }

    fn logical(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        logical: LogicalExpression,
        reference_position: bool,
    ) -> Option<Expr> {
        let keep_left = if !self.candidates.branches.is_empty()
            && let Some(&keep_left) = self.candidates.branches.get(&node.node_id())
        {
            keep_left
        } else {
            reduce::keeps_left(logical.operator(ast), Value::of(ast, logical.left(ast))?)?
        };
        let kept = if keep_left {
            logical.left(ast)
        } else {
            logical.right(ast)
        };
        Some(Self::kept_branch(ast, node, kept, reference_position))
    }

    /// The boolean value of the test of the branch at `node`, as the
    /// analysis decided it or as the compressed test shows it.
    fn branch_test(&self, ast: &Ast<'_>, node: NodeId, test: Expr) -> Option<bool> {
        if !self.candidates.branches.is_empty()
            && let Some(&test) = self.candidates.branches.get(&node)
        {
            return Some(test);
        }
        Value::of(ast, test)?.to_boolean()
    }

    fn remove_if(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: IfStatement,
        branch_start: usize,
        branch_middle: usize,
    ) -> Option<Stmt> {
        let test = self.branch_test(ast, statement.node_id(), statement.test(ast))?;
        let end = self.hoisted.len();
        let (kept, removed) = if test {
            (Some(statement.consequent(ast)), branch_middle..end)
        } else {
            (statement.alternate(ast), branch_start..branch_middle)
        };
        let hoisted = self.hoist(ast, span, removed, None, Vec::new())?;
        Some(dead_code::join(ast, span, hoisted, kept))
    }

    fn remove_while(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: WhileStatement,
        branch_start: usize,
    ) -> Option<Stmt> {
        if self.branch_test(ast, statement.node_id(), statement.test(ast))? {
            return None;
        }
        let removed = branch_start..self.hoisted.len();
        let hoisted = self.hoist(ast, span, removed, None, Vec::new())?;
        Some(dead_code::join(ast, span, hoisted, None))
    }

    /// Replaces a `for` loop whose test is falsy with its initializer.
    fn remove_for(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: ForStatement,
        branch_start: usize,
    ) -> Option<Stmt> {
        if self.branch_test(ast, statement.node_id(), statement.test(ast)?)? {
            return None;
        }
        let (init, declaration) = match statement
            .init(ast)
            .map(|init| ast.for_statement_init_data(init))
        {
            None => (None, None),
            Some(ForStatementInitData::Expr(init)) => {
                let init = may_have_side_effects(ast, init)
                    .then(|| ast.stmt_expression_statement(init.span(ast), init));
                (init, None)
            }
            Some(ForStatementInitData::VariableDeclaration(declaration))
                if declaration.kind(ast) == VariableKind::Var =>
            {
                (None, Some(declaration))
            }
            // A lexical initializer is scoped to the loop.
            Some(ForStatementInitData::VariableDeclaration(_)) => return None,
        };
        // A `var` initializer still runs; body names join its declaration.
        let prefix = declaration.map_or_else(Vec::new, |declaration| {
            declaration
                .declarators(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect()
        });
        let removed = branch_start..self.hoisted.len();
        let hoisted = self.hoist(ast, span, removed, declaration, prefix)?;
        Some(dead_code::join(ast, span, hoisted, init))
    }

    /// Builds a `var` statement for `prefix` and the used names that the
    /// removed `entries` declare. Returns `Some(None)` when nothing is
    /// declared, and `None` when the entries cannot be removed. With
    /// `hoist_vars`, the names in a function are declared in its body
    /// instead; see `vars::declare`.
    fn hoist(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        entries: std::ops::Range<usize>,
        exclude: Option<VariableDeclaration>,
        mut prefix: Vec<VariableDeclarator>,
    ) -> Option<Option<Stmt>> {
        let bindings =
            dead_code::hoisted_bindings(ast, &self.hoisted[entries.clone()], exclude, |binding| {
                !self.candidates.unused.contains(binding.node_id())
            })?;
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            scope.names.extend(bindings);
            // The removed code can hold the declaration that the names join.
            if scope.target.is_some_and(|target| {
                self.hoisted[entries.clone()]
                    .iter()
                    .any(|entry| matches!(entry, Hoisted::Var(var) if *var == target))
                    || exclude == Some(target)
            }) {
                scope.target = None;
            }
        } else {
            prefix.extend(dead_code::declarators(ast, &bindings));
        }
        Some((!prefix.is_empty()).then(|| dead_code::var_statement(ast, span, prefix)))
    }

    /// Moves the names of a `var` statement without initializers to the
    /// innermost function, as its statement list would, and returns whether
    /// the statement can be removed.
    fn hoist_uninitialized(&mut self, ast: &Ast<'_>, statement: Stmt) -> bool {
        let (Some(Some(scope)), StmtData::Declaration(declaration)) =
            (self.var_scopes.last_mut(), ast.stmt_data(statement))
        else {
            return false;
        };
        let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration) else {
            return false;
        };
        self.options.join_vars
            && vars::uninitialized(ast, declaration, scope.target, &mut scope.names)
    }

    /// Records a `for-in` or `for-of` loop whose head declares lexical
    /// bindings, while the innermost function is still looking for a `var`
    /// target.
    fn enter_for_left_lexical(&mut self, ast: &Ast<'_>, node: NodeId, left: ForStatementLeft) {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && !scope.found
            && scope.lexical.is_none()
            && matches!(
                ast.for_statement_left_data(left),
                ForStatementLeftData::VariableDeclaration(declaration)
                    if declaration.kind(ast) != VariableKind::Var
            )
        {
            scope.lexical = Some(node);
        }
    }

    /// Closes a statement or `catch` clause that `Scope::lexical` holds.
    #[inline]
    fn exit_lexical(&mut self, node: NodeId) {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && scope.lexical == Some(node)
        {
            scope.lexical = None;
        }
    }

    /// Records a `for (var a in b)` or `for (var a of b)` head whose
    /// declaration can be replaced with its name, which the function body
    /// declares; see `vars::declare`.
    fn hoist_loop_head(&mut self, ast: &Ast<'_>, node: Stmt, left: ForStatementLeft) {
        let Some(binding) = vars::loop_head(ast, left) else {
            return;
        };
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            scope.names.push(binding);
            scope.loop_heads.push(node);
        }
    }

    fn compress_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) -> Option<SubRange<Stmt>> {
        self.collapse_and_compress(ast, list, false)
    }

    /// Moves values into later reads of a statement list and compresses the
    /// list. With `scope_list`, the list is the body of a program or a class
    /// static block.
    fn collapse_and_compress(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
    ) -> Option<SubRange<Stmt>> {
        if is_inert_statement_list(ast, list) {
            return None;
        }
        let hoist_functions = scope_list && self.options.hoist_funs;
        let mut collapsed = self.collapse(ast, list, scope_list);
        let mut result = None;
        loop {
            let removed = self.removed_reads.borrow().len();
            let current = collapsed.or(result).unwrap_or(list);
            result = self
                .compress_statements(ast, current, hoist_functions)
                .or(collapsed)
                .or(result);
            collapsed = self.collapse_again(ast, result.unwrap_or(list), scope_list, removed);
            if collapsed.is_none() {
                return result;
            }
        }
    }

    /// Moves values into later reads of a list again when its compression
    /// removed repeated reads, as in `if (a) return a;` joined to
    /// `return a || b`: a value can then move into the remaining read; see
    /// `Collapse::pairs`. `removed` is the number of removed reads before
    /// the compression. Each round that moves a value removes a declaration
    /// or an assignment from the list, so the rounds end.
    pub(super) fn collapse_again(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
        removed: usize,
    ) -> Option<SubRange<Stmt>> {
        if self.removed_reads.borrow().len() == removed {
            return None;
        }
        self.collapse(ast, list, scope_list)
    }

    /// Moves values into later reads of a statement list; see `collapse`.
    fn collapse(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
    ) -> Option<SubRange<Stmt>> {
        if !self.options.collapse_vars {
            return None;
        }
        self.collapse_list(ast, list, scope_list)
    }

    /// Compresses a statement list whose values have moved; see
    /// `StatementList::compress`.
    fn compress_statements(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        hoist_functions: bool,
    ) -> Option<SubRange<Stmt>> {
        if is_inert_statement_list(ast, list) {
            return None;
        }
        let split = self.split_trailing(ast, list);
        let list = split.unwrap_or(list);
        let async_generator = self.async_generator();
        let hoist_vars = self.set_var_target();
        let this_stable = self.this_stable();
        let branches = Branches {
            booleans: self.options.booleans,
            sequences: self.options.sequences,
            local_references: &self.candidates.local_references,
            stable_bases: &self.candidates.stable_bases,
            two_use_functions: &self.candidates.two_use_functions,
            this_stable,
            removed_reads: &self.removed_reads,
            single_writes: &self.candidates.collapse.single_writes,
            keep_names: (self.options.keep_fn_names, self.options.keep_class_names),
        };
        let list = self.statement_list.compress(
            ast,
            &self.options,
            branches,
            async_generator,
            list,
            hoist_functions,
            hoist_vars,
        );
        self.take_hoisted_names();
        if self.options.collapse_vars
            && let Some(list) = list
        {
            self.collapse_leading_sequences(ast, list);
        }
        list.or(split)
    }

    /// Passes the target of the innermost function's `var` names to the
    /// statement list, and returns whether they move.
    fn set_var_target(&mut self) -> bool {
        match self.var_scopes.last() {
            Some(Some(scope)) => {
                self.statement_list.var_target = scope.target;
                true
            }
            _ => false,
        }
    }

    /// Whether the innermost scope of `var` declarations is a function whose
    /// `var` names move to its body.
    fn hoisting_vars(&self) -> bool {
        matches!(self.var_scopes.last(), Some(Some(_)))
    }

    /// Moves the names of `var` declarations that a statement list replaced
    /// with assignments to the innermost function.
    fn take_hoisted_names(&mut self) {
        let names = &mut self.statement_list.hoisted_names;
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            scope.names.append(names);
            scope.target = self.statement_list.var_target;
        }
        debug_assert!(names.is_empty());
    }

    /// Compresses the statement list of a function body, a program, or a
    /// class static block, whose function declarations are initialized when
    /// the scope is entered.
    fn compress_scope_list(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        self.collapse_and_compress(ast, list, true)
    }

    /// Whether the innermost open function is an async generator. An async
    /// generator awaits the value of `return a`, even `undefined`, but
    /// `return;` and the end of its body do not await, so a rewrite that
    /// adds or removes a `return` of `undefined` changes when the code after
    /// it runs.
    #[inline(always)]
    fn async_generator(&self) -> bool {
        self.function_flags & FUNCTION_ASYNC_GENERATOR != 0
    }

    /// Whether expressions in the current execution context can suspend with
    /// `await` or `yield` outside nested functions.
    #[inline(always)]
    pub(super) fn can_suspend(&self) -> bool {
        self.function_flags & FUNCTION_CAN_SUSPEND != 0
    }

    /// Whether `this` is guaranteed to be initialized in the current function
    /// (false inside a derived class constructor and arrows nested in it).
    #[inline(always)]
    pub(super) fn this_stable(&self) -> bool {
        !self.derived_this
    }

    /// Compresses a block that `exit_block_statement` left to the node that
    /// holds it.
    ///
    /// An enclosing list merges the statements of a block without
    /// block-scoped declarations. If the block built its own sequences and
    /// declarator lists first, the enclosing list would copy them again, and
    /// nested blocks would copy them once for each level.
    fn compress_held_block(&mut self, ast: &mut Ast<'_>, block: BlockStatement) {
        if self.options.blocks {
            let list = block.body(ast);
            if !list.is_empty()
                && !statements::declares_lexical(ast, block)
                && let Some(body) = self.compress_list(ast, list)
            {
                block.set_body(ast, body);
            }
        }
    }

    /// Compresses a block body, and replaces it with its only statement.
    fn compress_body(&mut self, ast: &mut Ast<'_>, body: Stmt) -> Stmt {
        if let StmtData::BlockStatement(block) = ast.stmt_data(body) {
            self.compress_held_block(ast, block);
        }
        statements::unwrap_block(ast, body)
    }

    /// Enters a function, or a class static block when `function` is false.
    #[inline]
    fn enter_function_scope(&mut self, function: bool) -> usize {
        let hoisted_start = self.hoisted.len();
        let hoist_vars = self.options.join_vars || self.options.hoist_vars;
        self.var_scopes
            .push((function && hoist_vars).then(vars::Scope::default));
        hoisted_start
    }

    #[inline]
    fn exit_function_scope(&mut self, hoisted_start: usize) {
        if self.options.dead_code {
            self.hoisted.truncate(hoisted_start);
        }
        self.var_scopes.pop();
    }

    /// Folds a unary or binary expression whose operands are constant.
    fn fold(&self, ast: &mut Ast<'_>, node: Expr) -> Option<Expr> {
        match ast.expr_data(node) {
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                self.fold_unary(ast, node, unary, operator)
            }
            ExprData::BinaryExpression(binary) => self.fold_binary(ast, node, binary),
            _ => None,
        }
    }

    /// Folds a unary expression whose operand is constant.
    ///
    /// Operands are compressed before this runs, so a constant operand is
    /// already in a form `Value::of` reads. The result replaces the
    /// expression only if it prints shorter, which also stops canonical
    /// forms such as `!0`, `-1`, and `void 0` from being rebuilt.
    fn fold_unary(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
        operator: UnaryOperator,
    ) -> Option<Expr> {
        let arg = unary.argument(ast);
        if let Some(argument) = Value::of(ast, arg) {
            // A non-finite argument prints as a parenthesized division.
            let parentheses = match argument {
                Value::Number(value) if !value.is_finite() => 2,
                _ => 0,
            };
            if let Some(value) = Value::unary(operator, argument) {
                let cost = unary_operator_cost(operator) + self.cost(argument) + parentheses;
                if self.cost(value) < cost {
                    let span = node.span(ast);
                    return self.value_expr(ast, span, value);
                }
            }
        }
        if operator == UnaryOperator::Positive
            && types::primitive_type(ast, arg) == Some(types::PrimitiveType::Number)
        {
            return Some(arg);
        }
        None
    }

    /// Folds a binary expression whose operands are constant, simplifies
    /// numeric/string identity operations, or merges adjacent string constants
    /// across an addition chain.
    fn fold_binary(&self, ast: &mut Ast<'_>, node: Expr, binary: BinaryExpression) -> Option<Expr> {
        let operator = binary.operator(ast);
        let left_expr = binary.left(ast);
        let right_expr = binary.right(ast);
        if let Some(left) = Value::of(ast, left_expr) {
            let right_val = Value::of(ast, right_expr);
            self.fold_binary_with_left(ast, node, operator, left_expr, right_expr, left, right_val)
        } else {
            self.fold_binary_without_left(ast, node, operator, left_expr, right_expr)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fold_binary_with_left(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
        left: Value<'_>,
        right_val: Option<Value<'_>>,
    ) -> Option<Expr> {
        if let Some(right) = right_val
            && let Some(value) = Value::binary(ast, operator, left, right)
        {
            let cost = self.cost(left) + binary_operator_cost(operator) + self.cost(right);
            if self.cost(value) < cost {
                let span = node.span(ast);
                return self.value_expr(ast, span, value);
            }
        }
        match operator {
            BinaryOperator::Add => {
                if left == Value::String(Wtf8::from_str(""))
                    && types::primitive_type(ast, right_expr) == Some(types::PrimitiveType::String)
                {
                    return Some(right_expr);
                }
                self.fold_string_add_chain(ast, node, left_expr, right_expr, Some(left), right_val)
            }
            BinaryOperator::Multiply | BinaryOperator::Divide | BinaryOperator::Subtract => self
                .fold_numeric_identity(
                    ast,
                    node.span(ast),
                    operator,
                    left_expr,
                    right_expr,
                    Some(left),
                    right_val,
                ),
            BinaryOperator::BitwiseOr | BinaryOperator::BitwiseXor | BinaryOperator::BitwiseAnd => {
                fold_redundant_int32(ast, operator, left_expr, right_expr, Some(left), right_val)
            }
            _ => None,
        }
    }

    fn fold_binary_without_left(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
    ) -> Option<Expr> {
        match operator {
            BinaryOperator::Add => {
                let right_val = Value::of(ast, right_expr)?;
                if right_val == Value::String(Wtf8::from_str(""))
                    && types::primitive_type(ast, left_expr) == Some(types::PrimitiveType::String)
                {
                    return Some(left_expr);
                }
                self.fold_string_add_chain(ast, node, left_expr, right_expr, None, Some(right_val))
            }
            BinaryOperator::Multiply | BinaryOperator::Divide | BinaryOperator::Subtract => {
                let right_val = Value::of(ast, right_expr)?;
                self.fold_numeric_identity(
                    ast,
                    node.span(ast),
                    operator,
                    left_expr,
                    right_expr,
                    None,
                    Some(right_val),
                )
            }
            BinaryOperator::BitwiseOr
            | BinaryOperator::BitwiseXor
            | BinaryOperator::BitwiseAnd
            | BinaryOperator::LeftShift
            | BinaryOperator::RightShift => {
                let right_val = Value::of(ast, right_expr)?;
                fold_redundant_int32(ast, operator, left_expr, right_expr, None, Some(right_val))
            }
            _ => None,
        }
    }

    /// Simplifies `x * 1`, `1 * x`, `x / 1`, `x - 0` to `+x` (or `x` when
    /// already known to be a number) and `x * -1` / `-1 * x` to `-x` for known
    /// non-BigInt primitives, when the result prints no longer.
    #[allow(clippy::too_many_arguments)]
    fn fold_numeric_identity(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
        left_val: Option<Value<'_>>,
        right_val: Option<Value<'_>>,
    ) -> Option<Expr> {
        let to_plus = |ast: &mut Ast<'_>, expr: Expr, is_left: bool| -> Option<Expr> {
            if types::primitive_type(ast, expr) == Some(types::PrimitiveType::Number) {
                return Some(expr);
            }
            if unary_adds_parens_over_binary(ast, expr, operator, is_left) {
                return None;
            }
            Some(Expr::UnaryExpression(ast.unary_expression(
                span,
                expr,
                UnaryOperator::Positive,
            )))
        };
        let to_negate = |ast: &mut Ast<'_>, expr: Expr| -> Option<Expr> {
            let inner = skip_parentheses(ast, expr);
            if matches!(
                ast.expr_data(inner),
                ExprData::UnaryExpression(u) if u.operator(ast) == UnaryOperator::Negate
            ) {
                return None;
            }
            let non_bigint = types::primitive_type(ast, inner).is_some()
                || matches!(Value::of(ast, inner), Some(Value::Null | Value::Undefined));
            if !non_bigint {
                return None;
            }
            Some(Expr::UnaryExpression(ast.unary_expression(
                span,
                expr,
                UnaryOperator::Negate,
            )))
        };
        match operator {
            BinaryOperator::Multiply => {
                if right_val == Some(Value::Number(1.0)) {
                    to_plus(ast, left_expr, true)
                } else if left_val == Some(Value::Number(1.0)) {
                    to_plus(ast, right_expr, false)
                } else if right_val == Some(Value::Number(-1.0)) {
                    to_negate(ast, left_expr)
                } else if left_val == Some(Value::Number(-1.0)) {
                    to_negate(ast, right_expr)
                } else {
                    None
                }
            }
            BinaryOperator::Divide if right_val == Some(Value::Number(1.0)) => {
                to_plus(ast, left_expr, true)
            }
            BinaryOperator::Subtract if right_val == Some(Value::Number(0.0)) => {
                to_plus(ast, left_expr, true)
            }
            _ => None,
        }
    }

    /// Approximate printed length of the expression `value_expr` builds.
    /// BigInt values are never built. Comparisons that consume one, such as
    /// `1n === 1`, still fold.
    fn cost(&self, value: Value<'_>) -> usize {
        reduce::cost(value, self.options.booleans).unwrap_or(usize::MAX / 4)
    }

    /// Builds the shortest expression for a constant value. Returns `None`
    /// for BigInt, whose value is not tracked.
    fn value_expr(&self, ast: &mut Ast<'_>, span: Span, value: Value<'_>) -> Option<Expr> {
        Some(match value {
            Value::Undefined => undefined(ast, span),
            Value::Null => Expr::NullLiteral(ast.null_literal(span)),
            Value::Boolean(value) if self.options.booleans => {
                let argument = number(ast, span, if value { 0.0 } else { 1.0 });
                Expr::UnaryExpression(ast.unary_expression(
                    span,
                    argument,
                    UnaryOperator::LogicalNot,
                ))
            }
            Value::Boolean(value) => Expr::BooleanLiteral(ast.boolean_literal(span, value)),
            Value::Number(value) if value.is_finite() => {
                let literal = number(ast, span, value.abs());
                if !value.is_sign_negative() {
                    return Some(literal);
                }
                Expr::UnaryExpression(ast.unary_expression(span, literal, UnaryOperator::Negate))
            }
            Value::Number(value) => {
                let numerator = if value.is_nan() { 0.0 } else { 1.0 };
                let mut left = number(ast, span, numerator);
                if value == f64::NEG_INFINITY {
                    left = Expr::UnaryExpression(ast.unary_expression(
                        span,
                        left,
                        UnaryOperator::Negate,
                    ));
                }
                let right = number(ast, span, 0.0);
                Expr::BinaryExpression(ast.binary_expression(
                    span,
                    left,
                    right,
                    BinaryOperator::Divide,
                ))
            }
            Value::String(value) => {
                let value = ast.add_wtf8(value);
                let raw = ast.empty_utf8();
                Expr::StringLiteral(ast.string_literal(span, value, raw))
            }
            Value::BigInt => return None,
        })
    }

    /// Handles a `VariableDeclaration` statement on entry. Returns `Some` when
    /// the entire declaration is removable and its children should be skipped.
    fn enter_var_declaration_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        declaration: VariableDeclaration,
    ) -> Option<Stmt> {
        let kind = declaration.kind(ast);
        if kind == VariableKind::Var
            && !declaration.declare(ast)
            && let Some(Some(scope)) = self.var_scopes.last()
            && scope.target.is_none()
            && !scope.found
            && scope.lexical.is_none()
            && !declaration.declarators(ast).iter().all(|id| {
                let declarator = ast.get_node_in_sub_range(id);
                self.removable(ast, declarator) || self.extractable(ast, declarator)
            })
            && let Some(Some(scope)) = self.var_scopes.last_mut()
        {
            scope.target = Some(declaration);
            scope.found = true;
        }
        if !matches!(
            kind,
            VariableKind::Var | VariableKind::Let | VariableKind::Const
        ) {
            return None;
        }
        // Initializers are inspected before their children are rewritten.
        // Loop headers are not statements: their implicit writes must not be
        // treated as an undefined initializer.
        let original = declaration.declarators(ast);
        if kind == VariableKind::Var && self.options.typeofs && !self.candidates.typeofs.is_empty()
        {
            for id in original.iter() {
                let declarator = ast.get_node_in_sub_range(id);
                if let BindingPatternData::BindingIdentifier(binding) =
                    ast.binding_pattern_data(declarator.id(ast))
                    && self.candidates.typeofs.tracks_binding(binding.node_id())
                    && primitive_initializer(ast, declarator)
                {
                    self.primitive_bindings.insert(binding.node_id());
                }
            }
        }
        if original.len() == 1 {
            let declarator = ast.get_node_in_sub_range(original.first().unwrap());
            if self.removable(ast, declarator) {
                // Keep a barrier against turning a following string into a directive.
                let span = node.span(ast);
                return Some(Stmt::EmptyStatement(ast.empty_statement(span)));
            }
            if let BindingPatternData::BindingIdentifier(binding) =
                ast.binding_pattern_data(declarator.id(ast))
                && self.candidates.unused.contains(binding.node_id())
                && declarator.init(ast).is_some_and(|init| {
                    !crate::mangle::takes_name(
                        ast,
                        init,
                        self.options.keep_fn_names,
                        self.options.keep_class_names,
                    )
                })
            {
                self.insert_extracted(declarator.node_id());
            }
            return None;
        }
        self.mark_extracted(ast, kind, original);
        if !original
            .iter()
            .any(|id| self.removable(ast, ast.get_node_in_sub_range(id)))
        {
            return None;
        }
        let kept: Vec<_> = original
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .filter(|declarator| !self.removable(ast, *declarator))
            .collect();
        if kept.is_empty() {
            // Keep a barrier against turning a following string into a directive.
            let span = node.span(ast);
            return Some(Stmt::EmptyStatement(ast.empty_statement(span)));
        }
        if kept.len() != original.len() {
            let declarators = ast.add_sub_range(kept);
            declaration.set_declarators(ast, declarators);
        }
        None
    }

    #[inline]
    fn finish_extracted_stmt(&self, ast: &mut Ast<'_>, replacement: Stmt) -> Stmt {
        if (self.options.side_effects || self.options.negate_iife)
            && matches!(ast.stmt_data(replacement), StmtData::ExpressionStatement(_))
            && let Some(dropped) = self.drop_statement_values(ast, replacement)
        {
            return dropped;
        }
        replacement
    }

    /// Simplifies empty, constant-discriminant, single-clause, and two-clause
    /// `switch` statements after trailing empty cases and trailing breaks have
    /// been trimmed.
    fn simplify_switch(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: swc_next_ecma_ast::SwitchStatement,
    ) -> Option<Stmt> {
        let cases = statement.cases(ast);
        let span = node.span(ast);
        if self.options.dead_code
            && !cases.is_empty()
            && let Some(folded) = self.simplify_constant_switch(ast, span, statement, cases)
        {
            return Some(folded);
        }
        match cases.len() {
            0 if self.options.dead_code => {
                let disc = statement.discriminant(ast);
                let stmt = ast.stmt_expression_statement(span, disc);
                if self.options.side_effects || self.options.negate_iife {
                    Some(self.drop_statement_values(ast, stmt).unwrap_or(stmt))
                } else {
                    Some(stmt)
                }
            }
            1 if self.options.dead_code || self.options.conditionals => {
                let case = ast.get_node_in_sub_range(cases.iter().next()?);
                let consequent = case.consequent(ast);
                if tails::has_unlabeled_switch_break(ast, consequent) {
                    return None;
                }
                let disc = statement.discriminant(ast);
                let has_lexical = consequent
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)));
                match case.test(ast) {
                    None if self.options.dead_code => {
                        let disc_stmt = ast.stmt_expression_statement(disc.span(ast), disc);
                        let disc_stmt = if self.options.side_effects || self.options.negate_iife {
                            let stripped = self
                                .drop_statement_values(ast, disc_stmt)
                                .unwrap_or(disc_stmt);
                            if matches!(ast.stmt_data(stripped), StmtData::EmptyStatement(_)) {
                                equiv::record_removed_expr_reads(
                                    ast,
                                    disc,
                                    &self.candidates.local_references,
                                    &mut self.removed_reads.borrow_mut(),
                                );
                                None
                            } else {
                                Some(stripped)
                            }
                        } else {
                            Some(disc_stmt)
                        };
                        if let Some(disc_stmt) = disc_stmt
                            && has_lexical
                        {
                            let inner = ast.block_statement(span, consequent);
                            if self.options.blocks {
                                self.compress_held_block(ast, inner);
                            }
                            let body = ast.add_sub_range([disc_stmt, Stmt::BlockStatement(inner)]);
                            let block = ast.block_statement(span, body);
                            return Some(Stmt::BlockStatement(block));
                        }
                        let mut stmts = Vec::with_capacity(consequent.len() + 1);
                        if let Some(disc_stmt) = disc_stmt {
                            stmts.push(disc_stmt);
                        }
                        stmts.extend(consequent.iter().map(|id| ast.get_node_in_sub_range(id)));
                        let body = ast.add_sub_range(stmts);
                        let block = ast.block_statement(span, body);
                        if self.options.blocks {
                            self.compress_held_block(ast, block);
                        }
                        Some(Stmt::BlockStatement(block))
                    }
                    Some(test) if self.options.conditionals => {
                        if has_lexical {
                            return None;
                        }
                        if consequent.is_empty() {
                            // `switch (x) { case sideEffect(): }` only evaluates `x` then `sideEffect()`.
                            let exprs = ast.add_sub_range([disc, test]);
                            let seq = ast.expr_sequence_expression(span, exprs);
                            let stmt = ast.stmt_expression_statement(span, seq);
                            return Some(
                                if self.options.side_effects || self.options.negate_iife {
                                    self.drop_statement_values(ast, stmt).unwrap_or(stmt)
                                } else {
                                    stmt
                                },
                            );
                        }
                        let cmp_bin =
                            ast.binary_expression(span, disc, test, BinaryOperator::StrictEqual);
                        self.compress_binary(ast, cmp_bin);
                        let mut cmp_expr = Expr::BinaryExpression(cmp_bin);
                        if self.options.evaluate
                            && let Some(folded) = self.fold_binary(ast, cmp_expr, cmp_bin)
                        {
                            cmp_expr = folded;
                        }
                        if self.options.dead_code
                            && let Some(known) =
                                Value::of(ast, cmp_expr).and_then(Value::to_boolean)
                        {
                            if known {
                                let block = ast.block_statement(span, consequent);
                                if self.options.blocks {
                                    self.compress_held_block(ast, block);
                                }
                                return Some(Stmt::BlockStatement(block));
                            } else if !tails::has_hoisted_decls(ast, consequent) {
                                let body_stmts: Vec<_> = consequent
                                    .iter()
                                    .map(|id| ast.get_node_in_sub_range(id))
                                    .collect();
                                equiv::record_removed_stmt_reads(
                                    ast,
                                    &body_stmts,
                                    &self.candidates.local_references,
                                    &mut self.removed_reads.borrow_mut(),
                                );
                                return Some(ast.stmt_empty_statement(span));
                            }
                        }
                        let block = ast.block_statement(span, consequent);
                        if self.options.blocks {
                            self.compress_held_block(ast, block);
                        }
                        let if_stmt =
                            ast.if_statement(span, cmp_expr, Stmt::BlockStatement(block), None);
                        if self.options.blocks {
                            statements::unwrap_if(ast, if_stmt);
                        }
                        let if_node = Stmt::IfStatement(if_stmt);
                        if let Some(replacement) = self.compress_if(ast, if_node) {
                            let replacement =
                                if self.options.side_effects || self.options.negate_iife {
                                    self.drop_statement_values(ast, replacement)
                                        .unwrap_or(replacement)
                                } else {
                                    replacement
                                };
                            return Some(replacement);
                        }
                        Some(if_node)
                    }
                    _ => None,
                }
            }
            2 if self.options.conditionals => self.simplify_two_case_switch(ast, span, statement),
            _ => None,
        }
    }

    /// Evaluates a `switch` statement whose discriminant and preceding `case`
    /// tests are primitive constants, replacing it with the matched statements
    /// when no inner `break;` or skipped declaration blocks elimination.
    fn simplify_constant_switch(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: swc_next_ecma_ast::SwitchStatement,
        cases: SubRange<swc_next_ecma_ast::SwitchCase>,
    ) -> Option<Stmt> {
        let disc = statement.discriminant(ast);
        let disc_val = Value::of(ast, disc)?;
        if disc_val == Value::BigInt {
            return None;
        }
        let case_list: Vec<_> = cases
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let mut matched: Option<usize> = None;
        let mut default_idx: Option<usize> = None;
        for (idx, &case) in case_list.iter().enumerate() {
            match case.test(ast) {
                None => default_idx = Some(idx),
                Some(test) => {
                    let test_val = Value::of(ast, test)?;
                    if values_strict_eq(disc_val, test_val)? {
                        matched = Some(idx);
                        break;
                    }
                }
            }
        }
        let entry = matched.or(default_idx);
        let (executed_range, mut kept_stmts) = match entry {
            None => (case_list.len()..case_list.len(), Vec::new()),
            Some(start) => {
                let mut end = start;
                let mut stmts = Vec::new();
                for (idx, &case) in case_list.iter().enumerate().skip(start) {
                    end = idx + 1;
                    let consequent = case.consequent(ast);
                    stmts.extend(consequent.iter().map(|id| ast.get_node_in_sub_range(id)));
                    if let Some(&last) = stmts.last()
                        && statements::always_jumps(ast, last)
                    {
                        if tails::is_unlabeled_break(ast, last) {
                            stmts.pop();
                        }
                        break;
                    }
                }
                (start..end, stmts)
            }
        };
        if kept_stmts.iter().any(|&s| {
            let list = ast.add_sub_range([s]);
            tails::has_unlabeled_switch_break(ast, list)
        }) {
            return None;
        }
        for (idx, &case) in case_list.iter().enumerate() {
            if executed_range.contains(&idx) {
                continue;
            }
            let consequent = case.consequent(ast);
            if tails::has_hoisted_decls(ast, consequent)
                || consequent
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
            {
                return None;
            }
        }
        {
            let mut removed = self.removed_reads.borrow_mut();
            for (idx, &case) in case_list.iter().enumerate() {
                if let Some(test) = case.test(ast) {
                    equiv::record_removed_expr_reads(
                        ast,
                        test,
                        &self.candidates.local_references,
                        &mut removed,
                    );
                }
                if !executed_range.contains(&idx) {
                    let dropped: Vec<_> = case
                        .consequent(ast)
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id))
                        .collect();
                    equiv::record_removed_stmt_reads(
                        ast,
                        &dropped,
                        &self.candidates.local_references,
                        &mut removed,
                    );
                }
            }
        }
        if kept_stmts.is_empty() {
            return Some(ast.stmt_empty_statement(span));
        }
        let body = ast.add_sub_range(kept_stmts.drain(..));
        let block = ast.block_statement(span, body);
        if self.options.blocks {
            self.compress_held_block(ast, block);
        }
        Some(Stmt::BlockStatement(block))
    }

    /// Rewrites a two-clause `switch` statement into an `if` statement when it
    /// has either:
    /// - one `case` and one `default` without fallthrough (`switch (x) { case
    ///   a: A; break; default: B }` or `default` first), or
    /// - two `case` clauses where the first falls directly through into the
    ///   second (`switch (x) { case a: case b: B }`) for a simple repeatable
    ///   discriminant.
    fn simplify_two_case_switch(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: swc_next_ecma_ast::SwitchStatement,
    ) -> Option<Stmt> {
        let cases = statement.cases(ast);
        let mut iter = cases.iter();
        let first = ast.get_node_in_sub_range(iter.next()?);
        let second = ast.get_node_in_sub_range(iter.next()?);
        let first_cons = first.consequent(ast);
        let second_cons = second.consequent(ast);
        let disc = statement.discriminant(ast);

        match (first.test(ast), second.test(ast)) {
            (Some(test), None) | (None, Some(test)) => {
                let first_last = first_cons
                    .len()
                    .checked_sub(1)
                    .and_then(|i| first_cons.get_node(ast, i))?;
                if !statements::always_jumps(ast, first_last) {
                    return None;
                }
                let first_len = if tails::is_unlabeled_break(ast, first_last) {
                    first_cons.len() - 1
                } else {
                    first_cons.len()
                };
                let first_stmts: Vec<_> = first_cons
                    .iter()
                    .take(first_len)
                    .map(|id| ast.get_node_in_sub_range(id))
                    .collect();
                let second_stmts: Vec<_> = second_cons
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .collect();
                if first_stmts.iter().any(|&s| dead_code::is_lexical(ast, s))
                    || second_stmts.iter().any(|&s| dead_code::is_lexical(ast, s))
                {
                    return None;
                }
                let first_range = ast.add_sub_range(first_stmts);
                if tails::has_unlabeled_switch_break(ast, first_range)
                    || tails::has_unlabeled_switch_break(ast, second_cons)
                {
                    return None;
                }
                let second_range = ast.add_sub_range(second_stmts);
                let (then_range, else_range) = if first.test(ast).is_some() {
                    (first_range, second_range)
                } else {
                    (second_range, first_range)
                };
                let cmp_bin = ast.binary_expression(span, disc, test, BinaryOperator::StrictEqual);
                self.compress_binary(ast, cmp_bin);
                let mut cmp_expr = Expr::BinaryExpression(cmp_bin);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, cmp_expr, cmp_bin)
                {
                    cmp_expr = folded;
                }
                let then_block = ast.block_statement(span, then_range);
                let else_block = ast.block_statement(span, else_range);
                if self.options.blocks {
                    self.compress_held_block(ast, then_block);
                    self.compress_held_block(ast, else_block);
                }
                let if_stmt = ast.if_statement(
                    span,
                    cmp_expr,
                    Stmt::BlockStatement(then_block),
                    Some(Stmt::BlockStatement(else_block)),
                );
                if self.options.blocks {
                    statements::unwrap_if(ast, if_stmt);
                }
                let if_node = Stmt::IfStatement(if_stmt);
                if let Some(replacement) = self.compress_if(ast, if_node) {
                    let replacement = if self.options.side_effects || self.options.negate_iife {
                        self.drop_statement_values(ast, replacement)
                            .unwrap_or(replacement)
                    } else {
                        replacement
                    };
                    return Some(replacement);
                }
                Some(if_node)
            }
            (Some(t0), Some(t1)) if first_cons.is_empty() && !second_cons.is_empty() => {
                if tails::has_unlabeled_switch_break(ast, second_cons)
                    || second_cons
                        .iter()
                        .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
                {
                    return None;
                }
                let disc_inner = skip_parentheses(ast, disc);
                let disc_dup = match ast.expr_data(disc_inner) {
                    ExprData::ThisExpression(_) if self.this_stable() => {
                        ast.expr_this_expression(disc_inner.span(ast))
                    }
                    ExprData::IdentifierReference(ident)
                        if (self.candidates.stable_bases.contains(disc_inner.node_id())
                            || (self
                                .candidates
                                .local_references
                                .contains(disc_inner.node_id())
                                && !may_have_side_effects(ast, t0)))
                            && ident.name(ast).len() <= 10 =>
                    {
                        let orig_id = disc_inner.node_id();
                        self.candidates.collapse.invalidate_read(orig_id);
                        let dup =
                            ast.expr_identifier_reference(disc_inner.span(ast), ident.name(ast));
                        let dup_id = dup.node_id();
                        self.candidates.inline.record_cloned_read(orig_id, dup_id);
                        if self.candidates.local_references.contains(orig_id) {
                            self.candidates.local_references.insert(dup_id);
                        }
                        if self.candidates.collapse.is_stable(orig_id) {
                            self.candidates.collapse.mark_stable(dup_id);
                        }
                        dup
                    }
                    _ => return None,
                };
                let cmp0_bin = ast.binary_expression(span, disc, t0, BinaryOperator::StrictEqual);
                self.compress_binary(ast, cmp0_bin);
                let mut cmp0 = Expr::BinaryExpression(cmp0_bin);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, cmp0, cmp0_bin)
                {
                    cmp0 = folded;
                }
                let cmp1_bin =
                    ast.binary_expression(span, disc_dup, t1, BinaryOperator::StrictEqual);
                self.compress_binary(ast, cmp1_bin);
                let mut cmp1 = Expr::BinaryExpression(cmp1_bin);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, cmp1, cmp1_bin)
                {
                    cmp1 = folded;
                }
                let test = conditionals::chain(ast, span, cmp0, cmp1, LogicalOperator::Or);
                let block = ast.block_statement(span, second_cons);
                if self.options.blocks {
                    self.compress_held_block(ast, block);
                }
                let if_stmt = ast.if_statement(span, test, Stmt::BlockStatement(block), None);
                if self.options.blocks {
                    statements::unwrap_if(ast, if_stmt);
                }
                let if_node = Stmt::IfStatement(if_stmt);
                if let Some(replacement) = self.compress_if(ast, if_node) {
                    let replacement = if self.options.side_effects || self.options.negate_iife {
                        self.drop_statement_values(ast, replacement)
                            .unwrap_or(replacement)
                    } else {
                        replacement
                    };
                    return Some(replacement);
                }
                Some(if_node)
            }
            _ => None,
        }
    }

    /// Simplifies `try` statements with an empty `finally` block or an empty
    /// `try` block (when the unreachable `catch` has no hoisted declarations).
    fn simplify_try(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: swc_next_ecma_ast::TryStatement,
    ) -> Option<Stmt> {
        if (self.options.blocks || self.options.dead_code)
            && let Some(finalizer) = statement.finalizer(ast)
            && finalizer.body(ast).is_empty()
        {
            if statement.handler(ast).is_some() {
                statement.set_finalizer(ast, None);
            } else {
                return Some(Stmt::BlockStatement(statement.block(ast)));
            }
        }
        if self.options.dead_code && statement.block(ast).body(ast).is_empty() {
            if let Some(handler) = statement.handler(ast) {
                let handler_body = handler.body(ast).body(ast);
                if tails::has_hoisted_decls(ast, handler_body) {
                    return None;
                }
                let stmts: Vec<_> = handler_body
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .collect();
                equiv::record_removed_stmt_reads(
                    ast,
                    &stmts,
                    &self.candidates.local_references,
                    &mut self.removed_reads.borrow_mut(),
                );
            }
            return Some(match statement.finalizer(ast) {
                Some(finalizer) => Stmt::BlockStatement(finalizer),
                None => ast.stmt_empty_statement(span),
            });
        }
        None
    }
}

fn unary_operator_cost(operator: UnaryOperator) -> usize {
    match operator {
        UnaryOperator::Typeof => "typeof ".len(),
        UnaryOperator::Void => "void ".len(),
        UnaryOperator::Delete => "delete ".len(),
        UnaryOperator::Negate
        | UnaryOperator::Positive
        | UnaryOperator::LogicalNot
        | UnaryOperator::BitwiseNot => 1,
    }
}

fn binary_operator_cost(operator: BinaryOperator) -> usize {
    match operator {
        BinaryOperator::StrictEqual
        | BinaryOperator::StrictNotEqual
        | BinaryOperator::UnsignedRightShift => 3,
        BinaryOperator::Equal
        | BinaryOperator::NotEqual
        | BinaryOperator::LessThanOrEqual
        | BinaryOperator::GreaterThanOrEqual
        | BinaryOperator::Exponent
        | BinaryOperator::LeftShift
        | BinaryOperator::RightShift
        | BinaryOperator::In => 2,
        BinaryOperator::Instanceof => " instanceof ".len(),
        BinaryOperator::LessThan
        | BinaryOperator::GreaterThan
        | BinaryOperator::Add
        | BinaryOperator::Subtract
        | BinaryOperator::Multiply
        | BinaryOperator::Divide
        | BinaryOperator::Modulo
        | BinaryOperator::BitwiseOr
        | BinaryOperator::BitwiseXor
        | BinaryOperator::BitwiseAnd => 1,
    }
}

impl Compressor {
    /// Runs the single-pass bottom-up compression and mangling traversal over
    /// `program`.
    fn walk_program(&mut self, ast: &mut Ast<'_>, program: Program) {
        self.walk_stmt_list(ast, program.body(ast));
        // Forward uses can precede their declarations. Patch recorded handles on
        // exit; this worklist never visits a node or walks its children again.
        for rewrite in std::mem::take(&mut self.pending_typeofs) {
            if !self.primitive_bindings.contains(rewrite.binding) {
                continue;
            }
            // A later rewrite may have negated the comparison.
            let operator = match rewrite.binary.operator(ast) {
                BinaryOperator::LessThan => BinaryOperator::StrictEqual,
                BinaryOperator::GreaterThan => BinaryOperator::StrictNotEqual,
                _ => continue,
            };
            let span = rewrite.binary.left(ast).span(ast);
            let undefined = undefined(ast, span);
            rewrite.binary.set_right(ast, undefined);
            rewrite.binary.set_left(ast, rewrite.argument);
            rewrite.binary.set_operator(ast, operator);
        }
        if self.options.directives {
            let strict = ast.source_type() == SourceType::Module;
            if let Some(directives) =
                redundant_directives(ast, program.directives(ast), program.body(ast), strict)
            {
                program.set_directives(ast, directives);
            }
        }
        if let Some(body) = self.compress_scope_list(ast, program.body(ast)) {
            program.set_body(ast, body);
        }
    }

    #[inline]
    fn walk_stmt_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) {
        for slot in list.iter() {
            let stmt = ast.get_node_in_sub_range(slot);
            if let Some(replacement) = self.walk_stmt(ast, stmt) {
                list.replace_slot(ast, slot, replacement);
            }
        }
    }

    #[inline]
    fn walk_expr_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Expr>) {
        for slot in list.iter() {
            let expr = ast.get_node_in_sub_range(slot);
            if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                list.replace_slot(ast, slot, replacement);
            }
        }
    }

    #[inline]
    fn walk_arguments(
        &mut self,
        ast: &mut Ast<'_>,
        args: SubRange<Argument>,
    ) -> Option<SubRange<Argument>> {
        let flatten_spreads = self.options.evaluate
            && self.options.pristine_globals
            && !self.candidates.array_prototype_used;
        let mut has_flattenable = false;
        for slot in args.iter() {
            let arg = ast.get_node_in_sub_range(slot);
            match ast.argument_data(arg) {
                ArgumentData::Expr(expr) => {
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        args.replace_slot(ast, slot, Argument::Expr(replacement));
                    }
                }
                ArgumentData::SpreadElement(spread) => {
                    let expr = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_argument(ast, replacement);
                    }
                    if flatten_spreads && is_dense_array_literal(ast, spread.argument(ast)) {
                        has_flattenable = true;
                    }
                }
            }
        }
        if !has_flattenable {
            return None;
        }
        let mut flat = Vec::with_capacity(args.len());
        for slot in args.iter() {
            let arg = ast.get_node_in_sub_range(slot);
            if let ArgumentData::SpreadElement(spread) = ast.argument_data(arg)
                && let ExprData::ArrayExpression(inner) =
                    ast.expr_data(skip_parentheses(ast, spread.argument(ast)))
                && is_dense_array(ast, inner)
            {
                for el_slot in inner.elements(ast).iter() {
                    if let Some(el) = ast.get_node_in_sub_range(el_slot) {
                        flat.push(el);
                    }
                }
            } else {
                flat.push(arg);
            }
        }
        Some(ast.add_sub_range(flat))
    }

    #[cold]
    #[inline(never)]
    fn walk_decorators(&mut self, ast: &mut Ast<'_>, decorators: SubRange<Decorator>) {
        for slot in decorators.iter() {
            let decorator = ast.get_node_in_sub_range(slot);
            let expr = decorator.expression(ast);
            if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                decorator.set_expression(ast, replacement);
            }
        }
    }

    fn walk_stmt(&mut self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        // Code after a jump never runs; the analysis counts its reads as
        // removed.
        if self.candidates.unreachable.contains(node.node_id()) {
            let span = node.span(ast);
            return Some(Stmt::EmptyStatement(ast.empty_statement(span)));
        }
        match ast.stmt_data(node) {
            StmtData::ExpressionStatement(statement) => {
                let mut expr = statement.expression(ast);
                let ctx = if self.options.booleans || self.options.conditionals {
                    TRUTHY | UNUSED
                } else {
                    0
                };
                if let Some(replacement) = self.traverse_expr(ast, expr, ctx) {
                    statement.set_expression(ast, replacement);
                    expr = replacement;
                }
                if (self.options.side_effects || self.options.negate_iife)
                    && !match ast.expr_data(expr) {
                        ExprData::AssignmentExpression(_)
                        | ExprData::UpdateExpression(_)
                        | ExprData::AwaitExpression(_)
                        | ExprData::YieldExpression(_)
                        | ExprData::MemberExpression(_)
                        | ExprData::TaggedTemplateExpression(_)
                        | ExprData::ChainExpression(_)
                        | ExprData::ThisExpression(_)
                        | ExprData::Super(_)
                        | ExprData::ImportExpression(_) => true,
                        ExprData::CallExpression(call) => {
                            ast.comments().is_empty()
                                && self.options.pure_funcs.is_empty()
                                && !matches!(
                                    ast.expr_data(call.callee(ast)),
                                    ExprData::Function(_) | ExprData::ParenthesizedExpression(_)
                                )
                        }
                        ExprData::NewExpression(_) => ast.comments().is_empty(),
                        _ => false,
                    }
                {
                    return self.drop_statement_values(ast, node);
                }
                None
            }
            StmtData::Declaration(declaration) => match ast.decl_data(declaration) {
                DeclData::VariableDeclaration(decl) => {
                    self.walk_var_decl_stmt(ast, node, declaration, decl)
                }
                // A moved function may have lost its name already.
                DeclData::Function(function) => {
                    if self
                        .candidates
                        .moved
                        .declarations
                        .contains(function.node_id())
                        || function.id(ast).is_some_and(|binding| {
                            self.candidates
                                .removed_functions
                                .contains(binding.node_id())
                        })
                    {
                        return Some(ast.stmt_empty_statement(node.span(ast)));
                    }
                    self.walk_function(ast, function);
                    None
                }
                DeclData::Class(class) => {
                    self.walk_class(ast, class);
                    self.extract_class(ast, node, class)
                        .map(|replacement| self.finish_extracted_stmt(ast, replacement))
                }
                _ => {
                    self.walk_ts_decl(ast, declaration);
                    None
                }
            },
            StmtData::BlockStatement(block) => {
                self.walk_block_statement(ast, block);
                None
            }
            StmtData::IfStatement(statement) => self.walk_if_stmt(ast, node, statement),
            StmtData::ReturnStatement(statement) => {
                if let Some(arg) = statement.argument(ast)
                    && let Some(replacement) = self.traverse_expr(ast, arg, 0)
                {
                    statement.set_argument(ast, Some(replacement));
                }
                if self.options.if_return && !self.async_generator() {
                    return conditionals::return_undefined(ast, node);
                }
                None
            }
            StmtData::BreakStatement(_)
            | StmtData::ContinueStatement(_)
            | StmtData::EmptyStatement(_)
            | StmtData::ImportDeclaration(_)
            | StmtData::ExportAllDeclaration(_)
            | StmtData::TsNamespaceExportDeclaration(_) => None,
            StmtData::ForStatement(statement) => self.walk_for_stmt(ast, node, statement),
            StmtData::WhileStatement(statement) => self.walk_while_stmt(ast, node, statement),
            StmtData::DoWhileStatement(statement) => self.walk_do_while_stmt(ast, node, statement),
            StmtData::ForInStatement(statement) => self.walk_for_in_stmt(ast, node, statement),
            StmtData::ForOfStatement(statement) => self.walk_for_of_stmt(ast, node, statement),
            StmtData::SwitchStatement(statement) => self.walk_switch_stmt(ast, node, statement),
            StmtData::TryStatement(statement) => self.walk_try_stmt(ast, node, statement),
            StmtData::ThrowStatement(statement) => {
                let arg = statement.argument(ast);
                if let Some(replacement) = self.traverse_expr(ast, arg, 0) {
                    statement.set_argument(ast, replacement);
                }
                None
            }
            StmtData::LabeledStatement(statement) => {
                self.walk_labeled_stmt(ast, statement);
                None
            }
            StmtData::WithStatement(statement) => {
                self.walk_with_stmt(ast, statement);
                None
            }
            StmtData::DebuggerStatement(_) => self
                .options
                .drop_debugger
                .then(|| ast.stmt_empty_statement(node.span(ast))),
            StmtData::ExportNamedDeclaration(export) => {
                self.walk_export_named_decl(ast, export);
                None
            }
            StmtData::ExportDefaultDeclaration(export) => {
                self.walk_export_default_decl(ast, export);
                None
            }
            StmtData::TsExportAssignment(export) => {
                let expr = export.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                    export.set_expression(ast, replacement);
                }
                None
            }
        }
    }

    #[inline(never)]
    fn walk_var_decl_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        declaration: Decl,
        var_decl: VariableDeclaration,
    ) -> Option<Stmt> {
        if let Some(empty) = self.enter_var_declaration_stmt(ast, node, var_decl) {
            return Some(empty);
        }
        self.walk_variable_declaration(ast, var_decl);
        self.extract_unused(ast, node, declaration)
            .map(|replacement| self.finish_extracted_stmt(ast, replacement))
    }

    #[inline(never)]
    fn walk_if_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: IfStatement,
    ) -> Option<Stmt> {
        if !self.candidates.nullish_rewrites.is_empty()
            && let Some(rewrite) = self.candidates.nullish_rewrites.remove(&node.node_id())
        {
            let span = node.span(ast);
            let value = rewrite.apply(ast, span);
            let replacement = ast.stmt_return_statement(span, Some(value));
            return Some(self.walk_stmt(ast, replacement).unwrap_or(replacement));
        }
        let branch_start = self.hoisted.len();
        let test = statement.test(ast);
        let test_ctx = if self.options.booleans || self.options.conditionals {
            TRUTHY
        } else {
            0
        };
        if let Some(replacement) = self.traverse_expr(ast, test, test_ctx) {
            statement.set_test(ast, replacement);
        }
        let consequent = statement.consequent(ast);
        if let Some(replacement) = self.walk_stmt(ast, consequent) {
            statement.set_consequent(ast, replacement);
        }
        let branch_middle = self.hoisted.len();
        if let Some(alternate) = statement.alternate(ast)
            && let Some(replacement) = self.walk_stmt(ast, alternate)
        {
            statement.set_alternate(ast, Some(replacement));
        }
        if self.options.dead_code
            && let Some(replacement) =
                self.remove_if(ast, node.span(ast), statement, branch_start, branch_middle)
        {
            return Some(replacement);
        }
        if self.options.blocks {
            if let StmtData::BlockStatement(block) = ast.stmt_data(statement.consequent(ast)) {
                self.compress_held_block(ast, block);
            }
            if let Some(alternate) = statement.alternate(ast)
                && let StmtData::BlockStatement(block) = ast.stmt_data(alternate)
            {
                self.compress_held_block(ast, block);
            }
            statements::unwrap_if(ast, statement);
        }
        if self.options.conditionals
            && let Some(replacement) = self.compress_if(ast, node)
        {
            let replacement = if self.options.side_effects || self.options.negate_iife {
                self.drop_statement_values(ast, replacement)
                    .unwrap_or(replacement)
            } else {
                replacement
            };
            return Some(replacement);
        }
        None
    }

    #[inline(never)]
    fn walk_for_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForStatement,
    ) -> Option<Stmt> {
        let branch_start = self.hoisted.len();
        let mark_contexts = self.options.booleans || self.options.conditionals;
        let unused_ctx = if mark_contexts { TRUTHY | UNUSED } else { 0 };
        let truthy_ctx = if mark_contexts { TRUTHY } else { 0 };
        if let Some(init) = statement.init(ast) {
            match ast.for_statement_init_data(init) {
                ForStatementInitData::Expr(expr) => {
                    if let Some(replacement) = self.traverse_expr(ast, expr, unused_ctx) {
                        statement.set_init(ast, Some(ForStatementInit::Expr(replacement)));
                    }
                }
                ForStatementInitData::VariableDeclaration(declaration) => {
                    if let Some(Some(scope)) = self.var_scopes.last_mut()
                        && !scope.found
                        && scope.target.is_none()
                        && scope.lexical.is_none()
                    {
                        let kind = declaration.kind(ast);
                        if kind == VariableKind::Var {
                            if !declaration.declare(ast) {
                                scope.target = Some(declaration);
                                scope.found = true;
                            }
                        } else {
                            scope.lexical = Some(node.node_id());
                        }
                    }
                    self.walk_variable_declaration(ast, declaration);
                }
            }
        }
        if let Some(test) = statement.test(ast)
            && let Some(replacement) = self.traverse_expr(ast, test, truthy_ctx)
        {
            statement.set_test(ast, Some(replacement));
        }
        if let Some(update) = statement.update(ast)
            && let Some(replacement) = self.traverse_expr(ast, update, unused_ctx)
        {
            statement.set_update(ast, Some(replacement));
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        self.exit_lexical(node.node_id());
        if self.options.dead_code
            && let Some(replacement) = self.remove_for(ast, node.span(ast), statement, branch_start)
        {
            return Some(replacement);
        }
        if self.options.side_effects
            && let Some(replacement) = self.drop_statement_values(ast, node)
        {
            return Some(replacement);
        }
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
        if self.options.loops {
            return self.compress_loop(ast, node);
        }
        None
    }

    #[inline(never)]
    fn walk_while_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: WhileStatement,
    ) -> Option<Stmt> {
        let branch_start = self.hoisted.len();
        let test = statement.test(ast);
        let test_ctx = if self.options.booleans || self.options.conditionals {
            TRUTHY
        } else {
            0
        };
        if let Some(replacement) = self.traverse_expr(ast, test, test_ctx) {
            statement.set_test(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        if self.options.dead_code
            && let Some(replacement) =
                self.remove_while(ast, node.span(ast), statement, branch_start)
        {
            return Some(replacement);
        }
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
        if self.options.loops {
            return self.compress_loop(ast, node);
        }
        None
    }

    #[inline(never)]
    fn walk_do_while_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: DoWhileStatement,
    ) -> Option<Stmt> {
        let test = statement.test(ast);
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        let test_ctx = if self.options.booleans || self.options.conditionals {
            TRUTHY
        } else {
            0
        };
        if let Some(replacement) = self.traverse_expr(ast, test, test_ctx) {
            statement.set_test(ast, replacement);
        }
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        // `do{a()}while(x)` is not longer than `do a();while(x)`, and
        // some engines misparse a `do` body without braces.
        if self.options.blocks
            && let StmtData::BlockStatement(block) = ast.stmt_data(statement.body(ast))
        {
            self.compress_held_block(ast, block);
        }
        if self.options.loops {
            return self.compress_loop(ast, node);
        }
        None
    }

    #[inline(never)]
    fn walk_for_in_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForInStatement,
    ) -> Option<Stmt> {
        let left = statement.left(ast);
        self.enter_for_left_lexical(ast, node.node_id(), left);
        self.walk_for_left(ast, left);
        let right = statement.right(ast);
        if let Some(replacement) = self.traverse_expr(ast, right, 0) {
            statement.set_right(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        self.exit_lexical(node.node_id());
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.hoist_vars && self.hoisting_vars() {
            self.hoist_loop_head(ast, node, statement.left(ast));
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
        None
    }

    #[inline(never)]
    fn walk_for_of_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForOfStatement,
    ) -> Option<Stmt> {
        let left = statement.left(ast);
        self.enter_for_left_lexical(ast, node.node_id(), left);
        self.walk_for_left(ast, left);
        let right = statement.right(ast);
        if let Some(replacement) = self.traverse_expr(ast, right, 0) {
            statement.set_right(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        self.exit_lexical(node.node_id());
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.hoist_vars && self.hoisting_vars() {
            self.hoist_loop_head(ast, node, statement.left(ast));
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
        None
    }

    #[inline]
    fn walk_for_left(&mut self, ast: &mut Ast<'_>, left: ForStatementLeft) {
        match ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(ast, decl);
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                self.walk_assignment_target(ast, target);
            }
        }
    }

    #[inline(never)]
    fn walk_switch_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: SwitchStatement,
    ) -> Option<Stmt> {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && !scope.found
            && scope.lexical.is_none()
            && statement.cases(ast).iter().any(|id| {
                let case = ast.get_node_in_sub_range(id);
                case.consequent(ast)
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
            })
        {
            scope.lexical = Some(node.node_id());
        }
        let discriminant = statement.discriminant(ast);
        if let Some(replacement) = self.traverse_expr(ast, discriminant, 0) {
            statement.set_discriminant(ast, replacement);
        }
        for slot in statement.cases(ast).iter() {
            let case = ast.get_node_in_sub_range(slot);
            if let Some(test) = case.test(ast)
                && let Some(replacement) = self.traverse_expr(ast, test, 0)
            {
                case.set_test(ast, Some(replacement));
            }
            let consequent = case.consequent(ast);
            self.walk_stmt_list(ast, consequent);
            if let Some(consequent) = self.compress_list(ast, consequent) {
                case.set_consequent(ast, consequent);
            }
        }
        self.exit_lexical(node.node_id());
        loop {
            let mut changed = false;
            if self.options.if_return {
                changed |= tails::trim_switch_break(ast, node);
            }
            if self.options.dead_code || self.options.if_return {
                changed |= tails::trim_trailing_empty_cases(
                    ast,
                    statement,
                    &self.candidates.local_references,
                    &mut self.removed_reads.borrow_mut(),
                );
            }
            if !changed {
                break;
            }
        }
        if self.options.if_return
            && tails::merge_switch_cases(
                ast,
                node,
                &self.candidates.local_references,
                &mut self.removed_reads.borrow_mut(),
            )
        {
            tails::trim_trailing_empty_cases(
                ast,
                statement,
                &self.candidates.local_references,
                &mut self.removed_reads.borrow_mut(),
            );
        }
        self.simplify_switch(ast, node, statement)
    }

    #[inline(never)]
    fn walk_try_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: TryStatement,
    ) -> Option<Stmt> {
        let block = statement.block(ast);
        self.walk_block_statement(ast, block);
        if let Some(handler) = statement.handler(ast) {
            // `catch (a) {}` becomes `catch {}` when `a` is unused. A pattern
            // can run code, so it is kept.
            if let Some(param) = handler.param(ast)
                && let BindingPatternData::BindingIdentifier(binding) =
                    ast.binding_pattern_data(param)
                && self
                    .candidates
                    .unused_catch_params
                    .contains(binding.node_id())
            {
                handler.set_param(ast, None);
            }
            if let Some(Some(scope)) = self.var_scopes.last_mut()
                && !scope.found
                && scope.lexical.is_none()
                && handler.param(ast).is_some()
            {
                scope.lexical = Some(handler.node_id());
            }
            if let Some(param) = handler.param(ast) {
                self.walk_binding_pattern(ast, param);
            }
            self.walk_block_statement(ast, handler.body(ast));
            self.exit_lexical(handler.node_id());
        }
        if let Some(finalizer) = statement.finalizer(ast) {
            self.walk_block_statement(ast, finalizer);
        }
        if self.options.blocks {
            self.compress_held_block(ast, block);
            if let Some(handler) = statement.handler(ast) {
                self.compress_held_block(ast, handler.body(ast));
            }
            if let Some(finalizer) = statement.finalizer(ast) {
                self.compress_held_block(ast, finalizer);
            }
        }
        self.simplify_try(ast, node.span(ast), statement)
    }

    #[inline(never)]
    fn walk_labeled_stmt(&mut self, ast: &mut Ast<'_>, statement: LabeledStatement) {
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
    }

    #[inline(never)]
    fn walk_with_stmt(&mut self, ast: &mut Ast<'_>, statement: WithStatement) {
        let object = statement.object(ast);
        if let Some(replacement) = self.traverse_expr(ast, object, 0) {
            statement.set_object(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_export_named_decl(&mut self, ast: &mut Ast<'_>, export: ExportNamedDeclaration) {
        if let Some(decl) = export.declaration(ast) {
            self.walk_decl(ast, decl);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_export_default_decl(&mut self, ast: &mut Ast<'_>, export: ExportDefaultDeclaration) {
        match ast.export_default_declaration_kind_data(export.declaration(ast)) {
            ExportDefaultDeclarationKindData::Expr(value) => {
                if let Some(replacement) = self.traverse_expr(ast, value, NAMING_POSITION) {
                    export.set_declaration(ast, ExportDefaultDeclarationKind::Expr(replacement));
                }
            }
            ExportDefaultDeclarationKindData::Function(function) => {
                self.walk_function(ast, function);
            }
            ExportDefaultDeclarationKindData::Class(class) => {
                self.walk_class(ast, class);
            }
            ExportDefaultDeclarationKindData::TsFunction(ts_fn) => {
                self.walk_ts_function(ast, ts_fn);
            }
            ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_) => {}
        }
    }

    fn walk_decl(&mut self, ast: &mut Ast<'_>, declaration: Decl) {
        match ast.decl_data(declaration) {
            DeclData::VariableDeclaration(decl) => self.walk_variable_declaration(ast, decl),
            DeclData::Function(function) => self.walk_function(ast, function),
            DeclData::Class(class) => self.walk_class(ast, class),
            _ => self.walk_ts_decl(ast, declaration),
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_decl(&mut self, ast: &mut Ast<'_>, declaration: Decl) {
        match ast.decl_data(declaration) {
            DeclData::TsFunction(ts_fn) => self.walk_ts_function(ast, ts_fn),
            DeclData::TsEnumDeclaration(ts_enum) => {
                for slot in ts_enum.body(ast).members(ast).iter() {
                    let member = ast.get_node_in_sub_range(slot);
                    if let TsEnumMemberNameData::TemplateLiteral(template) =
                        ast.ts_enum_member_name_data(member.id(ast))
                    {
                        self.walk_expr_list(ast, template.expressions(ast));
                    }
                    if let Some(init) = member.initializer(ast)
                        && let Some(replacement) = self.traverse_expr(ast, init, 0)
                    {
                        member.set_initializer(ast, Some(replacement));
                    }
                }
            }
            DeclData::TsModuleDeclaration(module) => self.walk_ts_module_declaration(ast, module),
            _ => {}
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_function(&mut self, ast: &mut Ast<'_>, ts_fn: TsFunction) {
        self.walk_formal_parameters(ast, ts_fn.params(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_module_declaration(&mut self, ast: &mut Ast<'_>, module: TsModuleDeclaration) {
        if let Some(body) = module.body(ast) {
            match ast.ts_module_body_data(body) {
                TsModuleBodyData::TsModuleBlock(block) => self.walk_stmt_list(ast, block.body(ast)),
                TsModuleBodyData::TsModuleDeclaration(nested) => {
                    self.walk_ts_module_declaration(ast, nested);
                }
            }
        }
    }

    fn walk_block_statement(&mut self, ast: &mut Ast<'_>, block: BlockStatement) {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && !scope.found
            && scope.lexical.is_none()
            && statements::declares_lexical(ast, block)
        {
            scope.lexical = Some(block.node_id());
        }
        let body = block.body(ast);
        let check_lexical = self.options.blocks;
        let mut has_lexical = false;
        for slot in body.iter() {
            let mut stmt = ast.get_node_in_sub_range(slot);
            if let Some(replacement) = self.walk_stmt(ast, stmt) {
                body.replace_slot(ast, slot, replacement);
                stmt = replacement;
            }
            if check_lexical && !has_lexical && dead_code::is_lexical(ast, stmt) {
                has_lexical = true;
            }
        }
        self.exit_lexical(block.node_id());
        // A block without block-scoped declarations is compressed by the
        // node that holds it; see `compress_held_block`.
        if (!self.options.blocks || has_lexical)
            && let Some(body) = self.compress_list(ast, body)
        {
            block.set_body(ast, body);
        }
    }

    fn walk_function_body(&mut self, ast: &mut Ast<'_>, node: FunctionBody) {
        self.walk_stmt_list(ast, node.body(ast));
        if self.options.directives {
            let strict = self.candidates.strict_bodies.contains(node.node_id());
            if let Some(directives) =
                redundant_directives(ast, node.directives(ast), node.body(ast), strict)
            {
                node.set_directives(ast, directives);
            }
        }
        // Values move first: the tail rewrite depends on the statements that
        // remain.
        if let Some(body) = self.collapse(ast, node.body(ast), true) {
            node.set_body(ast, body);
        }
        let removed = self.removed_reads.borrow().len();
        if self.options.if_return
            && let Some(body) = self.compress_tail(ast, node.body(ast), tails::Jump::Return)
        {
            node.set_body(ast, body);
        }
        self.compress_function_statements(ast, node);
        let mut removed = removed;
        while let Some(body) = self.collapse_again(ast, node.body(ast), true, removed) {
            node.set_body(ast, body);
            removed = self.removed_reads.borrow().len();
            self.compress_function_statements(ast, node);
        }
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            vars::declare(ast, node, scope);
        }
    }

    #[inline]
    fn walk_function(&mut self, ast: &mut Ast<'_>, node: Function) {
        self.walk_function_with_derived(ast, node, false);
    }

    #[inline(never)]
    fn walk_function_with_derived(
        &mut self,
        ast: &mut Ast<'_>,
        node: Function,
        is_derived_ctor: bool,
    ) {
        match node.function_type(ast) {
            FunctionType::FunctionExpression => {
                if node
                    .id(ast)
                    .is_some_and(|id| self.candidates.unused_names.contains(id.node_id()))
                {
                    node.set_id(ast, None);
                }
            }
            FunctionType::FunctionDeclaration => {
                if self.options.dead_code {
                    self.hoisted.push(Hoisted::Function);
                }
            }
        }
        if !self.candidates.parameters.is_empty()
            && let Some(&kept) = self.candidates.parameters.get(&node.node_id())
        {
            parameters::trim(ast, node.params(ast), kept);
        }
        let hoisted_start = self.enter_function_scope(true);
        let prev_function_flags = self.function_flags;
        let is_async = node.r#async(ast);
        let is_generator = node.generator(ast);
        let mut flags = 0;
        if is_async && is_generator {
            flags |= FUNCTION_ASYNC_GENERATOR;
        }
        if is_async || is_generator {
            flags |= FUNCTION_CAN_SUSPEND;
        }
        self.function_flags = flags;
        let prev_derived_this = self.derived_this;
        self.derived_this = is_derived_ctor;
        self.walk_formal_parameters(ast, node.params(ast));
        self.walk_function_body(ast, node.body(ast));
        self.exit_function_scope(hoisted_start);
        self.function_flags = prev_function_flags;
        self.derived_this = prev_derived_this;
    }

    #[inline(never)]
    fn walk_class(&mut self, ast: &mut Ast<'_>, class: Class) {
        if class.class_type(ast) == ClassType::ClassExpression
            && class
                .id(ast)
                .is_some_and(|id| self.candidates.unused_names.contains(id.node_id()))
        {
            class.set_id(ast, None);
        }
        let is_derived = class.super_class(ast).is_some();
        let decorators = class.decorators(ast);
        if !decorators.is_empty() {
            self.walk_decorators(ast, decorators);
        }
        if let Some(super_class) = class.super_class(ast)
            && let Some(replacement) = self.traverse_expr(ast, super_class, 0)
        {
            class.set_super_class(ast, Some(replacement));
        }
        let drop_static = self.options.blocks || self.options.unused;
        let drop_ctor = self.options.unused && !is_derived;
        let class_body = class.body(ast);
        let elements = class_body.body(ast);
        let mut has_removable = false;
        for slot in elements.iter() {
            match ast.class_element_data(ast.get_node_in_sub_range(slot)) {
                ClassElementData::MethodDefinition(method) => {
                    let decorators = method.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    if method.computed(ast) {
                        let key = method.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            method.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    let is_derived_ctor =
                        is_derived && method.kind(ast) == MethodDefinitionKind::Constructor;
                    self.walk_function_with_derived(ast, method.value(ast), is_derived_ctor);
                    self.rename_property(ast, method.key(ast));
                    if self.options.properties {
                        properties::method_definition(ast, method);
                    }
                    if drop_ctor && is_empty_class_constructor(ast, method) {
                        has_removable = true;
                    }
                }
                ClassElementData::PropertyDefinition(prop) => {
                    let value = prop.value(ast);
                    let decorators = prop.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    if prop.computed(ast) {
                        let key = prop.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            prop.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    if let Some(val) = value
                        && let Some(replacement) = self.traverse_expr(ast, val, NAMING_POSITION)
                    {
                        prop.set_value(ast, Some(replacement));
                    }
                    self.rename_property(ast, prop.key(ast));
                    if self.options.properties {
                        properties::property_definition(ast, prop);
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    let hoisted_start = self.enter_function_scope(false);
                    let prev_function_flags = self.function_flags;
                    self.function_flags = 0;
                    self.walk_stmt_list(ast, block.body(ast));
                    if let Some(body) = self.compress_scope_list(ast, block.body(ast)) {
                        block.set_body(ast, body);
                    }
                    self.exit_function_scope(hoisted_start);
                    self.function_flags = prev_function_flags;
                    if drop_static && block.body(ast).is_empty() {
                        has_removable = true;
                    }
                }
                ClassElementData::TsMethodDefinition(method) => {
                    let decorators = method.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    if method.computed(ast) {
                        let key = method.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            method.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    self.walk_ts_function(ast, method.value(ast));
                }
                ClassElementData::TsIndexSignature(_) => {}
            }
        }
        if has_removable {
            let kept: Vec<_> = elements
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .filter(|&elem| match ast.class_element_data(elem) {
                    ClassElementData::StaticBlock(sb) if drop_static => !sb.body(ast).is_empty(),
                    ClassElementData::MethodDefinition(method) if drop_ctor => {
                        !is_empty_class_constructor(ast, method)
                    }
                    _ => true,
                })
                .collect();
            let range = ast.add_sub_range(kept);
            class_body.set_body(ast, range);
        }
    }

    fn walk_variable_declaration(&mut self, ast: &mut Ast<'_>, node: VariableDeclaration) {
        match node.kind(ast) {
            VariableKind::Var if self.options.dead_code => {
                self.hoisted.push(Hoisted::Var(node));
            }
            VariableKind::Const if self.options.const_to_let => {
                declarations::const_to_let(
                    ast,
                    node,
                    &self.candidates.kept_consts,
                    &mut self.bindings,
                );
            }
            _ => {}
        }
        let is_let = node.kind(ast) == VariableKind::Let;
        for slot in node.declarators(ast).iter() {
            let decl = ast.get_node_in_sub_range(slot);
            let init = decl.init(ast);
            if let Some(replacement) = self.walk_binding_pattern(ast, decl.id(ast)) {
                decl.set_id(ast, replacement);
            }
            if let Some(mut init) = init {
                if let Some(replacement) = self.traverse_expr(ast, init, NAMING_POSITION) {
                    decl.set_init(ast, Some(replacement));
                    init = replacement;
                }
                let decl_id = decl.node_id();
                if is_let
                    && self.options.side_effects
                    && !self.extracted.contains(decl_id)
                    && !self.trailing.contains(&decl_id)
                    && matches!(
                        ast.binding_pattern_data(decl.id(ast)),
                        BindingPatternData::BindingIdentifier(_)
                    )
                    && Value::of(ast, init) == Some(Value::Undefined)
                {
                    decl.set_init(ast, None);
                }
            }
        }
    }

    fn walk_formal_parameters(&mut self, ast: &mut Ast<'_>, params: FormalParameters) {
        for slot in params.items(ast).iter() {
            let item = ast.get_node_in_sub_range(slot);
            match ast.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(param) => {
                    self.walk_formal_parameter(ast, param);
                }
                FormalParameterItemData::TsParameterProperty(prop) => {
                    let decorators = prop.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    self.walk_formal_parameter(ast, prop.parameter(ast));
                }
            }
        }
        if let Some(rest) = params.rest(ast) {
            let decorators = rest.decorators(ast);
            if !decorators.is_empty() {
                self.walk_decorators(ast, decorators);
            }
            self.walk_formal_parameter_pattern(ast, rest.argument(ast));
        }
    }

    #[inline]
    fn walk_formal_parameter_pattern(
        &mut self,
        ast: &mut Ast<'_>,
        pattern: FormalParameterPattern,
    ) {
        match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(_) => {}
            FormalParameterPatternData::ArrayPattern(array) => {
                self.walk_array_pattern(ast, array);
            }
            FormalParameterPatternData::ObjectPattern(object) => {
                self.walk_object_pattern(ast, object);
            }
        }
    }

    #[inline]
    fn walk_formal_parameter(&mut self, ast: &mut Ast<'_>, param: FormalParameter) {
        let decorators = param.decorators(ast);
        if !decorators.is_empty() {
            self.walk_decorators(ast, decorators);
        }
        let initializer = param.initializer(ast);
        self.walk_formal_parameter_pattern(ast, param.pattern(ast));
        if let Some(init) = initializer
            && let Some(replacement) = self.traverse_expr(ast, init, NAMING_POSITION)
        {
            param.set_initializer(ast, Some(replacement));
        }
    }

    #[inline]
    fn walk_binding_pattern(
        &mut self,
        ast: &mut Ast<'_>,
        pattern: BindingPattern,
    ) -> Option<BindingPattern> {
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(_) => None,
            BindingPatternData::SimpleAssignmentTarget(target) => {
                self.walk_simple_assignment_target(ast, target);
                None
            }
            BindingPatternData::AssignmentPattern(assign) => {
                let mut right = assign.right(ast);
                let mut left = assign.left(ast);
                if let Some(replacement) = self.walk_binding_pattern(ast, left) {
                    assign.set_left(ast, replacement);
                    left = replacement;
                }
                if let Some(replacement) = self.traverse_expr(ast, right, NAMING_POSITION) {
                    assign.set_right(ast, replacement);
                    right = replacement;
                }
                if self.options.side_effects && Value::of(ast, right) == Some(Value::Undefined) {
                    return Some(left);
                }
                None
            }
            BindingPatternData::BindingRestElement(rest) => {
                if let Some(replacement) = self.walk_binding_pattern(ast, rest.argument(ast)) {
                    rest.set_argument(ast, replacement);
                }
                None
            }
            BindingPatternData::ArrayPattern(array) => {
                self.walk_array_pattern(ast, array);
                None
            }
            BindingPatternData::ObjectPattern(object) => {
                self.walk_object_pattern(ast, object);
                None
            }
        }
    }

    #[inline(never)]
    fn walk_array_pattern(&mut self, ast: &mut Ast<'_>, array: ArrayPattern) {
        let elements = array.elements(ast);
        for slot in elements.iter() {
            if let Some(elem) = ast.get_node_in_sub_range(slot)
                && let Some(replacement) = self.walk_binding_pattern(ast, elem)
            {
                elements.replace_slot(ast, slot, Some(replacement));
            }
        }
        if let Some(rest) = array.rest(ast)
            && let Some(replacement) = self.walk_binding_pattern(ast, rest.argument(ast))
        {
            rest.set_argument(ast, replacement);
        }
    }

    #[inline(never)]
    fn walk_object_pattern(&mut self, ast: &mut Ast<'_>, object: ObjectPattern) {
        for slot in object.properties(ast).iter() {
            let prop = ast.get_node_in_sub_range(slot);
            if prop.computed(ast) {
                let key = prop.key(ast);
                if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                    && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                {
                    prop.set_key(ast, PropertyKey::Expr(replacement));
                }
            }
            if let Some(replacement) = self.walk_binding_pattern(ast, prop.value(ast)) {
                prop.set_value(ast, replacement);
            }
            let renames = &self.candidates.property_renames;
            if !renames.is_empty() && !renames.is_external_read(prop.node_id()) {
                renames.rename_key(ast, prop.key(ast));
            }
            if self.options.properties {
                properties::binding_property(ast, prop);
            }
            if prop.shorthand(ast)
                && !key_is(ast, prop.key(ast), binding_name(ast, prop.value(ast)))
            {
                prop.set_shorthand(ast, false);
            }
        }
        if let Some(rest) = object.rest(ast)
            && let Some(replacement) = self.walk_binding_pattern(ast, rest.argument(ast))
        {
            rest.set_argument(ast, replacement);
        }
    }

    #[inline]
    fn walk_assignment_target(&mut self, ast: &mut Ast<'_>, target: AssignmentTarget) {
        match ast.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                self.walk_simple_assignment_target(ast, simple);
            }
            AssignmentTargetData::ArrayAssignmentTarget(array) => {
                self.walk_array_pattern(ast, array);
            }
            AssignmentTargetData::ObjectAssignmentTarget(object) => {
                self.walk_object_pattern(ast, object);
            }
        }
    }

    #[inline]
    fn walk_simple_assignment_target(&mut self, ast: &mut Ast<'_>, target: SimpleAssignmentTarget) {
        match ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(_) => {}
            SimpleAssignmentTargetData::MemberExpression(member) => {
                let object = member.object(ast);
                if let Some(replacement) = self.traverse_expr(ast, object, 0) {
                    member.set_object(ast, replacement);
                }
                let computed = member.computed(ast);
                if computed {
                    let prop = member.property(ast);
                    if let PropertyKeyData::Expr(prop_expr) = ast.property_key_data(prop)
                        && let Some(replacement) = self.traverse_expr(ast, prop_expr, 0)
                    {
                        member.set_property(ast, PropertyKey::Expr(replacement));
                    }
                }
                let renames = &self.candidates.property_renames;
                if !renames.is_empty() && !renames.is_external_read(member.node_id()) {
                    renames.rename_key(ast, member.property(ast));
                }
                if computed && self.options.properties {
                    properties::member(ast, member);
                }
            }
            SimpleAssignmentTargetData::TsAsExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            SimpleAssignmentTargetData::TsTypeAssertion(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            SimpleAssignmentTargetData::TsNonNullExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
        }
    }

    /// Compresses and mangles `node` in a single bottom-up pass, returning
    /// `Some(replacement)` only when the parent slot must be updated.
    fn traverse_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let data = ast.expr_data(node);
        match data {
            ExprData::IdentifierReference(ident) => {
                let id = node.node_id();
                if self.candidates.moved.use_nodes.contains(id) {
                    return self.walk_moved_function_use(ast, node, ident, id, ctx);
                }
                if self.candidates.replaced.contains(id)
                    && let Some(replacement) = self.global(ast, node)
                {
                    return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                }
                if ctx & NAMING_POSITION != 0 && self.options.collapse_vars {
                    self.set_node_flag(id, NAMING_POSITION);
                }
                None
            }
            ExprData::NumericLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::MetaProperty(_)
            | ExprData::PrivateIdentifier(_) => None,
            ExprData::BooleanLiteral(literal) => {
                if self.options.booleans {
                    let span = node.span(ast);
                    let argument = number(ast, span, if literal.value(ast) { 0.0 } else { 1.0 });
                    return Some(Expr::UnaryExpression(ast.unary_expression(
                        span,
                        argument,
                        UnaryOperator::LogicalNot,
                    )));
                }
                None
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                let inner = parenthesized.expression(ast);
                Some(self.traverse_expr(ast, inner, ctx).unwrap_or(inner))
            }
            ExprData::MemberExpression(member) => {
                let mut object = member.object(ast);
                if let Some(replacement) = self.traverse_expr(ast, object, 0) {
                    member.set_object(ast, replacement);
                    object = replacement;
                }
                let computed = member.computed(ast);
                if computed {
                    let prop = member.property(ast);
                    if let PropertyKeyData::Expr(prop_expr) = ast.property_key_data(prop)
                        && let Some(replacement) = self.traverse_expr(ast, prop_expr, 0)
                    {
                        member.set_property(ast, PropertyKey::Expr(replacement));
                    }
                }
                // Renaming first lets `a["my-key"]` become `a.g`.
                let renames = &self.candidates.property_renames;
                if !renames.is_empty() && !renames.is_external_read(node.node_id()) {
                    renames.rename_key(ast, member.property(ast));
                }
                if computed && self.options.properties {
                    properties::member(ast, member);
                }
                let optional = member.optional(ast);
                let replacement = if self.candidates.replaced.contains(node.node_id())
                    && let Some(replacement) = self.global(ast, node)
                {
                    Some(replacement)
                } else if self.options.evaluate && !optional {
                    match ast.expr_data(object) {
                        ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_) => {
                            self.fold_member(ast, node, member, ctx)
                        }
                        ExprData::StringLiteral(_) => self.fold_string_member(ast, node, member),
                        ExprData::ParenthesizedExpression(_) => self
                            .fold_member(ast, node, member, ctx)
                            .or_else(|| self.fold_string_member(ast, node, member)),
                        _ => None,
                    }
                } else {
                    None
                };
                if replacement.is_some() {
                    return self.keep_unnamed_data(ast, node, data, replacement, ctx);
                }
                let persist = ctx & (KEPT_MEMBER | TYPEOF_MEMBER | NAMING_POSITION);
                if persist != 0
                    && self.options.evaluate
                    && !optional
                    && (self.options.collapse_vars || self.options.inline)
                {
                    self.set_node_flag(node.node_id(), persist);
                }
                None
            }
            ExprData::CallExpression(call) => {
                let id = node.node_id();
                if self.options.drop_console && self.candidates.dropped_calls.contains(id) {
                    return Some(undefined(ast, node.span(ast)));
                }
                let mut callee = call.callee(ast);
                if !self.candidates.trimmed_args.is_empty()
                    && let Some(&trimmed) = self.candidates.trimmed_args.get(&id)
                {
                    parameters::trim_args(ast, call, trimmed);
                }
                if let Some(replacement) =
                    self.traverse_expr(ast, callee, REFERENCE_POSITION | KEPT_MEMBER)
                {
                    call.set_callee(ast, replacement);
                    callee = replacement;
                }
                let arguments = call.arguments(ast);
                if !arguments.is_empty()
                    && let Some(flat) = self.walk_arguments(ast, arguments)
                {
                    call.set_arguments(ast, flat);
                }
                if !self.candidates.property_renames.is_empty() {
                    self.candidates.property_renames.rename_call(ast, call);
                }
                let mut callee_inner = callee;
                let mut callee_data = ast.expr_data(callee_inner);
                while let ExprData::ParenthesizedExpression(parenthesized) = callee_data {
                    callee_inner = parenthesized.expression(ast);
                    callee_data = ast.expr_data(callee_inner);
                }
                let replacement = match callee_data {
                    ExprData::MemberExpression(member) => {
                        if self.options.pristine_globals && !call.optional(ast) {
                            let math = if self.candidates.has_math_reads {
                                self.compress_math_call(ast, node, call)
                            } else {
                                None
                            };
                            math.or_else(|| {
                                if self.options.evaluate && !self.candidates.string_prototype_used {
                                    self.compress_string_call(ast, node, call)
                                } else {
                                    None
                                }
                            })
                            .or_else(|| {
                                if self.options.evaluate
                                    && !self.candidates.array_prototype_used
                                    && matches!(
                                        ast.expr_data(member.object(ast)),
                                        ExprData::ArrayExpression(_)
                                            | ExprData::ParenthesizedExpression(_)
                                    )
                                {
                                    self.compress_array_join(ast, node, call)
                                } else {
                                    None
                                }
                            })
                            .or_else(|| {
                                if self.options.evaluate
                                    && self.options.target >= 2015
                                    && self.candidates.number_static_safe
                                {
                                    self.compress_number_static_call(ast, node, call, member)
                                } else {
                                    None
                                }
                            })
                        } else {
                            None
                        }
                    }
                    ExprData::IdentifierReference(ident) => {
                        if self.options.pristine_globals
                            && !call.optional(ast)
                            && self
                                .candidates
                                .constructors
                                .contains(callee_inner.node_id())
                            && call.type_arguments(ast).is_none()
                        {
                            self.compress_builtin_ident_call(
                                ast,
                                node,
                                call,
                                ident,
                                Context::from_flags(ctx),
                            )
                        } else if self.options.inline
                            && !self.candidates.wrapper_calls.is_empty()
                            && let Some(&body) = self.candidates.wrapper_calls.get(&id)
                        {
                            Some(self.inline_wrapper_call_expr(ast, node, call, body, ctx))
                        } else {
                            None
                        }
                    }
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                        self.exit_iife_call(ast, node, call, ctx)
                    }
                    ExprData::CallExpression(_) => {
                        self.exit_nested_call(ast, node, call, callee, callee_inner, ctx)
                    }
                    _ => None,
                };
                if replacement.is_some() {
                    return self.keep_unnamed_data(ast, node, data, replacement, ctx);
                }
                let pos = ctx & (REFERENCE_POSITION | NAMING_POSITION);
                if pos != 0 {
                    let mut persist = 0;
                    if pos & REFERENCE_POSITION != 0 && self.options.inline {
                        persist |= REFERENCE_POSITION;
                    }
                    if pos & NAMING_POSITION != 0
                        && (self.options.keep_fn_names || self.options.keep_class_names)
                        && (self.options.collapse_vars || self.options.inline)
                    {
                        persist |= NAMING_POSITION;
                    }
                    if persist != 0 {
                        self.set_node_flag(id, persist);
                    }
                }
                None
            }
            ExprData::BinaryExpression(binary) => {
                let mut left = binary.left(ast);
                if let Some(replacement) = self.traverse_expr(ast, left, 0) {
                    binary.set_left(ast, replacement);
                    left = replacement;
                }
                let mut right = binary.right(ast);
                if let Some(replacement) = self.traverse_expr(ast, right, 0) {
                    binary.set_right(ast, replacement);
                    right = replacement;
                }
                let mut operator = binary.operator(ast);
                if !self.candidates.property_renames.is_empty()
                    && operator == BinaryOperator::In
                    && !self
                        .candidates
                        .property_renames
                        .is_external_read(node.node_id())
                {
                    self.candidates.property_renames.rename_string(ast, left);
                }
                if matches!(
                    operator,
                    BinaryOperator::StrictEqual
                        | BinaryOperator::StrictNotEqual
                        | BinaryOperator::Equal
                        | BinaryOperator::NotEqual
                        | BinaryOperator::LessThan
                        | BinaryOperator::GreaterThan
                ) && self.compress_binary_with_op(ast, binary, operator)
                {
                    left = binary.left(ast);
                    right = binary.right(ast);
                    operator = binary.operator(ast);
                }
                if self.options.evaluate {
                    if let Some(left_const) = Value::of(ast, left) {
                        let right_val = Value::of(ast, right);
                        if let Some(replacement) = self.fold_binary_with_left(
                            ast, node, operator, left, right, left_const, right_val,
                        ) {
                            return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                        }
                        if self.options.comparisons
                            && let Value::Boolean(flag) = left_const
                            && right_val.is_none()
                            && matches!(
                                operator,
                                BinaryOperator::Equal
                                    | BinaryOperator::NotEqual
                                    | BinaryOperator::StrictEqual
                                    | BinaryOperator::StrictNotEqual
                            )
                            && let Some(replacement) =
                                fold_bool_comparison_operand(ast, operator, right, flag)
                        {
                            return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                        }
                    } else {
                        if let Some(replacement) =
                            self.fold_binary_without_left(ast, node, operator, left, right)
                        {
                            return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                        }
                        if self.options.comparisons
                            && matches!(
                                operator,
                                BinaryOperator::Equal
                                    | BinaryOperator::NotEqual
                                    | BinaryOperator::StrictEqual
                                    | BinaryOperator::StrictNotEqual
                            )
                            && let Some(Value::Boolean(flag)) = Value::of(ast, right)
                            && let Some(replacement) =
                                fold_bool_comparison_operand(ast, operator, left, flag)
                        {
                            return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                        }
                    }
                } else if self.options.comparisons
                    && matches!(
                        operator,
                        BinaryOperator::Equal
                            | BinaryOperator::NotEqual
                            | BinaryOperator::StrictEqual
                            | BinaryOperator::StrictNotEqual
                    )
                    && let Some(replacement) = fold_bool_comparison(ast, operator, left, right)
                {
                    return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                }
                None
            }
            ExprData::AssignmentExpression(assignment) => {
                let left = assignment.left(ast);
                let right = assignment.right(ast);
                let mut right_ctx = 0;
                match ast.assignment_target_data(left) {
                    AssignmentTargetData::SimpleAssignmentTarget(target) => {
                        if let SimpleAssignmentTargetData::IdentifierReference(_) =
                            ast.simple_assignment_target_data(target)
                        {
                            // Only an assignment to a name names the value.
                            if matches!(
                                assignment.operator(ast),
                                AssignmentOperator::Assign
                                    | AssignmentOperator::LogicalAndAssign
                                    | AssignmentOperator::LogicalOrAssign
                                    | AssignmentOperator::NullishAssign
                            ) {
                                right_ctx = NAMING_POSITION;
                            }
                        } else {
                            self.walk_simple_assignment_target(ast, target);
                        }
                    }
                    AssignmentTargetData::ArrayAssignmentTarget(array) => {
                        self.walk_array_pattern(ast, array);
                    }
                    AssignmentTargetData::ObjectAssignmentTarget(object) => {
                        self.walk_object_pattern(ast, object);
                    }
                }
                if let Some(replacement) = self.traverse_expr(ast, right, right_ctx) {
                    assignment.set_right(ast, replacement);
                }
                if self.candidates.dropped_writes.contains(node.node_id()) {
                    return Some(assignment.right(ast));
                }
                if assignment.operator(ast) == AssignmentOperator::Assign {
                    self.compress_self_assignment(ast, assignment);
                }
                None
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                let argument = unary.argument(ast);
                let arg_ctx = match operator {
                    UnaryOperator::LogicalNot => {
                        if self.options.booleans || self.options.conditionals {
                            TRUTHY | NEGATED
                        } else {
                            0
                        }
                    }
                    UnaryOperator::Delete => {
                        self.enter_delete_operand(ast, argument);
                        REFERENCE_POSITION | KEPT_MEMBER
                    }
                    UnaryOperator::Typeof => REFERENCE_POSITION | TYPEOF_MEMBER,
                    _ => 0,
                };
                if let Some(replacement) = self.traverse_expr(ast, argument, arg_ctx) {
                    unary.set_argument(ast, replacement);
                }
                let context = if operator == UnaryOperator::LogicalNot {
                    Context::from_flags(ctx)
                } else {
                    Context::default()
                };
                if let Some(replacement) = self.compress_unary(ast, node, unary, operator, context)
                {
                    return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                }
                if ctx & NAMING_POSITION != 0
                    && (self.options.keep_fn_names || self.options.keep_class_names)
                    && (self.options.collapse_vars || self.options.inline)
                {
                    self.set_node_flag(node.node_id(), NAMING_POSITION);
                }
                None
            }
            ExprData::LogicalExpression(logical) => {
                let (left_ctx, right_ctx) = if ctx & TRUTHY != 0 {
                    let operator = logical.operator(ast);
                    let and_bit = if operator != LogicalOperator::Or {
                        AND_OPERAND
                    } else {
                        0
                    };
                    // The left operand of `??` is used for more than its truthiness.
                    let left = if operator != LogicalOperator::NullishCoalescing {
                        TRUTHY | and_bit
                    } else {
                        and_bit
                    };
                    let right = if ctx & UNUSED != 0 {
                        TRUTHY | UNUSED | and_bit
                    } else {
                        TRUTHY | and_bit
                    };
                    (left, right)
                } else {
                    (0, 0)
                };
                let left = logical.left(ast);
                if let Some(replacement) = self.traverse_expr(ast, left, left_ctx) {
                    logical.set_left(ast, replacement);
                }
                let right = logical.right(ast);
                if let Some(replacement) = self.traverse_expr(ast, right, right_ctx) {
                    logical.set_right(ast, replacement);
                }
                let context = Context::from_flags(ctx);
                if let Some(replacement) = self.compress_logical_expr(
                    ast,
                    node,
                    logical,
                    context,
                    ctx & REFERENCE_POSITION != 0,
                ) {
                    return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                }
                let persist = ctx & (REFERENCE_POSITION | NAMING_POSITION);
                if persist != 0 && (self.options.collapse_vars || self.options.inline) {
                    self.set_node_flag(node.node_id(), persist);
                }
                None
            }
            ExprData::ConditionalExpression(conditional) => {
                if !self.candidates.nullish_rewrites.is_empty()
                    && self
                        .candidates
                        .nullish_rewrites
                        .contains_key(&node.node_id())
                {
                    return self.walk_nullish_conditional_rewrite(ast, node, ctx);
                }
                let test_ctx = if self.options.booleans || self.options.conditionals {
                    TRUTHY
                } else {
                    0
                };
                let branch_ctx = if ctx & UNUSED != 0 {
                    TRUTHY | UNUSED
                } else if ctx & TRUTHY != 0 {
                    TRUTHY
                } else {
                    0
                };
                let test = conditional.test(ast);
                if let Some(replacement) = self.traverse_expr(ast, test, test_ctx) {
                    conditional.set_test(ast, replacement);
                }
                let consequent = conditional.consequent(ast);
                if let Some(replacement) = self.traverse_expr(ast, consequent, branch_ctx) {
                    conditional.set_consequent(ast, replacement);
                }
                let alternate = conditional.alternate(ast);
                if let Some(replacement) = self.traverse_expr(ast, alternate, branch_ctx) {
                    conditional.set_alternate(ast, replacement);
                }
                let context = Context::from_flags(ctx);
                if let Some(replacement) = self.compress_conditional_expr(
                    ast,
                    node,
                    conditional,
                    context,
                    ctx & REFERENCE_POSITION != 0,
                ) {
                    return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                }
                let persist = ctx & (REFERENCE_POSITION | NAMING_POSITION);
                if persist != 0 && (self.options.collapse_vars || self.options.inline) {
                    self.set_node_flag(node.node_id(), persist);
                }
                None
            }
            ExprData::SequenceExpression(sequence) => {
                let items = sequence.expressions(ast);
                let mark = self.options.booleans || self.options.conditionals;
                let non_last_ctx = if mark { TRUTHY | UNUSED } else { 0 };
                let last_ctx = if ctx & UNUSED != 0 {
                    TRUTHY | UNUSED
                } else if ctx & TRUTHY != 0 {
                    TRUTHY
                } else {
                    0
                };
                let count = items.len();
                for (index, slot) in items.iter().enumerate() {
                    let expr = ast.get_node_in_sub_range(slot);
                    let item_ctx = if index + 1 < count {
                        non_last_ctx
                    } else {
                        last_ctx
                    };
                    if let Some(replacement) = self.traverse_expr(ast, expr, item_ctx) {
                        items.replace_slot(ast, slot, replacement);
                    }
                }
                let context = Context::from_flags(ctx);
                if let Some(replacement) =
                    self.compress_sequence_expr(ast, node, context, ctx & REFERENCE_POSITION != 0)
                {
                    return self.keep_unnamed_data(ast, node, data, Some(replacement), ctx);
                }
                if ctx & NAMING_POSITION != 0 && (self.options.collapse_vars || self.options.inline)
                {
                    self.set_node_flag(node.node_id(), NAMING_POSITION);
                }
                None
            }
            ExprData::UpdateExpression(update) => {
                self.walk_simple_assignment_target(ast, update.argument(ast));
                None
            }
            ExprData::ArrayExpression(array) => {
                self.walk_array_expr(ast, array);
                None
            }
            ExprData::ObjectExpression(object) => {
                self.walk_object_expr(ast, object);
                None
            }
            ExprData::Function(function) => {
                self.walk_function(ast, function);
                None
            }
            ExprData::ArrowFunctionExpression(arrow) => {
                self.walk_arrow_function_expr(ast, arrow);
                None
            }
            ExprData::Class(class) => {
                self.walk_class(ast, class);
                None
            }
            ExprData::NewExpression(new) => self.walk_new_expr(ast, node, new, ctx),
            ExprData::TemplateLiteral(template) => {
                self.walk_template_literal_expr(ast, node, template, ctx)
            }
            ExprData::TaggedTemplateExpression(tagged) => {
                self.walk_tagged_template_expr(ast, tagged);
                None
            }
            ExprData::ChainExpression(chain) => {
                if self.options.drop_console
                    && self.candidates.dropped_calls.contains(node.node_id())
                {
                    return Some(undefined(ast, node.span(ast)));
                }
                let expr = chain.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                    chain.set_expression(ast, replacement);
                }
                None
            }
            ExprData::AwaitExpression(await_expr) => {
                let arg = await_expr.argument(ast);
                if let Some(replacement) = self.traverse_expr(ast, arg, 0) {
                    await_expr.set_argument(ast, replacement);
                }
                None
            }
            ExprData::YieldExpression(yield_expr) => {
                if let Some(arg) = yield_expr.argument(ast)
                    && let Some(replacement) = self.traverse_expr(ast, arg, 0)
                {
                    yield_expr.set_argument(ast, Some(replacement));
                }
                None
            }
            ExprData::ImportExpression(import_expr) => {
                let source = import_expr.source(ast);
                if let Some(replacement) = self.traverse_expr(ast, source, 0) {
                    import_expr.set_source(ast, replacement);
                }
                if let Some(options) = import_expr.options(ast)
                    && let Some(replacement) = self.traverse_expr(ast, options, 0)
                {
                    import_expr.set_options(ast, Some(replacement));
                }
                None
            }
            ExprData::TsAsExpression(_)
            | ExprData::TsSatisfiesExpression(_)
            | ExprData::TsTypeAssertion(_)
            | ExprData::TsNonNullExpression(_)
            | ExprData::TsInstantiationExpression(_)
            | ExprData::JsxElement(_)
            | ExprData::JsxFragment(_) => {
                self.walk_exotic_expr(ast, data);
                None
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_moved_function_use(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ident: IdentifierReference,
        id: NodeId,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        // The moved function is visited here, where it now is; its
        // declaration is removed without a visit.
        if let Some(function) = self.candidates.moved.uses.get(&id).copied() {
            if let ExprData::Function(function) = ast.expr_data(function)
                && function.function_type(ast) == FunctionType::FunctionDeclaration
            {
                function.set_function_type(ast, FunctionType::FunctionExpression);
                // The name of a function expression is visible only inside
                // it and through `name`.
                if !self.options.keep_fn_names {
                    function.set_id(ast, None);
                }
            }
            let result = self.traverse_expr(ast, function, 0).unwrap_or(function);
            // A moved value takes the position of its read.
            return self.keep_unnamed_data(
                ast,
                node,
                ExprData::IdentifierReference(ident),
                Some(result),
                ctx,
            );
        }
        if self.candidates.replaced.contains(id)
            && let Some(replacement) = self.global(ast, node)
        {
            return self.keep_unnamed_data(
                ast,
                node,
                ExprData::IdentifierReference(ident),
                Some(replacement),
                ctx,
            );
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn walk_nullish_conditional_rewrite(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let rewrite = self
            .candidates
            .nullish_rewrites
            .remove(&node.node_id())
            .unwrap();
        let replacement = rewrite.apply(ast, node.span(ast));
        let replacement = if ctx & REFERENCE_POSITION != 0 {
            Self::kept_branch(ast, node, replacement, true)
        } else {
            replacement
        };
        let next_ctx = ctx & !(KEPT_MEMBER | TYPEOF_MEMBER);
        Some(
            self.traverse_expr(ast, replacement, next_ctx)
                .unwrap_or(replacement),
        )
    }

    #[inline(never)]
    fn inline_wrapper_call_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        body: reduce::WrapperBody,
        ctx: booleans::Flags,
    ) -> Expr {
        let context = Context::from_flags(ctx);
        let value = self.inline_wrapper_call(ast, call, body);
        let span = node.span(ast);
        value.set_span(ast, span);
        let value = self.compress_moved(ast, value, context.flags());
        Self::kept_branch(ast, node, value, ctx & REFERENCE_POSITION != 0)
    }

    #[inline(never)]
    fn exit_iife_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let replacement = if self.options.inline {
            let context = Context::from_flags(ctx);
            self.compress_call(ast, node, call, context, ctx & REFERENCE_POSITION != 0)
        } else {
            None
        };
        if replacement.is_none() && self.options.arrows && self.options.target >= 2015 {
            self.iife_to_arrow(ast, call);
        }
        replacement
    }

    #[inline(never)]
    fn exit_nested_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        callee: Expr,
        callee_inner: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        if self.options.pristine_globals && !call.optional(ast) {
            self.unwrap_object_call(ast, call, callee, callee_inner);
        }
        let replacement = if self.options.inline {
            let context = Context::from_flags(ctx);
            self.compress_call(ast, node, call, context, ctx & REFERENCE_POSITION != 0)
        } else {
            None
        };
        if replacement.is_none() && self.options.arrows && self.options.target >= 2015 {
            self.iife_to_arrow(ast, call);
        }
        replacement
    }

    #[inline(never)]
    fn walk_array_expr(&mut self, ast: &mut Ast<'_>, array: ArrayExpression) {
        let elements = array.elements(ast);
        let flatten_spreads = self.options.evaluate
            && self.options.pristine_globals
            && !self.candidates.array_prototype_used;
        let mut has_flattenable = false;
        for slot in elements.iter() {
            let Some(arg) = ast.get_node_in_sub_range(slot) else {
                continue;
            };
            match ast.argument_data(arg) {
                ArgumentData::Expr(expr) => {
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        elements.replace_slot(ast, slot, Some(Argument::Expr(replacement)));
                    }
                }
                ArgumentData::SpreadElement(spread) => {
                    let expr = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_argument(ast, replacement);
                    }
                    if flatten_spreads && is_dense_array_literal(ast, spread.argument(ast)) {
                        has_flattenable = true;
                    }
                }
            }
        }
        if has_flattenable {
            let mut flat = Vec::with_capacity(elements.len());
            for slot in elements.iter() {
                let Some(arg) = ast.get_node_in_sub_range(slot) else {
                    flat.push(None);
                    continue;
                };
                if let ArgumentData::SpreadElement(spread) = ast.argument_data(arg)
                    && let ExprData::ArrayExpression(inner) =
                        ast.expr_data(skip_parentheses(ast, spread.argument(ast)))
                    && is_dense_array(ast, inner)
                {
                    for el_slot in inner.elements(ast).iter() {
                        flat.push(ast.get_node_in_sub_range(el_slot));
                    }
                } else {
                    flat.push(Some(arg));
                }
            }
            let range = ast.add_sub_range(flat);
            array.set_elements(ast, range);
        }
    }

    #[inline(never)]
    fn walk_object_expr(&mut self, ast: &mut Ast<'_>, object: ObjectExpression) {
        let mut has_flattenable = false;
        for slot in object.properties(ast).iter() {
            match ast.object_property_kind_data(ast.get_node_in_sub_range(slot)) {
                ObjectPropertyKindData::ObjectProperty(prop) => {
                    let value = prop.value(ast);
                    if prop.computed(ast) {
                        let key = prop.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            prop.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    if let Some(replacement) = self.traverse_expr(ast, value, NAMING_POSITION) {
                        prop.set_value(ast, replacement);
                    }
                    // The value may have been replaced or renamed.
                    self.rename_property(ast, prop.key(ast));
                    // Without `keep_fargs`, the unused parameters of an arrow function
                    // are removed, but not those of a method. Run before uncomputing so
                    // `{ ["__proto__"]() { return 1 } }` still becomes `["__proto__"]:()=>1`.
                    if self.options.arrows && self.options.keep_fargs && self.options.target >= 2015
                    {
                        method_to_arrow(ast, prop, self.options.target);
                    }
                    if self.options.properties {
                        properties::object_property(ast, prop);
                    }
                    update_shorthand(ast, prop, self.options.target >= 2015);
                }
                ObjectPropertyKindData::SpreadElement(spread) => {
                    let expr = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_argument(ast, replacement);
                    }
                    if self.options.evaluate
                        && is_flattenable_object_spread(ast, spread.argument(ast))
                    {
                        has_flattenable = true;
                    }
                }
            }
        }
        if has_flattenable {
            let props = object.properties(ast);
            let mut flat = Vec::with_capacity(props.len());
            for slot in props.iter() {
                let kind = ast.get_node_in_sub_range(slot);
                if let ObjectPropertyKindData::SpreadElement(spread) =
                    ast.object_property_kind_data(kind)
                {
                    let arg = skip_parentheses(ast, spread.argument(ast));
                    if is_noop_object_spread(ast, arg) {
                        continue;
                    }
                    if let ExprData::ObjectExpression(inner) = ast.expr_data(arg)
                        && is_flattenable_object(ast, inner)
                    {
                        for inner_slot in inner.properties(ast).iter() {
                            flat.push(ast.get_node_in_sub_range(inner_slot));
                        }
                        continue;
                    }
                }
                flat.push(kind);
            }
            let range = ast.add_sub_range(flat);
            object.set_properties(ast, range);
        }
    }

    #[inline(never)]
    fn walk_arrow_function_expr(&mut self, ast: &mut Ast<'_>, arrow: ArrowFunctionExpression) {
        if !self.candidates.parameters.is_empty()
            && let Some(&kept) = self.candidates.parameters.get(&arrow.node_id())
        {
            parameters::trim(ast, arrow.params(ast), kept);
        }
        let hoisted_start = self.enter_function_scope(true);
        let prev_function_flags = self.function_flags;
        self.function_flags = if arrow.r#async(ast) {
            FUNCTION_CAN_SUSPEND
        } else {
            0
        };
        self.walk_formal_parameters(ast, arrow.params(ast));
        match ast.arrow_function_body_data(arrow.body(ast)) {
            ArrowFunctionBodyData::FunctionBody(body) => {
                self.walk_function_body(ast, body);
            }
            ArrowFunctionBodyData::Expr(expr) => {
                if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                    arrow.set_body(ast, ArrowFunctionBody::Expr(replacement));
                }
            }
        }
        if self.options.arrows {
            concise_arrow_body(ast, arrow);
        }
        self.exit_function_scope(hoisted_start);
        self.function_flags = prev_function_flags;
    }

    #[inline(never)]
    fn walk_new_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        new: NewExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let callee = new.callee(ast);
        if let Some(replacement) = self.traverse_expr(ast, callee, 0) {
            new.set_callee(ast, replacement);
        }
        let arguments = new.arguments(ast);
        if !arguments.is_empty()
            && let Some(flat) = self.walk_arguments(ast, arguments)
        {
            new.set_arguments(ast, flat);
        }
        if self.options.pristine_globals
            && let Some(replacement) = self.compress_new(ast, node, new)
        {
            return self.keep_unnamed_data(
                ast,
                node,
                ExprData::NewExpression(new),
                Some(replacement),
                ctx,
            );
        }
        None
    }

    #[inline(never)]
    fn walk_template_literal_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        template: TemplateLiteral,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let expressions = template.expressions(ast);
        if !expressions.is_empty() {
            self.walk_expr_list(ast, expressions);
        }
        if self.options.evaluate
            && let Some(replacement) = self.compress_template(ast, node, template)
        {
            return self.keep_unnamed_data(
                ast,
                node,
                ExprData::TemplateLiteral(template),
                Some(replacement),
                ctx,
            );
        }
        None
    }

    #[inline(never)]
    fn walk_tagged_template_expr(&mut self, ast: &mut Ast<'_>, tagged: TaggedTemplateExpression) {
        let tag = tagged.tag(ast);
        if let Some(replacement) = self.traverse_expr(ast, tag, REFERENCE_POSITION | KEPT_MEMBER) {
            tagged.set_tag(ast, replacement);
        }
        self.walk_expr_list(ast, tagged.quasi(ast).expressions(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_exotic_expr(&mut self, ast: &mut Ast<'_>, data: ExprData) {
        match data {
            ExprData::TsAsExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsSatisfiesExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsTypeAssertion(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsNonNullExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsInstantiationExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::JsxElement(el) => self.walk_jsx_element(ast, el),
            ExprData::JsxFragment(frag) => self.walk_jsx_fragment(ast, frag),
            _ => {}
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_jsx_element(&mut self, ast: &mut Ast<'_>, el: JsxElement) {
        for slot in el.opening_element(ast).attributes(ast).iter() {
            match ast.jsx_attribute_item_data(ast.get_node_in_sub_range(slot)) {
                JsxAttributeItemData::JsxAttribute(attr) => {
                    if let Some(value) = attr.value(ast) {
                        match ast.jsx_attribute_value_data(value) {
                            JsxAttributeValueData::JsxExpressionContainer(container) => {
                                if let JsxExpressionData::Expr(expr) =
                                    ast.jsx_expression_data(container.expression(ast))
                                    && let Some(replacement) = self.traverse_expr(ast, expr, 0)
                                {
                                    container.set_expression(ast, JsxExpression::Expr(replacement));
                                }
                            }
                            JsxAttributeValueData::JsxElement(nested) => {
                                self.walk_jsx_element(ast, nested);
                            }
                            JsxAttributeValueData::JsxFragment(nested) => {
                                self.walk_jsx_fragment(ast, nested);
                            }
                            JsxAttributeValueData::StringLiteral(_) => {}
                        }
                    }
                }
                JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                    let arg = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, arg, 0) {
                        spread.set_argument(ast, replacement);
                    }
                }
            }
        }
        self.walk_jsx_children(ast, el.children(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_jsx_fragment(&mut self, ast: &mut Ast<'_>, frag: JsxFragment) {
        self.walk_jsx_children(ast, frag.children(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_jsx_children(&mut self, ast: &mut Ast<'_>, children: SubRange<JsxChild>) {
        for slot in children.iter() {
            match ast.jsx_child_data(ast.get_node_in_sub_range(slot)) {
                JsxChildData::JsxExpressionContainer(container) => {
                    if let JsxExpressionData::Expr(expr) =
                        ast.jsx_expression_data(container.expression(ast))
                        && let Some(replacement) = self.traverse_expr(ast, expr, 0)
                    {
                        container.set_expression(ast, JsxExpression::Expr(replacement));
                    }
                }
                JsxChildData::JsxSpreadChild(spread) => {
                    let expr = spread.expression(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_expression(ast, replacement);
                    }
                }
                JsxChildData::JsxElement(nested) => self.walk_jsx_element(ast, nested),
                JsxChildData::JsxFragment(nested) => self.walk_jsx_fragment(ast, nested),
                JsxChildData::JsxText(_) => {}
            }
        }
    }
}

impl Compressor {
    /// Rewrites a comparison whose operands are final in place.
    fn compress_binary(&mut self, ast: &mut Ast<'_>, node: BinaryExpression) {
        self.compress_binary_with_op(ast, node, node.operator(ast));
    }

    /// Rewrites `x = x <op> y` as `x <op>= y` for local bindings, and
    /// `x = x || y` / `x = x && y` / `x = x ?? y` as `x ||= y` / `x &&= y` /
    /// `x ??= y` for writable local bindings at ES2021+.
    fn compress_self_assignment(
        &self,
        ast: &mut Ast<'_>,
        assignment: swc_next_ecma_ast::AssignmentExpression,
    ) {
        let AssignmentTargetData::SimpleAssignmentTarget(target) =
            ast.assignment_target_data(assignment.left(ast))
        else {
            return;
        };
        let SimpleAssignmentTargetData::IdentifierReference(lhs) =
            ast.simple_assignment_target_data(target)
        else {
            return;
        };
        let right = skip_parentheses(ast, assignment.right(ast));
        match ast.expr_data(right) {
            ExprData::BinaryExpression(binary) if self.options.evaluate => {
                let op = match binary.operator(ast) {
                    BinaryOperator::Add => AssignmentOperator::AddAssign,
                    BinaryOperator::Subtract => AssignmentOperator::SubtractAssign,
                    BinaryOperator::Multiply => AssignmentOperator::MultiplyAssign,
                    BinaryOperator::Divide => AssignmentOperator::DivideAssign,
                    BinaryOperator::Modulo => AssignmentOperator::ModuloAssign,
                    BinaryOperator::Exponent if self.options.target >= 2016 => {
                        AssignmentOperator::ExponentAssign
                    }
                    BinaryOperator::LeftShift => AssignmentOperator::LeftShiftAssign,
                    BinaryOperator::RightShift => AssignmentOperator::RightShiftAssign,
                    BinaryOperator::UnsignedRightShift => {
                        AssignmentOperator::UnsignedRightShiftAssign
                    }
                    BinaryOperator::BitwiseOr => AssignmentOperator::BitwiseOrAssign,
                    BinaryOperator::BitwiseXor => AssignmentOperator::BitwiseXorAssign,
                    BinaryOperator::BitwiseAnd => AssignmentOperator::BitwiseAndAssign,
                    _ => return,
                };
                let rhs_left = skip_parentheses(ast, binary.left(ast));
                if !booleans::same_read(
                    ast,
                    &self.candidates.local_references,
                    Expr::IdentifierReference(lhs),
                    rhs_left,
                ) {
                    return;
                }
                assignment.set_operator(ast, op);
                assignment.set_right(ast, binary.right(ast));
                self.removed_reads.borrow_mut().push(rhs_left.node_id());
            }
            ExprData::LogicalExpression(logical)
                if self.options.conditionals && self.options.target >= 2021 =>
            {
                let rhs_left = skip_parentheses(ast, logical.left(ast));
                let bindings = &self.candidates.stable_bindings;
                let Some(&symbol) = bindings.get(&lhs.node_id()) else {
                    return;
                };
                if bindings.get(&rhs_left.node_id()) != Some(&symbol)
                    || !self.candidates.writable_bindings.contains(symbol)
                {
                    return;
                }
                let rhs_right = logical.right(ast);
                // `x = x || function(){}` leaves `.name === ""`, whereas
                // `x ||= function(){}` infers `.name === "x"`.
                if crate::mangle::takes_name(ast, rhs_right, true, true) {
                    return;
                }
                let op = match logical.operator(ast) {
                    LogicalOperator::And => AssignmentOperator::LogicalAndAssign,
                    LogicalOperator::Or => AssignmentOperator::LogicalOrAssign,
                    LogicalOperator::NullishCoalescing => AssignmentOperator::NullishAssign,
                };
                assignment.set_operator(ast, op);
                assignment.set_right(ast, rhs_right);
                self.removed_reads.borrow_mut().push(rhs_left.node_id());
            }
            _ => {}
        }
    }

    fn compress_binary_with_op(
        &mut self,
        ast: &mut Ast<'_>,
        node: BinaryExpression,
        operator: BinaryOperator,
    ) -> bool {
        let is_possible_typeof = |expr: Expr| {
            matches!(
                ast.node_kind(expr.node_id()),
                NodeKind::UnaryExpression | NodeKind::ParenthesizedExpression
            )
        };
        match operator {
            BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual => {
                let left_possible_typeof = is_possible_typeof(node.left(ast));
                if self.options.typeofs
                    && (left_possible_typeof || is_possible_typeof(node.right(ast)))
                    && self.compress_typeof_undefined(ast, node)
                {
                    return true;
                }
                if self.options.comparisons {
                    let loosened = self.loosen_equality(ast, node);
                    let ordered = left_possible_typeof && comparisons::order_operands(ast, node);
                    return loosened || ordered;
                }
                false
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => {
                let left_possible_typeof = is_possible_typeof(node.left(ast));
                if self.options.typeofs
                    && (left_possible_typeof || is_possible_typeof(node.right(ast)))
                    && self.compress_typeof_undefined(ast, node)
                {
                    return true;
                }
                if self.options.comparisons && left_possible_typeof {
                    return comparisons::order_operands(ast, node);
                }
                false
            }
            BinaryOperator::LessThan | BinaryOperator::GreaterThan
                if self.options.typeofs
                    && (is_possible_typeof(node.left(ast))
                        || is_possible_typeof(node.right(ast))) =>
            {
                self.compress_typeof_undefined(ast, node)
            }
            _ => false,
        }
    }

    /// Compresses the statement list of a function body, and joins the
    /// returns that end it.
    fn compress_function_statements(&mut self, ast: &mut Ast<'_>, node: FunctionBody) {
        if let Some(body) = self.compress_statements(ast, node.body(ast), self.options.hoist_funs) {
            node.set_body(ast, body);
        }
        if self.options.if_return
            && let Some(body) = self.join_tail_returns(ast, node.body(ast))
        {
            node.set_body(ast, body);
        }
        if self.options.if_return
            && !self.async_generator()
            && let Some(body) = conditionals::conditional_tail(ast, node.body(ast))
        {
            node.set_body(ast, body);
        }
    }

    fn compress_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        // A call that `collapse_vars` gives a function is compressed again
        // here too. The reference position mark of a call that stays is
        // kept: substituting an outer call's argument can make the call
        // inlinable when its ancestors are compressed again.
        let value = if !self.candidates.wrapper_calls.is_empty()
            && let Some(&body) = self.candidates.wrapper_calls.get(&call.node_id())
        {
            self.inline_wrapper_call(ast, call, body)
        } else {
            self.inline_call(ast, call, context.flags() & UNUSED != 0)?
        };
        // The value takes the place of the call, also for
        // `collapse_vars`, which finds the reads that follow a value by
        // their spans.
        let span = node.span(ast);
        value.set_span(ast, span);
        // The value takes the context of the call, such as a test where
        // only its truthiness is used. In a reference position, a
        // reference becomes `(0, a.b)`.
        let value = self.compress_moved(ast, value, context.flags());
        Some(Self::kept_branch(ast, node, value, reference_position))
    }

    /// Replaces a direct call to a trivial multi-call local wrapper function
    /// with its returned argument (preserving leading argument side effects)
    /// or compile-time constant (`#1328`).
    fn inline_wrapper_call(
        &mut self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        body: reduce::WrapperBody,
    ) -> Expr {
        let span = call.span(ast);
        let arguments = call.arguments(ast);
        let mut kept_effects = Vec::new();
        let value = match body {
            reduce::WrapperBody::Param {
                index,
                keep_trailing,
            } => {
                let arg_count = arguments.len();
                let returned = if index < arg_count {
                    match ast.argument_data(arguments.get_node(ast, index).unwrap()) {
                        ArgumentData::Expr(expr) => expr,
                        ArgumentData::SpreadElement(_) => unreachable!(),
                    }
                } else {
                    undefined(ast, span)
                };
                for i in 0..index.min(arg_count) {
                    if let ArgumentData::Expr(arg) =
                        ast.argument_data(arguments.get_node(ast, i).unwrap())
                    {
                        if self.options.side_effects {
                            if let Some(effect) = self.drop_value(ast, arg) {
                                kept_effects.push(effect);
                            }
                        } else if may_have_side_effects(ast, arg) {
                            kept_effects.push(arg);
                        }
                    }
                }
                if keep_trailing && index + 1 < arg_count {
                    for i in (index + 1)..arg_count {
                        if let ArgumentData::Expr(arg) =
                            ast.argument_data(arguments.get_node(ast, i).unwrap())
                        {
                            if self.options.side_effects {
                                if let Some(effect) = self.drop_value(ast, arg) {
                                    kept_effects.push(effect);
                                }
                            } else if may_have_side_effects(ast, arg) {
                                kept_effects.push(arg);
                            }
                        }
                    }
                }
                returned
            }
            reduce::WrapperBody::Constant(constant) => {
                for id in arguments.iter() {
                    if let ArgumentData::Expr(arg) =
                        ast.argument_data(ast.get_node_in_sub_range(id))
                    {
                        if self.options.side_effects {
                            if let Some(effect) = self.drop_value(ast, arg) {
                                kept_effects.push(effect);
                            }
                        } else if may_have_side_effects(ast, arg) {
                            kept_effects.push(arg);
                        }
                    }
                }
                let value = constant.value(ast);
                self.value_expr(ast, span, value)
                    .unwrap_or_else(|| undefined(ast, span))
            }
        };
        if kept_effects.is_empty() {
            value
        } else {
            kept_effects.push(value);
            statements::sequence(ast, &kept_effects)
        }
    }

    /// Shortens a non-escaping immediately invoked function expression to arrow
    /// syntax when its body does not depend on `this`, `arguments`, `super`,
    /// `new.target`, direct `eval`, `await`/`yield` names, or duplicate
    /// parameter names (`#1349`).
    fn iife_to_arrow(&mut self, ast: &mut Ast<'_>, call: CallExpression) {
        let callee = skip_parentheses(ast, call.callee(ast));
        let ExprData::Function(function) = ast.expr_data(callee) else {
            return;
        };
        if function.id(ast).is_some()
            || function.generator(ast)
            || (function.r#async(ast) && self.options.target < 2017)
        {
            return;
        }
        let params = function.params(ast);
        if has_duplicate_params(ast, params) {
            return;
        }
        let mut finder = ArrowContext {
            ast,
            root: function.node_id(),
            converted_arrows: &self.converted_arrows,
            found: false,
        };
        function.visit_with(&mut finder);
        if finder.found {
            return;
        }
        let span = function.span(ast);
        let r#async = function.r#async(ast);
        let body = function.body(ast);
        let arrow = ast.arrow_function_expression(
            span,
            false,
            r#async,
            None,
            params,
            None,
            ArrowFunctionBody::FunctionBody(body),
        );
        concise_arrow_body(ast, arrow);
        self.converted_arrows.insert(arrow.node_id());
        call.set_callee(ast, Expr::ArrowFunctionExpression(arrow));
    }

    fn compress_unary(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
        operator: UnaryOperator,
        context: Context,
    ) -> Option<Expr> {
        match operator {
            // Deleting a declared binding does nothing and returns false.
            UnaryOperator::Delete => {
                if self
                    .deleted_reads
                    .remove(skip_parentheses(ast, unary.argument(ast)).node_id())
                {
                    let span = node.span(ast);
                    return self.value_expr(ast, span, Value::Boolean(false));
                }
                if self.options.evaluate {
                    self.fold_unary(ast, node, unary, operator)
                } else {
                    None
                }
            }
            UnaryOperator::Void => {
                if self.options.side_effects
                    && let Some(replacement) = self.drop_void_operand(ast, node, unary)
                {
                    return Some(replacement);
                }
                if self.options.evaluate {
                    self.fold_unary(ast, node, unary, operator)
                } else {
                    None
                }
            }
            UnaryOperator::LogicalNot => {
                if self.options.booleans
                    && let Some(replacement) = self.compress_not(ast, node, unary, context)
                {
                    return Some(replacement);
                }
                if self.options.comparisons
                    && let ExprData::BinaryExpression(binary) =
                        ast.expr_data(skip_parentheses(ast, unary.argument(ast)))
                    && let Some(negated) = comparisons::negated_comparison(ast, binary)
                {
                    binary.set_operator(ast, negated);
                    return Some(unary.argument(ast));
                }
                if self.options.evaluate {
                    self.fold_unary(ast, node, unary, operator)
                } else {
                    None
                }
            }
            _ => {
                if self.options.evaluate {
                    self.fold_unary(ast, node, unary, operator)
                } else {
                    None
                }
            }
        }
    }

    fn compress_sequence_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        if !(self.options.side_effects || self.options.collapse_vars) {
            return None;
        }
        // A sequence that keeps a reference from being called or
        // deleted as one keeps its items.
        let trimmed = if self.options.side_effects {
            self.trim_sequence(ast, node, reference_position)
        } else {
            None
        };
        if reference_position || !self.options.collapse_vars {
            trimmed
        } else {
            self.collapse_sequence(ast, trimmed.unwrap_or(node), context)
                .or(trimmed)
        }
    }

    fn compress_conditional_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        conditional: ConditionalExpression,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        let removed = if self.options.dead_code {
            self.conditional(ast, node, conditional, reference_position)
        } else {
            None
        };
        removed.or_else(|| {
            self.options
                .conditionals
                .then(|| {
                    self.compress_conditional(ast, node, conditional, context, reference_position)
                })
                .flatten()
        })
    }

    fn compress_logical_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        logical: LogicalExpression,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        if self.options.dead_code
            && let Some(removed) = self.logical(ast, node, logical, reference_position)
        {
            return Some(removed);
        }
        let operator = logical.operator(ast);
        let mut right = skip_parentheses(ast, logical.right(ast));
        let mut right_data = ast.expr_data(right);
        if let ExprData::LogicalExpression(right_logical) = right_data
            && (self.options.booleans || self.options.conditionals)
            && right_logical.operator(ast) == operator
        {
            flatten_logical_right(ast, logical);
            right = skip_parentheses(ast, logical.right(ast));
            right_data = ast.expr_data(right);
        }
        match right_data {
            ExprData::AssignmentExpression(_)
                if self.options.conditionals && self.options.target >= 2021 =>
            {
                if let Some(expr) = self.logical_assignment(ast, logical) {
                    return Some(expr);
                }
            }
            ExprData::IdentifierReference(_)
                if self.options.booleans || self.options.conditionals =>
            {
                if let Some(expr) =
                    self.compress_duplicate_logical(ast, node, logical, right, reference_position)
                {
                    return Some(expr);
                }
            }
            ExprData::BinaryExpression(right_binary)
                if self.options.comparisons && operator != LogicalOperator::NullishCoalescing =>
            {
                if let Some(expr) =
                    self.compress_nullish_check(ast, logical, operator, right_binary)
                {
                    return Some(expr);
                }
                self.compress_typeof_null(ast, logical, operator, right_binary, context);
            }
            _ => {}
        }
        if self.options.booleans && context.unused && operator != LogicalOperator::NullishCoalescing
        {
            return booleans::flip_unused_logical(ast, node, logical);
        }
        None
    }

    fn compress_template(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        template: TemplateLiteral,
    ) -> Option<Expr> {
        let span = node.span(ast);
        if template.expressions(ast).is_empty() {
            let quasi = ast.get_node_in_sub_range(template.quasis(ast).iter().next()?);
            if quasi.is_cooked_undefined(ast) {
                return None;
            }
            let cooked = ast.get_wtf8(quasi.cooked(ast));
            let raw = ast.get_utf8(quasi.raw(ast));
            if !raw.is_empty() && raw.len() <= cooked.len() {
                return None;
            }
            if quoted_length(cooked) < 2 + template_quasi_length(cooked) {
                let owned = cooked.to_owned();
                let value = ast.add_wtf8(&owned);
                let raw = ast.empty_utf8();
                return Some(Expr::StringLiteral(ast.string_literal(span, value, raw)));
            }
            return None;
        }
        if let Some((value, length)) = Value::template(
            ast,
            template,
            |expr| Value::of(ast, expr),
            |value| substitution_length(value, self.options.booleans),
        ) && let Value::String(text) = value
            && quoted_length(text) <= length
        {
            return self.value_expr(ast, span, value);
        }
        if let Some(folded) = self.fold_partial_template(ast, span, template) {
            return Some(folded);
        }
        unwrap_single_string_template(ast, template)
    }

    /// Simplifies duplicate local reads in `x && x`, `x || x`, `x ?? x`, and
    /// left-associated chains such as `a && x && x` -> `a && x`.
    fn compress_duplicate_logical(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        logical: LogicalExpression,
        right: Expr,
        reference_position: bool,
    ) -> Option<Expr> {
        if !self.candidates.local_references.contains(right.node_id()) {
            return None;
        }
        let left = logical.left(ast);
        let left_inner = skip_parentheses(ast, left);
        if booleans::same_read(ast, &self.candidates.local_references, left_inner, right)
            && !self
                .candidates
                .two_use_functions
                .contains(left_inner.node_id())
        {
            self.removed_reads.borrow_mut().push(right.node_id());
            return Some(Self::kept_branch(ast, node, left, reference_position));
        }
        if let ExprData::LogicalExpression(prev) = ast.expr_data(left_inner)
            && prev.operator(ast) == logical.operator(ast)
        {
            let prev_right = skip_parentheses(ast, prev.right(ast));
            if booleans::same_read(ast, &self.candidates.local_references, prev_right, right)
                && !self
                    .candidates
                    .two_use_functions
                    .contains(prev_right.node_id())
            {
                self.removed_reads.borrow_mut().push(right.node_id());
                return Some(left);
            }
        }
        None
    }

    /// Folds reads of known array literal elements (`[a(), b()][1]` ->
    /// `(a(), b())`) and known object literal data properties
    /// (`{ x: 1, y: 2 }.y` -> `2`).
    fn fold_member(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        member: MemberExpression,
        flags: booleans::Flags,
    ) -> Option<Expr> {
        if flags & KEPT_MEMBER != 0 {
            return None;
        }
        let object = skip_parentheses(ast, member.object(ast));
        let naming_position = flags & NAMING_POSITION != 0;
        let folded = match ast.expr_data(object) {
            ExprData::ArrayExpression(array) => {
                self.fold_array_member(ast, member, array, naming_position)?
            }
            ExprData::ObjectExpression(object) => {
                self.fold_object_member(ast, member, object, naming_position)?
            }
            _ => return None,
        };
        let (mut result, built_sequence) = folded;
        let context = Context::from_flags(flags);
        if context.flags() != 0 {
            result = self.compress_moved(ast, result, context.flags());
        } else if built_sequence && self.options.collapse_vars {
            result = self
                .collapse_sequence(ast, result, context)
                .unwrap_or(result);
        }
        if flags & TYPEOF_MEMBER != 0 {
            let inner = skip_parentheses(ast, result);
            if matches!(ast.expr_data(inner), ExprData::IdentifierReference(_))
                && !self.candidates.pure_reads.contains(inner.node_id())
            {
                result = unbound_value(ast, node.span(ast), result);
            }
        }
        Some(result)
    }

    fn fold_array_member(
        &self,
        ast: &mut Ast<'_>,
        member: MemberExpression,
        array: ArrayExpression,
        naming_position: bool,
    ) -> Option<(Expr, bool)> {
        if !member.computed(ast) {
            return None;
        }
        let elements = array.elements(ast);
        let target = array_index(ast, member.property(ast), elements.len())?;
        let mut before = Vec::new();
        let mut selected = None;
        let mut after = Vec::new();
        for (index, id) in elements.iter().enumerate() {
            let Some(element) = ast.get_node_in_sub_range(id) else {
                if index == target {
                    return None;
                }
                continue;
            };
            let ArgumentData::Expr(expr) = ast.argument_data(element) else {
                return None;
            };
            if index < target {
                before.push(expr);
            } else if index == target {
                selected = Some(expr);
            } else {
                after.push(expr);
            }
        }
        self.finish_literal_member(ast, before, selected?, after, naming_position)
    }

    fn fold_object_member(
        &self,
        ast: &mut Ast<'_>,
        member: MemberExpression,
        object: ObjectExpression,
        naming_position: bool,
    ) -> Option<(Expr, bool)> {
        let target = member_property_key(ast, member)?;
        if target.as_bytes() == b"__proto__" {
            return None;
        }
        let properties = object.properties(ast);
        let mut entries = Vec::with_capacity(properties.len());
        let mut winner = None;
        for id in properties.iter() {
            let ObjectPropertyKindData::ObjectProperty(property) =
                ast.object_property_kind_data(ast.get_node_in_sub_range(id))
            else {
                return None;
            };
            let key = object_property_key(ast, property)?;
            if key.as_bytes() == b"__proto__" {
                return None;
            }
            let index = entries.len();
            if key.as_bytes() == target.as_bytes() {
                winner = Some(index);
            }
            entries.push(property);
        }
        let winner_index = winner?;
        let winner = entries[winner_index];
        if winner.kind(ast) != PropertyKind::Init || winner.method(ast) {
            return None;
        }
        let selected = winner.value(ast);
        if crate::mangle::takes_name(
            ast,
            selected,
            self.options.keep_fn_names,
            self.options.keep_class_names,
        ) {
            return None;
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        for (index, property) in entries.into_iter().enumerate() {
            if index == winner_index
                || property.kind(ast) != PropertyKind::Init
                || property.method(ast)
            {
                continue;
            }
            let value = property.value(ast);
            if self.keeps_discarded_named_value(ast, value) {
                return None;
            }
            if index < winner_index {
                before.push(value);
            } else {
                after.push(value);
            }
        }
        self.finish_literal_member(ast, before, selected, after, naming_position)
    }

    fn finish_literal_member(
        &self,
        ast: &mut Ast<'_>,
        before: Vec<Expr>,
        mut selected: Expr,
        after: Vec<Expr>,
        naming_position: bool,
    ) -> Option<(Expr, bool)> {
        let selected_constant = Value::of(ast, selected).is_some();
        let mut after_effects = Vec::new();
        for expr in after {
            self.collect_discarded_effects(ast, expr, &mut after_effects);
            if !after_effects.is_empty() && !selected_constant {
                return None;
            }
        }
        let mut effects = Vec::new();
        for expr in before {
            self.collect_discarded_effects(ast, expr, &mut effects);
        }
        effects.extend(after_effects);
        let inner = skip_parentheses(ast, selected);
        if self.unnamed.contains(inner.node_id())
            && (!effects.is_empty() || !naming_position)
            && let ExprData::SequenceExpression(sequence) = ast.expr_data(inner)
            && let Some(id) = sequence.expressions(ast).iter().next_back()
        {
            selected = ast.get_node_in_sub_range(id);
        }
        if effects.is_empty() {
            Some((selected, false))
        } else {
            statements::push_expressions(ast, skip_parentheses(ast, selected), &mut effects);
            Some((statements::sequence(ast, &effects), true))
        }
    }

    fn collect_discarded_effects(&self, ast: &mut Ast<'_>, expr: Expr, effects: &mut Vec<Expr>) {
        if self.options.side_effects {
            self.collect_effects(ast, expr, effects);
        } else if Value::of(ast, expr).is_none() {
            effects.push(expr);
        }
    }

    /// Compresses an expression whose children are final, and whose value
    /// is used as `context` says. Returns the expression that replaces it,
    /// if any.
    fn compress_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        context: Context,
        flags: booleans::Flags,
    ) -> Option<Expr> {
        let reference_position = flags & REFERENCE_POSITION != 0;
        match ast.expr_data(node) {
            ExprData::CallExpression(call) => {
                let replacement = if self.options.pristine_globals
                    && let Some(replacement) = self.compress_builtin_call(ast, node, call, context)
                {
                    Some(replacement)
                } else if self.options.inline {
                    self.compress_call(ast, node, call, context, reference_position)
                } else {
                    None
                };
                if replacement.is_none() && self.options.arrows && self.options.target >= 2015 {
                    self.iife_to_arrow(ast, call);
                }
                replacement
                    .or_else(|| self.compress_math_call(ast, node, call))
                    .or_else(|| self.compress_string_call(ast, node, call))
                    .or_else(|| self.compress_array_join(ast, node, call))
            }
            ExprData::IdentifierReference(_) => self.global(ast, node),
            ExprData::MemberExpression(member) => {
                if let Some(replacement) = self.global(ast, node) {
                    Some(replacement)
                } else if self.options.evaluate && !member.optional(ast) {
                    self.fold_member(ast, node, member, flags)
                        .or_else(|| self.fold_string_member(ast, node, member))
                } else {
                    None
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                self.compress_unary(ast, node, unary, operator, context)
            }
            ExprData::SequenceExpression(_) => {
                self.compress_sequence_expr(ast, node, context, reference_position)
            }
            ExprData::ConditionalExpression(conditional) => {
                self.compress_conditional_expr(ast, node, conditional, context, reference_position)
            }
            ExprData::LogicalExpression(logical) => {
                self.compress_logical_expr(ast, node, logical, context, reference_position)
            }
            ExprData::BinaryExpression(binary) if self.options.evaluate => {
                self.fold_binary(ast, node, binary)
            }
            ExprData::TemplateLiteral(template) if self.options.evaluate => {
                self.compress_template(ast, node, template)
            }
            ExprData::NewExpression(new) if self.options.pristine_globals => {
                self.compress_new(ast, node, new)
            }
            ExprData::BooleanLiteral(literal) if self.options.booleans => {
                let span = node.span(ast);
                let argument = number(ast, span, if literal.value(ast) { 0.0 } else { 1.0 });
                Some(Expr::UnaryExpression(ast.unary_expression(
                    span,
                    argument,
                    UnaryOperator::LogicalNot,
                )))
            }
            _ => None,
        }
    }
}

/// Returns the canonical non-negative array index `< len` that `key` names,
/// if `key` is a constant number or canonical decimal index string.
fn array_index(ast: &Ast<'_>, key: PropertyKey, len: usize) -> Option<usize> {
    let PropertyKeyData::Expr(expr) = ast.property_key_data(key) else {
        return None;
    };
    match Value::of(ast, expr)? {
        Value::Number(value) => {
            if value >= 0.0 && value.is_finite() && value.fract() == 0.0 && value < len as f64 {
                Some(value as usize)
            } else {
                None
            }
        }
        Value::String(text) => {
            let text = text.as_str()?;
            let index = match text.as_bytes() {
                [b'0'] => 0,
                [b'1'..=b'9', rest @ ..] if rest.iter().all(u8::is_ascii_digit) => {
                    text.parse::<usize>().ok()?
                }
                _ => return None,
            };
            (index < len).then_some(index)
        }
        _ => None,
    }
}

enum StaticKey<'a> {
    Borrowed(&'a [u8]),
    Owned(Wtf8Buf),
}

impl StaticKey<'_> {
    #[inline]
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Owned(buffer) => buffer.as_bytes(),
        }
    }
}

fn value_to_property_key(value: Value<'_>) -> Option<StaticKey<'_>> {
    Some(match value {
        Value::Undefined => StaticKey::Borrowed(b"undefined"),
        Value::Null => StaticKey::Borrowed(b"null"),
        Value::Boolean(value) => StaticKey::Borrowed(if value { b"true" } else { b"false" }),
        Value::String(text) => StaticKey::Borrowed(text.as_bytes()),
        Value::Number(_) => {
            let mut buffer = Wtf8Buf::new();
            value.push_string(&mut buffer)?;
            StaticKey::Owned(buffer)
        }
        Value::BigInt => return None,
    })
}

fn member_property_key<'a>(ast: &Ast<'a>, member: MemberExpression) -> Option<StaticKey<'a>> {
    match ast.property_key_data(member.property(ast)) {
        PropertyKeyData::IdentifierName(name) if !member.computed(ast) => {
            Some(StaticKey::Borrowed(ast.get_utf8(name.name(ast)).as_bytes()))
        }
        PropertyKeyData::Expr(expr) if member.computed(ast) => {
            value_to_property_key(Value::of(ast, expr)?)
        }
        _ => None,
    }
}

fn object_property_key<'a>(ast: &Ast<'a>, property: ObjectProperty) -> Option<StaticKey<'a>> {
    match ast.property_key_data(property.key(ast)) {
        PropertyKeyData::IdentifierName(name) if !property.computed(ast) => {
            Some(StaticKey::Borrowed(ast.get_utf8(name.name(ast)).as_bytes()))
        }
        PropertyKeyData::Expr(expr) if !property.computed(ast) => match ast.expr_data(expr) {
            ExprData::StringLiteral(literal) => Some(StaticKey::Borrowed(
                ast.get_wtf8(literal.value(ast)).as_bytes(),
            )),
            ExprData::NumericLiteral(literal) => {
                value_to_property_key(Value::Number(literal.value(ast)))
            }
            _ => None,
        },
        PropertyKeyData::Expr(expr) => value_to_property_key(Value::of(ast, expr)?),
        _ => None,
    }
}

/// Whether wrapping `expr` in unary `+` would require parentheses that `expr`
/// did not need as an operand of `outer` (for example `a + b - 0` vs `+(a + b)`).
fn unary_adds_parens_over_binary(
    ast: &Ast<'_>,
    expr: Expr,
    outer: BinaryOperator,
    is_left: bool,
) -> bool {
    let ExprData::BinaryExpression(inner) = ast.expr_data(skip_parentheses(ast, expr)) else {
        return false;
    };
    let inner_op = inner.operator(ast);
    match outer {
        BinaryOperator::Subtract if is_left => matches!(
            inner_op,
            BinaryOperator::Add
                | BinaryOperator::Subtract
                | BinaryOperator::Multiply
                | BinaryOperator::Divide
                | BinaryOperator::Modulo
                | BinaryOperator::Exponent
        ),
        BinaryOperator::Multiply | BinaryOperator::Divide if is_left => matches!(
            inner_op,
            BinaryOperator::Multiply
                | BinaryOperator::Divide
                | BinaryOperator::Modulo
                | BinaryOperator::Exponent
        ),
        BinaryOperator::Multiply if !is_left => inner_op == BinaryOperator::Exponent,
        _ => false,
    }
}

/// Whether a statement list cannot be changed by `collapse_list`,
/// `split_trailing`, or `StatementList::compress`.
#[inline]
fn is_inert_statement_list(ast: &Ast<'_>, list: SubRange<Stmt>) -> bool {
    match list.len() {
        0 => true,
        1 => !matches!(
            ast.node_kind(ast.get_node_in_sub_range(list.first().unwrap()).node_id()),
            NodeKind::BlockStatement
                | NodeKind::EmptyStatement
                | NodeKind::VariableDeclaration
                | NodeKind::IfStatement
                | NodeKind::ForStatement
        ),
        _ => false,
    }
}

/// Rotates right-associated logical chains `a && (b && c)` into left-associated
/// `(a && b) && c` (and similarly for `||` and `??`), dropping redundant
/// parentheses while preserving evaluation order and results.
fn flatten_logical_right(ast: &mut Ast<'_>, logical: LogicalExpression) {
    let operator = logical.operator(ast);
    while let ExprData::LogicalExpression(right) =
        ast.expr_data(skip_parentheses(ast, logical.right(ast)))
        && right.operator(ast) == operator
    {
        let a = logical.left(ast);
        let b = right.left(ast);
        let c = right.right(ast);
        right.set_left(ast, a);
        right.set_right(ast, b);
        right.set_span(ast, logical.span(ast));
        flatten_logical_right(ast, right);
        logical.set_left(ast, Expr::LogicalExpression(right));
        logical.set_right(ast, c);
    }
}

fn is_empty_class_constructor(ast: &Ast<'_>, method: swc_next_ecma_ast::MethodDefinition) -> bool {
    method.kind(ast) == MethodDefinitionKind::Constructor
        && !method.computed(ast)
        && !method.r#static(ast)
        && method.decorators(ast).is_empty()
        && {
            let func = method.value(ast);
            let params = func.params(ast);
            params.items(ast).is_empty()
                && params.rest(ast).is_none()
                && func.body(ast).body(ast).is_empty()
        }
}

/// Simplifies comparisons between a known boolean expression and a boolean
/// constant: `b === true` / `b == !0` / `b !== false` -> `b`, and
/// `b === false` / `b == !1` / `b !== true` -> `negate(b)`.
fn fold_bool_comparison(
    ast: &mut Ast<'_>,
    operator: BinaryOperator,
    left: Expr,
    right: Expr,
) -> Option<Expr> {
    let (other, flag) = match (Value::of(ast, left), Value::of(ast, right)) {
        (Some(Value::Boolean(b)), None) => (right, b),
        (None, Some(Value::Boolean(b))) => (left, b),
        _ => return None,
    };
    fold_bool_comparison_operand(ast, operator, other, flag)
}

fn fold_bool_comparison_operand(
    ast: &mut Ast<'_>,
    operator: BinaryOperator,
    other: Expr,
    flag: bool,
) -> Option<Expr> {
    let equal = match operator {
        BinaryOperator::Equal | BinaryOperator::StrictEqual => true,
        BinaryOperator::NotEqual | BinaryOperator::StrictNotEqual => false,
        _ => return None,
    };
    if types::primitive_type(ast, other) != Some(types::PrimitiveType::Boolean) {
        return None;
    }
    if equal == flag {
        Some(other)
    } else {
        Some(booleans::negate(ast, other, false))
    }
}

/// Drops redundant signed 32-bit integer coercions (`x | 0`, `x ^ 0`, `x << 0`,
/// `x >> 0`, `x & -1`) when `x` is already guaranteed to evaluate to an `Int32`.
fn fold_redundant_int32(
    ast: &Ast<'_>,
    operator: BinaryOperator,
    left_expr: Expr,
    right_expr: Expr,
    left_val: Option<Value<'_>>,
    right_val: Option<Value<'_>>,
) -> Option<Expr> {
    let candidate = match operator {
        BinaryOperator::BitwiseOr | BinaryOperator::BitwiseXor => {
            if right_val == Some(Value::Number(0.0)) {
                left_expr
            } else if left_val == Some(Value::Number(0.0)) {
                right_expr
            } else {
                return None;
            }
        }
        BinaryOperator::LeftShift | BinaryOperator::RightShift => {
            if right_val == Some(Value::Number(0.0)) {
                left_expr
            } else {
                return None;
            }
        }
        BinaryOperator::BitwiseAnd => {
            if right_val == Some(Value::Number(-1.0)) {
                left_expr
            } else if left_val == Some(Value::Number(-1.0)) {
                right_expr
            } else {
                return None;
            }
        }
        _ => return None,
    };
    is_int32_expr(ast, candidate, 0).then_some(candidate)
}

fn is_non_bigint_operand(ast: &Ast<'_>, expr: Expr) -> bool {
    types::primitive_type(ast, expr).is_some()
        || matches!(Value::of(ast, expr), Some(Value::Null | Value::Undefined))
}

/// Whether `expr` is guaranteed to produce a signed 32-bit integer `Number`
/// (never a `BigInt`, `-0`, `NaN`, or out-of-range float) or throw.
fn is_int32_expr(ast: &Ast<'_>, expr: Expr, depth: u32) -> bool {
    if depth >= 8 {
        return false;
    }
    let expr = skip_parentheses(ast, expr);
    match ast.expr_data(expr) {
        ExprData::NumericLiteral(n) => {
            let v = n.value(ast);
            v.is_finite()
                && v.fract() == 0.0
                && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&v)
                && !(v == 0.0 && v.is_sign_negative())
        }
        ExprData::UnaryExpression(u) if u.operator(ast) == UnaryOperator::BitwiseNot => {
            is_non_bigint_operand(ast, u.argument(ast))
        }
        ExprData::BinaryExpression(b) => match b.operator(ast) {
            BinaryOperator::BitwiseOr
            | BinaryOperator::BitwiseAnd
            | BinaryOperator::BitwiseXor
            | BinaryOperator::LeftShift
            | BinaryOperator::RightShift => {
                is_non_bigint_operand(ast, b.left(ast)) || is_non_bigint_operand(ast, b.right(ast))
            }
            BinaryOperator::UnsignedRightShift => {
                matches!(
                    Value::of(ast, b.right(ast)),
                    Some(Value::Number(n)) if (value::to_uint32(n) & 31) >= 1
                )
            }
            _ => false,
        },
        ExprData::ConditionalExpression(c) => {
            is_int32_expr(ast, c.consequent(ast), depth + 1)
                && is_int32_expr(ast, c.alternate(ast), depth + 1)
        }
        _ => false,
    }
}

/// Unwraps `` `${s}` `` to `s` when `s` is already guaranteed to be a string.
fn unwrap_single_string_template(ast: &Ast<'_>, template: TemplateLiteral) -> Option<Expr> {
    let exprs = template.expressions(ast);
    let quasis = template.quasis(ast);
    if exprs.len() != 1 || quasis.len() != 2 {
        return None;
    }
    let mut q_iter = quasis.iter();
    let q0 = ast.get_node_in_sub_range(q_iter.next()?);
    let q1 = ast.get_node_in_sub_range(q_iter.next()?);
    if q0.is_cooked_undefined(ast)
        || q1.is_cooked_undefined(ast)
        || !ast.get_wtf8(q0.cooked(ast)).is_empty()
        || !ast.get_wtf8(q1.cooked(ast)).is_empty()
    {
        return None;
    }
    let expr = ast.get_node_in_sub_range(exprs.iter().next()?);
    (types::primitive_type(ast, expr) == Some(types::PrimitiveType::String)).then_some(expr)
}

/// Whether `array` has no sparse holes (`[a, , b]`), so spreading it yields its
/// exact elements.
fn is_dense_array(ast: &Ast<'_>, array: ArrayExpression) -> bool {
    array
        .elements(ast)
        .iter()
        .all(|slot| ast.get_node_in_sub_range(slot).is_some())
}

fn is_dense_array_literal(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        ast.expr_data(skip_parentheses(ast, expr)),
        ExprData::ArrayExpression(inner) if is_dense_array(ast, inner)
    )
}

/// Whether spreading `expr` into an object literal is a pure no-op (`null`,
/// `undefined`, booleans, numbers, and BigInts have no own enumerable
/// properties; strings do and must be kept).
fn is_noop_object_spread(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        Value::of(ast, expr),
        Some(Value::Null | Value::Undefined | Value::Boolean(_) | Value::Number(_) | Value::BigInt)
    )
}

fn is_non_computed_proto(ast: &Ast<'_>, prop: ObjectProperty) -> bool {
    if prop.computed(ast) {
        return false;
    }
    match ast.property_key_data(prop.key(ast)) {
        PropertyKeyData::IdentifierName(id) => ast.get_utf8(id.name(ast)) == "__proto__",
        PropertyKeyData::Expr(expr) => matches!(
            ast.expr_data(skip_parentheses(ast, expr)),
            ExprData::StringLiteral(s) if ast.get_wtf8(s.value(ast)).as_bytes() == b"__proto__"
        ),
    }
}

/// Whether all properties of `object` are plain own data properties or spreads
/// that can be flattened directly into an enclosing object literal.
fn is_flattenable_object(ast: &Ast<'_>, object: ObjectExpression) -> bool {
    object.properties(ast).iter().all(|slot| {
        match ast.object_property_kind_data(ast.get_node_in_sub_range(slot)) {
            ObjectPropertyKindData::SpreadElement(_) => true,
            ObjectPropertyKindData::ObjectProperty(prop) => {
                prop.kind(ast) == PropertyKind::Init
                    && !prop.method(ast)
                    && !is_non_computed_proto(ast, prop)
            }
        }
    })
}

fn is_flattenable_object_spread(ast: &Ast<'_>, expr: Expr) -> bool {
    let expr = skip_parentheses(ast, expr);
    is_noop_object_spread(ast, expr)
        || matches!(ast.expr_data(expr), ExprData::ObjectExpression(inner) if is_flattenable_object(ast, inner))
}

/// Exact ECMAScript strict equality (`===`) for non-BigInt constant values.
fn values_strict_eq(left: Value<'_>, right: Value<'_>) -> Option<bool> {
    if left == Value::BigInt || right == Value::BigInt {
        return None;
    }
    Some(match (left, right) {
        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
        (Value::Boolean(a), Value::Boolean(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{
        Ast, AstNode, CallExpression, DUMMY_SP, Expr, ExprData, GetSpan, NodeId, NodeKindData,
        Program, SetSpan, StmtData, UnaryOperator,
    };
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    pub(super) fn parse<'a>(allocator: &'a Allocator, source: &'a str) -> Ast<'a> {
        let result =
            Parser::init(allocator, source, Options::default(), NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        unsafe { result.ast.into_ast() }
    }

    pub(super) fn expression(ast: &Ast<'_>) -> Expr {
        let statement =
            ast.get_node_in_sub_range(ast.root_program().body(ast).iter().next().unwrap());
        let StmtData::ExpressionStatement(statement) = ast.stmt_data(statement) else {
            panic!();
        };
        statement.expression(ast)
    }

    #[test]
    fn source_spans() {
        let allocator = Allocator::new();
        let ast = parse(&allocator, "  true;");
        let span = expression(&ast).span(&ast);
        let compress = CompressOptions {
            side_effects: false,
            ..CompressOptions::default()
        };
        let options = MinifierOptions {
            compress: Some(compress),
            ..MinifierOptions::default()
        };
        let mut ast = ast.into();
        Minifier::minify(&mut ast, options);
        // SAFETY: Only handles from the transformed AST are used below.
        let ast = unsafe { ast.into_ast() };
        let ExprData::UnaryExpression(replacement) = ast.expr_data(expression(&ast)) else {
            panic!();
        };
        assert_eq!(replacement.span(&ast), span);
        assert_eq!(replacement.argument(&ast).span(&ast), span);
    }

    #[test]
    fn parenthesized_operands() {
        let allocator = Allocator::new();
        let options = Options {
            preserve_parens: true,
            ..Options::default()
        };
        let result = Parser::init(&allocator, "typeof (x);", options, NoTokenParserConfig).parse();
        let mut ast = result.ast;
        Minifier::minify(&mut ast, MinifierOptions::default());
        // SAFETY: Only handles from the transformed AST are used below.
        let ast = unsafe { ast.into_ast() };
        let ExprData::UnaryExpression(unary) = ast.expr_data(expression(&ast)) else {
            panic!();
        };
        assert_eq!(unary.operator(&ast), UnaryOperator::Typeof);
    }

    fn minify_with_comments(source: &str) -> String {
        minify_parsed_with_comments(source, Options::default())
    }

    fn minify_parsed_with_comments(source: &str, options: Options) -> String {
        let allocator = Allocator::new();
        let result = Parser::init(&allocator, source, options, NoTokenParserConfig).parse();
        let mut ast = result.ast;
        Minifier::minify(&mut ast, MinifierOptions::default());
        let options = GeneratorOptions {
            minify: true,
            comments: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    #[test]
    fn parenthesized_eval() {
        let options = Options {
            preserve_parens: true,
            ..Options::default()
        };
        let output =
            minify_parsed_with_comments("function f(local){return ((eval))('local')}", options);
        assert!(output.contains("f(local)"));
    }

    fn minify_preserving_parens(source: &str, compress: CompressOptions) -> String {
        let allocator = Allocator::new();
        let parser = Options {
            preserve_parens: true,
            ..Options::default()
        };
        let result = Parser::init(&allocator, source, parser, NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        let generator = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, generator).code
    }

    #[test]
    fn parenthesized_expressions() {
        let default = CompressOptions::default();
        let keep_effects = CompressOptions {
            side_effects: false,
            ..CompressOptions::default()
        };
        let no_eval = CompressOptions {
            evaluate: false,
            ..CompressOptions::default()
        };

        let output = minify_preserving_parens(
            "function f(x){if(x&(8|16))return x&(1<<9)}",
            default.clone(),
        );
        assert_eq!(output, "function f(x){if(x&24)return x&512}");
        assert_eq!(minify_preserving_parens(&output, default.clone()), output);

        let output = minify_preserving_parens("function f(a,b,c){return(a+b)*c}", default.clone());
        assert_eq!(output, "function f(a,b,c){return(a+b)*c}");

        let output = minify_preserving_parens("function f(a){return(a?.b).c}", default.clone());
        assert_eq!(output, "function f(a){return(a?.b).c}");

        let output = minify_preserving_parens("({a:1});", keep_effects.clone());
        assert_eq!(output, "({a:1});");

        let output = minify_preserving_parens("(\"use strict\");", keep_effects.clone());
        assert_eq!(output, "(\"use strict\");");

        let output = minify_preserving_parens("function f(){(\"use strict\");}", keep_effects);
        assert_eq!(output, "function f(){(\"use strict\")}");

        let output = minify_preserving_parens("function f(a){return(-a)**2}", default.clone());
        assert_eq!(output, "function f(a){return(-a)**2}");

        let output = minify_preserving_parens("function f(){return(-1)**2}", no_eval);
        assert_eq!(output, "function f(){return(-1)**2}");

        let output = minify_preserving_parens("export const f=()=>({a:1});", default);
        assert_eq!(output, "export const f=()=>({a:1});");
    }

    #[test]
    fn pure_annotations() {
        let output = minify_with_comments("function f(g){var a=/*#__PURE__*/g.h(1);return 1}");
        assert!(output.ends_with("{return 1}"), "{output}");

        let output = minify_with_comments("function f(g){/*#__PURE__*/g(h(),1);g()}");
        assert!(
            output.contains("{h(),") && !output.contains("PURE"),
            "{output}"
        );

        let output = minify_with_comments("function f(g){var a=/*@__PURE__*/new g(h());return 1}");
        assert!(output.ends_with("{return h(),1}"), "{output}");

        let output = minify_with_comments("function f(g){var a=/*#__PURE__*/g(...h);return 1}");
        assert!(output.contains("/* #__PURE__ */ "), "{output}");

        let output = minify_with_comments("function f(g){return /*#__PURE__*/g()}");
        assert!(output.contains("return/* #__PURE__ */ "), "{output}");

        let output = minify_with_comments("function f(g){return /*#__PURE__*/(g())}");
        assert!(output.contains("return/* #__PURE__ */ _()"), "{output}");

        let output =
            minify_with_comments("function f(){var a=/*#__PURE__*/(function(){g()})();return 1}");
        assert!(output.ends_with("{return 1}"), "{output}");

        let output = minify_with_comments("function f(g){var a=/*#__PURE__*/(g(h()));return 1}");
        assert!(output.ends_with("{return h(),1}"), "{output}");

        let output = minify_with_comments("function f(g,h){return /*#__PURE__*/(g(), h)()}");
        assert!(output.contains("(_(),"), "{output}");

        let output = minify_with_comments("function f(g){var a=g();/*#__PURE__*/a.b(h())}");
        assert!(output.ends_with("{_(),h()}"), "{output}");

        let output =
            minify_with_comments("function f(g){var a=g(1);var b=/*#__PURE__*/g.n(a);return g(2)}");
        assert!(output.ends_with("{return n(1),n(2)}"), "{output}");

        let output = minify_with_comments("function f(g){var a=g(1);/*#__PURE__*/g.n(a);return 1}");
        assert!(output.ends_with("{return n(1),1}"), "{output}");

        let output =
            minify_with_comments("function f(c,g,k){return !c ? /*#__PURE__*/g(2) : k(1)}");
        assert!(output.contains(":/* #__PURE__ */ "), "{output}");

        let output =
            minify_with_comments("function f(c,G,k){return !c ? /*#__PURE__*/new G() : k()}");
        assert!(!output.contains("PURE"), "{output}");

        let output = minify_with_comments("function f(o){return /*#__PURE__*/o?.m().n}");
        assert!(output.contains("?.m().n"), "{output}");

        let options = Options {
            preserve_parens: false,
            ..Options::default()
        };
        let output =
            minify_parsed_with_comments("function f(C){(/*#__PURE__*/new C()).m()}", options);
        let output = minify_parsed_with_comments(&output, options);
        assert!(output.contains(".m()"), "{output}");

        let options = Options {
            preserve_parens: false,
            ..Options::default()
        };
        let output = minify_parsed_with_comments("function f(g){(/*#__PURE__*/g()).h(1)}", options);
        let output = minify_parsed_with_comments(&output, options);
        assert!(output.contains(".h(1)"), "{output}");
    }

    #[test]
    fn moved_operand_comments() {
        let output = minify_with_comments("x = typeof /*#__PURE__*/ f() === \"string\";");
        assert_eq!(output, "x=\"string\"==typeof/* #__PURE__ */ f();");

        let output = minify_with_comments("x = typeof /*#__PURE__*/ f() === \"undefined\";");
        assert_eq!(output, "x=\"u\"<typeof/* #__PURE__ */ f();");

        let output = minify_with_comments("x = typeof /*#__PURE__*/ f() > \"u\";");
        assert_eq!(output, "x=\"u\"<typeof/* #__PURE__ */ f();");
    }

    #[test]
    fn collapsed_value_comments() {
        let output = minify_with_comments("function f(g, h) { const a = /*#__PURE__*/ h(); g(a) }");
        assert!(output.contains("=/* #__PURE__ */ "));

        let output = minify_with_comments("function f(g, h) { let a; a = /*#__PURE__*/h(); g(a) }");
        assert!(output.contains("=/* #__PURE__ */ "));

        let output = minify_with_comments(
            "function f(g, h) { const a = import(/* webpackIgnore: true */ h); g(a) }",
        );
        assert!(output.contains("=import(/* webpackIgnore: true */"));

        let output = minify_with_comments(
            "function f(g, h) { let a; a = import(/* @vite-ignore */ h); g(a) }",
        );
        assert!(output.contains("=import(/* @vite-ignore */"));

        let output = minify_with_comments(
            "function f(g) { /* #__NO_SIDE_EFFECTS__ */ const a = () => g(); a() }",
        );
        assert!(output.contains("/* #__NO_SIDE_EFFECTS__ */ let "));
    }

    #[test]
    fn noinline_annotation() {
        let output = minify_with_comments("function f(){function g(){h()}/*@__NOINLINE__*/g()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/*@__NOINLINE__*/n()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/* #__NOINLINE__ */g()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* #__NOINLINE__ */n()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/*@__NOINLINE__*/g?.()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/*@__NOINLINE__*/n?.()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/*@__NOINLINE__*/(g)()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/*@__NOINLINE__*/n()}"
        );

        let output =
            minify_with_comments("function f(){function g(){h()}/* #__NOINLINE__ */(g())}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* #__NOINLINE__ */n()}"
        );

        let output = minify_with_comments(
            "function f(){function g(){return 1}return/* #__NOINLINE__ */(g())}",
        );
        assert_eq!(
            output,
            "function f(){function n(){return 1}return/* #__NOINLINE__ */n()}"
        );

        let output =
            minify_with_comments("function f(){function g(){h()}let a=g;/*@__NOINLINE__*/a()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/*@__NOINLINE__*/n()}"
        );

        let output =
            minify_with_comments("function f(){const g=()=>h();return/*@__NOINLINE__*/g()}");
        assert_eq!(
            output,
            "function f(){let n=()=>h();return/*@__NOINLINE__*/n()}"
        );

        let output =
            minify_with_comments("function f(){const g=function(){h()};/*@__NOINLINE__*/g()}");
        assert_eq!(
            output,
            "function f(){let n=function(){h()};/*@__NOINLINE__*/n()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/* note */g()}");
        assert_eq!(output, "function f(){/* note */h()}");

        let output = minify_with_comments("function f(){return/*@__NOINLINE__*/(()=>1)()}");
        assert_eq!(output, "function f(){return/*@__NOINLINE__*/(()=>1)()}");
    }

    #[test]
    fn moved_function_comments() {
        let output =
            minify_with_comments("function f(g){function h(){return /*#__PURE__*/i()}g(h)}");
        assert!(output.contains("{return/* #__PURE__ */ i()}"));

        // The annotation of the removed call is removed too. The kept arrow
        // stays unnamed, as in the conditional.
        let output =
            minify_with_comments("function f(g){const h=false?/*#__PURE__*/i():()=>1;g(h)}");
        assert!(output.contains("=(0,()=>1);"), "{output}");

        let output =
            minify_with_comments("function f(g){/*#__NO_SIDE_EFFECTS__*/function h(){i()}g(h)}");
        assert!(output.contains("/* #__NO_SIDE_EFFECTS__ */ function"));
    }

    /// Minifies `source` with `drop_console` after the `console` call gets
    /// the span of the first call, as a call that a transform generates can.
    fn drop_console_spans(source: &str) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The handles below come from this AST.
        let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
        let mut calls: Vec<_> = (0..tree.node_count())
            .map(NodeId::from_usize)
            .filter_map(|node| match tree.kind_data(node) {
                NodeKindData::CallExpression(call) => Some(call),
                _ => None,
            })
            .collect();
        calls.sort_by_key(|call| call.span(tree).start);
        let console = calls
            .iter()
            .position(|call| source[call.span(tree).start as usize..].starts_with("console"))
            .unwrap();
        let span = calls[0].span(tree);
        CallExpression::set_span(calls[console], tree, span);
        let compress = CompressOptions {
            drop_console: true,
            ..CompressOptions::default()
        };
        let options = MinifierOptions {
            compress: Some(compress),
            ..MinifierOptions::default()
        };
        Minifier::minify(&mut ast, options);
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    #[test]
    fn drop_console() {
        let output = drop_console_spans("function f(){const a=\"x\";g(a);console.log(1)}f();");
        assert_eq!(output, "function f(){g(\"x\")}f();");
    }

    /// Minifies `source` after every node loses its source span, as in an
    /// AST from a transform.
    fn minify_spanless(source: &str) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The handles below come from this AST, and a span can be set
        // through a handle of any kind.
        let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
        for index in 0..tree.node_count() {
            let node = unsafe { Program::from_node_id_unchecked(NodeId::from_usize(index)) };
            node.set_span(tree, DUMMY_SP);
        }
        Minifier::minify(&mut ast, MinifierOptions::default());
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    #[test]
    fn spanless_dead_code() {
        // The dead branch keeps the live read of `payload`.
        let output = minify_spanless(
            "function read(input) { var payload = [input]; if (false) payload; return payload; }",
        );
        assert!(output.contains("var "), "{output}");
    }

    /// Minifies `source` without mangling, after `edit` changes the AST as a
    /// transform would.
    fn minify_edited(source: &str, edit: impl FnOnce(&mut Ast<'_>)) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The edit uses only handles from this AST.
        edit(unsafe { ast.ast_mut() });
        let options = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };
        Minifier::minify(&mut ast, options);
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    /// Replaces each `if` statement in a function body with its consequent.
    /// The `if` statement stays in the arena, detached from the tree.
    fn replace_ifs(ast: &mut Ast<'_>) {
        for index in 0..ast.node_count() {
            let NodeKindData::FunctionBody(body) = ast.kind_data(NodeId::from_usize(index)) else {
                continue;
            };
            let statements = body.body(ast);
            for slot in statements.iter() {
                if let StmtData::IfStatement(statement) =
                    ast.stmt_data(ast.get_node_in_sub_range(slot))
                {
                    let consequent = statement.consequent(ast);
                    statements.replace_slot(ast, slot, consequent);
                }
            }
        }
    }

    /// Gives every read of `name` the span of the first one, as a clone of
    /// a node keeps its span.
    fn share_read_spans(ast: &mut Ast<'_>, name: &str) {
        let mut reads = Vec::new();
        for index in 0..ast.node_count() {
            let node = NodeId::from_usize(index);
            if let NodeKindData::IdentifierReference(read) = ast.kind_data(node)
                && ast.get_utf8(read.name(ast)) == name
            {
                reads.push(read);
            }
        }
        reads.sort_by_key(|read| read.span(ast).start);
        let span = reads[0].span(ast);
        for read in reads {
            read.set_span(ast, span);
        }
    }

    #[test]
    fn edited_dead_code() {
        // The detached `if` statement does not make its consequent dead.
        let output = minify_edited(
            "function read() { var config = [7]; if (false) console.log(config); } read();",
            replace_ifs,
        );
        assert!(output.contains("[7]"), "{output}");

        // The read in the kept branch is live, though a skipped read has its
        // span.
        let output = minify_edited(
            "function f() { var result = [7]; return false ? result : result[0]; } console.log(f());",
            |ast| share_read_spans(ast, "result"),
        );
        assert!(output.contains("[7]"), "{output}");

        // Removing the declarator in the dead branch keeps the live read,
        // though the skipped read has its span.
        let output = minify_edited(
            "function f() { var payload = [7]; if (false) { let unused = consume(payload); } return payload[0]; } console.log(f());",
            |ast| share_read_spans(ast, "payload"),
        );
        assert!(output.contains("[7]"), "{output}");

        // Removing a live declarator that lost its use keeps the live read,
        // though a read in the declarator has its span.
        let output = minify_edited(
            "function f() { var payload = [7]; let unused = () => payload; if (false) unused(); return payload[0]; } console.log(f());",
            |ast| share_read_spans(ast, "payload"),
        );
        assert!(output.contains("[7]"), "{output}");
    }

    /// Swaps the first two statements of each function body. The statements
    /// keep their spans.
    fn swap_statements(ast: &mut Ast<'_>) {
        for index in 0..ast.node_count() {
            let NodeKindData::FunctionBody(body) = ast.kind_data(NodeId::from_usize(index)) else {
                continue;
            };
            let statements = body.body(ast);
            let slots: Vec<_> = statements.iter().take(2).collect();
            let first = ast.get_node_in_sub_range(slots[0]);
            let second = ast.get_node_in_sub_range(slots[1]);
            statements.replace_slot(ast, slots[0], second);
            statements.replace_slot(ast, slots[1], first);
        }
    }

    #[test]
    fn edited_statement_order() {
        // The read runs before the `var` in the block, though its source
        // offset follows it.
        let output = minify_edited(
            "function f() { { var value = 1; } console.log(value); } f();",
            swap_statements,
        );
        assert!(output.contains("var "), "{output}");

        let output = minify_edited(
            "function f() { if (1) { var value = 1; } console.log(value); } f();",
            swap_statements,
        );
        assert!(output.contains("var "), "{output}");

        // The moved statement has no source span.
        let output = minify_edited(
            "function f() { { var value = 1; } console.log(value); } f();",
            |ast| {
                swap_statements(ast);
                clear_first_statement_spans(ast);
            },
        );
        assert!(output.contains("var "), "{output}");
    }

    /// Removes the span of the first statement of each function body.
    fn clear_first_statement_spans(ast: &mut Ast<'_>) {
        for index in 0..ast.node_count() {
            let NodeKindData::FunctionBody(body) = ast.kind_data(NodeId::from_usize(index)) else {
                continue;
            };
            if let Some(slot) = body.body(ast).iter().next() {
                let statement = ast.get_node_in_sub_range(slot);
                statement.set_span(ast, DUMMY_SP);
            }
        }
    }

    fn minify_no_mangle(source: &str) -> String {
        minify_with_compress(source, CompressOptions::default())
    }

    fn minify_with_compress(source: &str, compress: CompressOptions) -> String {
        let run = |input: &str| {
            let allocator = Allocator::new();
            let result =
                Parser::init(&allocator, input, Options::default(), NoTokenParserConfig).parse();
            assert!(result.diagnostics.is_empty());
            let mut ast = result.ast;
            let options = MinifierOptions {
                compress: Some(compress.clone()),
                mangle: None,
            };
            Minifier::minify(&mut ast, options);
            generate(
                &ast,
                GeneratorOptions {
                    minify: true,
                    ..GeneratorOptions::default()
                },
            )
            .code
        };
        let output = run(source);
        assert_eq!(run(&output), output);
        output
    }

    fn minify_once(source: &str, options: &MinifierOptions) -> String {
        minify_once_with_source_type(source, swc_next_ecma_ast::SourceType::Module, options)
    }

    fn minify_once_with_source_type(
        source: &str,
        source_type: swc_next_ecma_ast::SourceType,
        options: &MinifierOptions,
    ) -> String {
        let allocator = Allocator::new();
        let parse_options = Options {
            source_type,
            preserve_parens: false,
            comments: swc_next_ecma_parser::CommentMode::Annotations,
            ..Options::default()
        };
        let result = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        Minifier::minify(&mut ast, options.clone());
        let generator_options = GeneratorOptions {
            minify: true,
            comments: false,
            ..GeneratorOptions::default()
        };
        generate(&ast, generator_options).code
    }

    fn minify_script_stable(source: &str, options: &MinifierOptions) -> String {
        let output =
            minify_once_with_source_type(source, swc_next_ecma_ast::SourceType::Script, options);
        let repeat = MinifierOptions {
            mangle: None,
            ..options.clone()
        };
        assert_eq!(
            minify_once_with_source_type(&output, swc_next_ecma_ast::SourceType::Script, &repeat),
            output
        );
        output
    }

    fn minify_stable(source: &str, options: &MinifierOptions) -> String {
        let output = minify_once(source, options);
        let repeat = MinifierOptions {
            mangle: None,
            ..options.clone()
        };
        assert_eq!(minify_once(&output, &repeat), output);
        output
    }

    /// Minifies `source` with `compress` (no mangling) and asserts single-pass
    /// stability.
    fn minify_compress_stable(source: &str, compress: CompressOptions) -> String {
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        minify_stable(source, &options)
    }

    #[test]
    fn conditional_guards() {
        let output = minify_no_mangle(
            "function choose(state,gesture){if(state)return\"waiting\";if(!gesture.swipeLength)return\"waiting\";return\"ready\"}",
        );
        assert_eq!(
            output,
            "function choose(state,gesture){return state||!gesture.swipeLength?\"waiting\":\"ready\"}"
        );

        let output = minify_no_mangle(
            "function f(a,b){if(a)return\"waiting\";if(b)return\"waiting\";work()}",
        );
        assert_eq!(output, "function f(a,b){if(a||b)return\"waiting\";work()}");

        let output =
            minify_no_mangle("function f(a,b){return a?\"waiting\":b?\"waiting\":\"ready\"}");
        assert_eq!(output, "function f(a,b){return a||b?\"waiting\":\"ready\"}");

        let output =
            minify_no_mangle("function f(a,b){return a?\"waiting\":b?\"ready\":\"waiting\"}");
        assert_eq!(
            output,
            "function f(a,b){return a||!b?\"waiting\":\"ready\"}"
        );

        let output =
            minify_no_mangle("function f(a,b){return a?b?\"ready\":\"waiting\":\"waiting\"}");
        assert_eq!(output, "function f(a,b){return a&&b?\"ready\":\"waiting\"}");

        let output =
            minify_no_mangle("function f(a,b){return a?b?\"waiting\":\"ready\":\"waiting\"}");
        assert_eq!(
            output,
            "function f(a,b){return a&&!b?\"ready\":\"waiting\"}"
        );

        let output = minify_no_mangle("function f(a,b){return a?0:b?-0:1}");
        assert_eq!(output, "function f(a,b){return a?0:b?-0:1}");

        let output = minify_no_mangle("function f(a,b){return a?1n:b?2n:3n}");
        assert_eq!(output, "function f(a,b){return a?1n:b?2n:3n}");

        let output = minify_no_mangle("function f(a,x,y){return a?0:x+y?1:0}");
        assert_eq!(output, "function f(a,x,y){return a?0:x+y?1:0}");

        let output =
            minify_no_mangle("function f(a,b){return a()?\"waiting\":b()?\"ready\":\"waiting\"}");
        assert_eq!(
            output,
            "function f(a,b){return a()||!b()?\"waiting\":\"ready\"}"
        );
    }

    #[test]
    fn switch_case_sharing() {
        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:return call();case 2:return call();case 3:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:case 2:return call();case 3:return 0}}"
        );

        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:return call();case 2:return call();case 3:return call();case 4:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:case 2:case 3:return call();case 4:return 0}}"
        );

        let output = minify_no_mangle("function f(x){switch(x){case 1:a();case 2:a();return 1}}");
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:a();case 2:return a(),1}}"
        );

        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:return call();case side():return call();case 3:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:case side():return call();case 3:return 0}}"
        );

        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:var a=1;return a;case 2:var a=1;return a}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:var a=1;return a;case 2:var a=1;return a}}"
        );

        let output =
            minify_no_mangle("function f(x){switch(x){case 1:a();break;case 2:a();break}}");
        assert_eq!(output, "function f(x){x!==1&&x!==2||a()}");

        let output = minify_no_mangle(
            "function f(x){L:for(;;)switch(x){case 1:a();break L;case 2:a();break}}",
        );
        assert_eq!(
            output,
            "function f(x){L:for(;;)switch(x){case 1:a();break L;case 2:a()}}"
        );

        let output = minify_no_mangle(
            "function f(x){let a=[];switch(x){case 1:return a;case 2:return a;case 3:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){let a=[];switch(x){case 1:case 2:return a;case 3:return 0}}"
        );

        let output = minify_no_mangle(
            "function f(x,__proto__){switch(x){case 1:return{__proto__};case 2:return{__proto__:__proto__}}}",
        );
        assert_eq!(
            output,
            "function f(x,__proto__){switch(x){case 1:return{__proto__};case 2:return{__proto__:__proto__}}}"
        );
    }

    #[test]
    fn conditional_property_assignments() {
        let output = minify_no_mangle(
            "function f(x,obj){x===1?obj.result=1:x===2?obj.result=2:obj.result=0}",
        );
        assert_eq!(output, "function f(x,obj){obj.result=x===1?1:x===2?2:0}");

        let output = minify_no_mangle("function f(x){x===1?this.result=1:this.result=0}");
        assert_eq!(output, "function f(x){this.result=x===1?1:0}");

        let output = minify_no_mangle(
            "class B extends A{constructor(x){super()?this.result=1:this.result=0}}",
        );
        assert_eq!(
            output,
            "class B extends A{constructor(x){super()?this.result=1:this.result=0}}"
        );

        let output = minify_no_mangle("function f(x,obj){x?obj[\"a-b\"]=1:obj[\"a-b\"]=2}");
        assert_eq!(output, "function f(x,obj){obj[\"a-b\"]=x?1:2}");

        let output = minify_no_mangle("function f(x,obj){x?obj[0]=1:obj[0]=2}");
        assert_eq!(output, "function f(x,obj){obj[0]=x?1:2}");

        let output =
            minify_no_mangle("function f(x){const obj={};x?obj.result=1:obj.result=2;return obj}");
        assert_eq!(
            output,
            "function f(x){let obj={};return obj.result=x?1:2,obj}"
        );

        let output = minify_no_mangle("function f(x,obj){x?obj.result+=1:obj.result+=2}");
        assert_eq!(output, "function f(x,obj){x?obj.result+=1:obj.result+=2}");

        let output = minify_no_mangle("function f(x,obj){(obj=other)?obj.result=1:obj.result=2}");
        assert_eq!(
            output,
            "function f(x,obj){(obj=other)?obj.result=1:obj.result=2}"
        );

        let output = minify_no_mangle("function f(x,obj,k){x?obj[k()]=1:obj[k()]=2}");
        assert_eq!(output, "function f(x,obj,k){x?obj[k()]=1:obj[k()]=2}");

        let output = minify_no_mangle("function f(x){x?g.result=1:g.result=2}");
        assert_eq!(output, "function f(x){x?g.result=1:g.result=2}");

        let no_collapse = CompressOptions {
            collapse_vars: false,
            ..CompressOptions::default()
        };
        let output = minify_with_compress(
            "function f(x,obj){x?obj.result=1:obj.result=2}",
            no_collapse,
        );
        assert_eq!(output, "function f(x,obj){obj.result=x?1:2}");
    }

    #[test]
    fn conditional_trailing_effects() {
        let output = minify_no_mangle("function f(x){if(x){a();done()}else{b();done()}}");
        assert_eq!(output, "function f(x){x?a():b(),done()}");

        let output = minify_no_mangle("function f(x){return x?(a(),done()):(b(),done())}");
        assert_eq!(output, "function f(x){return x?a():b(),done()}");

        let output = minify_no_mangle("function f(x){if(x){a();c();done()}else{b();c();done()}}");
        assert_eq!(output, "function f(x){x?a():b(),c(),done()}");

        let output = minify_no_mangle("function f(x){if(x){a();done()}else{done()}}");
        assert_eq!(output, "function f(x){x&&a(),done()}");

        let output = minify_no_mangle("function f(x){if(x){done()}else{b();done()}}");
        assert_eq!(output, "function f(x){x||b(),done()}");

        let output = minify_no_mangle("function f(x){return x?(a(),()=>1):(b(),()=>1)}");
        assert_eq!(output, "function f(x){return x?(a(),()=>1):(b(),()=>1)}");

        let output = minify_no_mangle("function f(x){return x?(a(),class{}):(b(),class{})}");
        assert_eq!(
            output,
            "function f(x){return x?(a(),class{}):(b(),class{})}"
        );

        let output = minify_no_mangle("function f(x){let t=[];if(x){a();g(t)}else{b();g(t)}}");
        assert_eq!(output, "function f(x){x?a():b(),g([])}");

        let output = minify_no_mangle("function f(x,y){let t=[y];if(x){a();g(t)}else{b();g(t)}}");
        assert_eq!(output, "function f(x,y){let t=[y];x?a():b(),g(t)}");
    }

    #[test]
    fn typeof_object_null_checks() {
        let output = minify_no_mangle("function f(x){return \"object\"==typeof x&&x!==null}");
        assert_eq!(output, "function f(x){return\"object\"==typeof x&&!!x}");

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&x!==null}");
        assert_eq!(output, "function f(x){return\"object\"==typeof x&&!!x}");

        let output = minify_no_mangle("function f(x){if(typeof x===\"object\"&&x!==null)a()}");
        assert_eq!(output, "function f(x){\"object\"==typeof x&&x&&a()}");

        let output = minify_no_mangle("function f(x){return typeof x!==\"object\"||x===null}");
        assert_eq!(output, "function f(x){return\"object\"!=typeof x||!x}");

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&x!=null}");
        assert_eq!(output, "function f(x){return\"object\"==typeof x&&!!x}");

        let output = minify_no_mangle("function f(x){return typeof x!==\"object\"||x==null}");
        assert_eq!(output, "function f(x){return\"object\"!=typeof x||!x}");

        let output = minify_no_mangle("function f(a,x){return a&&typeof x===\"object\"&&x!==null}");
        assert_eq!(
            output,
            "function f(a,x){return a&&\"object\"==typeof x&&!!x}"
        );

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&a()&&x!==null}");
        assert_eq!(
            output,
            "function f(x){return\"object\"==typeof x&&a()&&x!==null}"
        );

        let output = minify_no_mangle("function f(){return typeof g===\"object\"&&g!==null}");
        assert_eq!(output, "function f(){return\"object\"==typeof g&&g!==null}");

        let output = minify_no_mangle("function f(o){return typeof o.x===\"object\"&&o.x!==null}");
        assert_eq!(
            output,
            "function f(o){return\"object\"==typeof o.x&&o.x!==null}"
        );

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&x!==void 0}");
        assert_eq!(
            output,
            "function f(x){return\"object\"==typeof x&&x!==void 0}"
        );
    }

    #[test]
    fn collapse_detached_callees() {
        let no_mangle = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };

        let output = minify_stable("function f(x){const a=x.execute;return a()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x.execute)()}");

        let output = minify_stable("function f(x){const a=x.execute;return a?.()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x.execute)?.()}");

        let output = minify_stable("function f(x){const a=x.execute;return a`hi`}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x.execute)`hi`}");

        let output = minify_stable("function f(){const e=eval;return e(\"1\")}", &no_mangle);
        assert_eq!(output, "function f(){return(0,eval)(\"1\")}");

        let output = minify_stable("function f(x){const a=x?.execute;return a?.()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x?.execute)?.()}");

        let output = minify_stable("function f(x){const a=x?.execute;return a()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x?.execute)()}");

        let output = minify_stable("function f(fn){const a=fn;return a()}", &no_mangle);
        assert_eq!(output, "function f(fn){return fn()}");

        let output = minify_stable(
            "function f(x){const a=x.execute;g();return a()}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){let a=x.execute;return g(),a()}");
    }

    #[test]
    fn collapse_factored_assignments() {
        let no_mangle = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };
        let keep_unused = MinifierOptions {
            compress: Some(CompressOptions {
                unused: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let keep_fn_names = MinifierOptions {
            compress: Some(CompressOptions {
                keep_fn_names: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){return x?a():b()}");

        let output = minify_stable(
            "function f(x,a,b){let y;if(x)y=a();else y=b();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){return x?a():b()}");

        let output = minify_stable(
            "function f(x,z,a,b,c){var y;if(x)y=a();else if(z)y=b();else y=c();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,z,a,b,c){return x?a():z?b():c()}");

        let output = minify_stable(
            "function f(x,a,b,c){var z=c(),y;if(x)y=a();else y=b();return y+z}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b,c){var z=c();return(x?a():b())+z}");

        let output = minify_stable("function f(x,a){var y;if(x)y=a();return y}", &no_mangle);
        assert_eq!(output, "function f(x,a){var y;return x&&(y=a()),y}");

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();use(y);return y}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(x,a,b){var y;return y=x?a():b(),use(y),y}"
        );

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();return()=>y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){var y;return y=x?a():b(),()=>y}");

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y+=a();else y+=b();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){var y;return y+=x?a():b()}");

        let output = minify_stable(
            "function f(x,o,p){var y;if(x)y=o.m;else y=p.m;return y()}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,o,p){return(x?o.m:p.m)()}");

        let output = minify_stable("function f(o){var y;y=o.m;return y()}", &no_mangle);
        assert_eq!(output, "function f(o){return(0,o.m)()}");

        let output = minify_stable(
            "function f(){var y;y=undeclared;return typeof y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){var y;return typeof(y=undeclared)}");

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();return y}",
            &keep_unused,
        );
        assert_eq!(output, "function f(x,a,b){var y;return y=x?a():b()}");

        let output = minify_stable("function f(){var y;y=()=>{};return y}", &keep_fn_names);
        assert_eq!(output, "function f(){var y;return y=()=>{}}");
    }

    #[test]
    fn array_literal_member_fold() {
        let default = CompressOptions::default();

        let output = minify_compress_stable("function f(a,b){return[a(),b()][1]}", default.clone());
        assert_eq!(output, "function f(a,b){return a(),b()}");

        let output = minify_compress_stable("function f(a,b){return[a(),b()][0]}", default.clone());
        assert_eq!(output, "function f(a,b){return[a(),b()][0]}");

        let output = minify_compress_stable("function f(b){return[1,b()][0]}", default.clone());
        assert_eq!(output, "function f(b){return b(),1}");

        let output =
            minify_compress_stable("function f(a,b){return[a(),1,b()][1]}", default.clone());
        assert_eq!(output, "function f(a,b){return a(),b(),1}");

        let output = minify_compress_stable("function f(a){return[a(),1,2][0]}", default.clone());
        assert_eq!(output, "function f(a){return a()}");

        let output = minify_compress_stable("function f(){return[10,20][\"1\"]}", default.clone());
        assert_eq!(output, "function f(){return 20}");

        let output = minify_compress_stable("function f(){return[10,20][-0]}", default.clone());
        assert_eq!(output, "function f(){return 10}");

        let output = minify_compress_stable("function f(){return[10,20][\"01\"]}", default.clone());
        assert_eq!(output, "function f(){return[10,20][\"01\"]}");

        let output = minify_compress_stable("function f(){return[10,20][\"-0\"]}", default.clone());
        assert_eq!(output, "function f(){return[10,20][\"-0\"]}");

        let output = minify_compress_stable("function f(){return[,1][0]}", default.clone());
        assert_eq!(output, "function f(){return[,1][0]}");

        let output = minify_compress_stable("function f(){return[,1][1]}", default.clone());
        assert_eq!(output, "function f(){return 1}");

        let output = minify_compress_stable("function f(a){return[...a,1][1]}", default.clone());
        assert_eq!(output, "function f(a){return[...a,1][1]}");

        let output = minify_compress_stable("function f(a){return[1,...a][0]}", default.clone());
        assert_eq!(output, "function f(a){return[1,...a][0]}");

        let output = minify_compress_stable("function f(){return[1][2]}", default.clone());
        assert_eq!(output, "function f(){return[1][2]}");

        let output = minify_compress_stable("function f(b){if([1,!!b][1])g()}", default.clone());
        assert_eq!(output, "function f(b){b&&g()}");

        let output = minify_compress_stable(
            "function f(b){const a=[1,!!b];if(a[1])g()}",
            default.clone(),
        );
        assert_eq!(output, "function f(b){b&&g()}");

        let output =
            minify_compress_stable("function f(){let x=g();return[x,1][1]}", default.clone());
        assert_eq!(output, "function f(){return g(),1}");

        let output = minify_compress_stable(
            "function f(p){var x=g();if(p)x=1;return[x,2][1]}",
            default.clone(),
        );
        assert_eq!(output, "function f(p){var x=g();return p&&(x=1),x,2}");

        let output = minify_compress_stable("function f(a){return[a,2][1]}", default.clone());
        assert_eq!(output, "function f(a){return 2}");

        let no_eval = CompressOptions {
            evaluate: false,
            ..CompressOptions::default()
        };
        let output = minify_compress_stable("function f(a,b){return[a(),b()][1]}", no_eval);
        assert_eq!(output, "function f(a,b){return[a(),b()][1]}");
    }

    #[test]
    fn object_literal_member_fold() {
        let default = CompressOptions::default();

        let output =
            minify_compress_stable("function f(){return { x: 1, y: 2 }.y}", default.clone());
        assert_eq!(output, "function f(){return 2}");

        let output = minify_compress_stable(
            "function f(){const o={x:1,y:2};return o.y}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return 2}");

        let output = minify_compress_stable("function f(a){return{x:a(),x:2}.x}", default.clone());
        assert_eq!(output, "function f(a){return a(),2}");

        let output = minify_compress_stable("function f(b){return{x:1,y:b()}.x}", default.clone());
        assert_eq!(output, "function f(b){return b(),1}");

        let output =
            minify_compress_stable("function f(a,b){return{x:a(),y:b()}.x}", default.clone());
        assert_eq!(output, "function f(a,b){return{x:a(),y:b()}.x}");

        let output = minify_compress_stable("function f(a){return{x:a(),y:2}.x}", default.clone());
        assert_eq!(output, "function f(a){return a()}");

        let output =
            minify_compress_stable("function f(){return{1.5:2}[\"1.5\"]}", default.clone());
        assert_eq!(output, "function f(){return 2}");

        let output = minify_compress_stable("function f(){return{[0/0]:3}[0/0]}", default.clone());
        assert_eq!(output, "function f(){return 3}");

        let output = minify_compress_stable(
            "function f(){return{get x(){return 1},x:2}.x}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return 2}");

        let output =
            minify_compress_stable("function f(){return{get x(){return 1}}.x}", default.clone());
        assert_eq!(output, "function f(){return{get x(){return 1}}.x}");

        let output =
            minify_compress_stable("function f(){return{x:1,set x(v){}}.x}", default.clone());
        assert_eq!(output, "function f(){return{x:1,set x(v){}}.x}");

        let output =
            minify_compress_stable("function f(p){return{__proto__:p,x:1}.x}", default.clone());
        assert_eq!(output, "function f(p){return{__proto__:p,x:1}.x}");

        let output = minify_compress_stable("function f(){return{x:1}.__proto__}", default.clone());
        assert_eq!(output, "function f(){return{x:1}.__proto__}");

        let output = minify_compress_stable("function f(){return{x:1}.toString}", default.clone());
        assert_eq!(output, "function f(){return{x:1}.toString}");

        let output = minify_compress_stable("function f(k){return{[k]:1,x:2}.x}", default.clone());
        assert_eq!(output, "function f(k){return{[k]:1,x:2}.x}");

        let output = minify_compress_stable("function f(o){return{...o,x:1}.x}", default.clone());
        assert_eq!(output, "function f(o){return{...o,x:1}.x}");

        let output = minify_compress_stable(
            "function f(){return{m(){return super.x}}.m}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return{m(){return super.x}}.m}");

        let output = minify_compress_stable(
            "function f(){return{x:(0,function(){})}.x}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return function(){}}");

        let no_eval = CompressOptions {
            evaluate: false,
            ..CompressOptions::default()
        };
        let output = minify_compress_stable("function f(){return{x:1,y:2}.y}", no_eval);
        assert_eq!(output, "function f(){return{x:1,y:2}.y}");
    }

    #[test]
    fn literal_member_fold_guards() {
        let default = CompressOptions::default();

        let output = minify_compress_stable("function f(fn){return[fn][0]()}", default.clone());
        assert_eq!(output, "function f(fn){return[fn][0]()}");

        let output = minify_compress_stable("function f(fn){return[fn][0]?.()}", default.clone());
        assert_eq!(output, "function f(fn){return[fn][0]?.()}");

        let output = minify_compress_stable("function f(g){return{g}.g()}", default.clone());
        assert_eq!(output, "function f(g){return{g}.g()}");

        let output = minify_compress_stable(
            "function f(){const o={m(){return this}};return o.m()}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return{m(){return this}}.m()}");

        let output = minify_compress_stable("function f(fn){return[fn][0]`x`}", default.clone());
        assert_eq!(output, "function f(fn){return[fn][0]`x`}");

        let output = minify_compress_stable("function f(g){return{g}.g`x`}", default.clone());
        assert_eq!(output, "function f(g){return{g}.g`x`}");

        let output = minify_compress_stable("function f(a){return delete[a][0]}", default.clone());
        assert_eq!(output, "function f(a){return delete[a][0]}");

        let output = minify_compress_stable("function f(){return delete{a:1}.a}", default.clone());
        assert_eq!(output, "function f(){return delete{a:1}.a}");

        let output = minify_compress_stable(
            "function f(){return typeof[undeclared][0]}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return typeof(0,undeclared)}");

        let output = minify_compress_stable(
            "function f(){return typeof{x:undeclared}.x}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return typeof(0,undeclared)}");

        let output = minify_compress_stable("function f(){return typeof[1][0]}", default.clone());
        assert_eq!(output, "function f(){return typeof 1}");

        let output = minify_compress_stable("function f(){return typeof[10][0]}", default.clone());
        assert_eq!(output, "function f(){return\"number\"}");

        let output = minify_compress_stable(
            "function f(){const g=[function(){}][0];return use(g),g.name}",
            default.clone(),
        );
        assert_eq!(
            output,
            "function f(){let g=(0,function(){});return use(g),g.name}"
        );

        let output = minify_compress_stable(
            "function f(){const g={x:function(){}}.x;return use(g),g.name}",
            default.clone(),
        );
        assert_eq!(
            output,
            "function f(){let g=(0,function(){});return use(g),g.name}"
        );

        let keep_names = CompressOptions {
            keep_fn_names: true,
            keep_class_names: true,
            ..CompressOptions::default()
        };
        let output =
            minify_compress_stable("function f(){return{x:function(){}}.x}", keep_names.clone());
        assert_eq!(output, "function f(){return{x:function(){}}.x}");

        let output =
            minify_compress_stable("function f(){return{x:class{}}.x}", keep_names.clone());
        assert_eq!(output, "function f(){return{x:class{}}.x}");

        let output = minify_compress_stable(
            "function f(r){return{Plugin:class{static{r(this)}},value:1}.value}",
            keep_names.clone(),
        );
        assert_eq!(
            output,
            "function f(r){return{Plugin:class{static{r(this)}},value:1}.value}"
        );

        let output = minify_compress_stable(
            "function f(r){return{value:1,Plugin:class{static{r(this)}}}.value}",
            keep_names.clone(),
        );
        assert_eq!(
            output,
            "function f(r){return{value:1,Plugin:class{static{r(this)}}}.value}"
        );

        let output = minify_compress_stable(
            "function f(){return{Plugin:class{},fn:function(){},value:1}.value}",
            keep_names.clone(),
        );
        assert_eq!(output, "function f(){return 1}");

        let output = minify_compress_stable(
            "function f(r){return[{Plugin:class{static{r(this)}}},1][1]}",
            keep_names.clone(),
        );
        assert_eq!(
            output,
            "function f(r){return{Plugin:class{static{r(this)}}},1}"
        );

        let keep_names_no_side_effects = CompressOptions {
            side_effects: false,
            ..keep_names
        };
        let output = minify_compress_stable(
            "function f(){return{fn:function(){},value:1}.value}",
            keep_names_no_side_effects,
        );
        assert_eq!(
            output,
            "function f(){return{fn:function(){},value:1}.value}"
        );
    }

    fn no_mangle() -> MinifierOptions {
        MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        }
    }

    #[test]
    fn iife_multi_read_inline() {
        let opts = no_mangle();
        let default = MinifierOptions::default();

        let out = minify_stable(
            "function f(a){return function(a){work(a);return read(a)}(a)}",
            &opts,
        );
        assert_eq!(out, "function f(a){return work(a),read(a)}");

        let out = minify_stable(
            "function f(a){return function(a){work(a);return read(a)}(a)}",
            &default,
        );
        assert_eq!(out, "function f(n){return work(n),read(n)}");

        let out = minify_stable(
            "function f(a){a=1;return function(b){work(b);return read(b)}(a)}",
            &opts,
        );
        assert_eq!(out, "function f(a){return(b=>(work(b),read(b)))(a=1)}");

        let out = minify_stable(
            "function f(){return function(a){work(a);return read(a)}(get())}",
            &opts,
        );
        assert_eq!(out, "function f(){return(a=>(work(a),read(a)))(get())}");

        let out = minify_stable(
            "function f(){return function(a){work(a);return read(a)}(1)}",
            &opts,
        );
        assert_eq!(out, "function f(){return work(1),read(1)}");

        let out = minify_stable(
            "function f(){return function(a){work(a);return read(a)}(\"a very long string literal here\")}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(){return(a=>(work(a),read(a)))(\"a very long string literal here\")}"
        );

        let out = minify_stable(
            "function f(){return function(p){return delete p}(1)}",
            &opts,
        );
        assert_eq!(out, "function f(){return(p=>delete p)(1)}");

        let out = minify_with_comments(
            "function f(a){return/*#__NOINLINE__*/function(a){work(a);return read(a)}(a)}",
        );
        assert!(out.contains("/*#__NOINLINE__*/"));
        assert!(out.contains("=>"));

        let out = minify_stable(
            "function f(a){void function(x){work(x);return x}(a)}",
            &opts,
        );
        assert_eq!(out, "function f(a){work(a)}");
    }

    #[test]
    fn wrapper_call_inlining() {
        let opts = no_mangle();

        let out = minify_stable(
            "function f(x,y){function id(a,b){return b}return use(id(x,y),id(y,x))}",
            &opts,
        );
        assert_eq!(out, "function f(x,y){return use(y,x)}");

        let out = minify_stable(
            "function f(x,y){function id(a,b){return b}return use(id(eff(),y),id(x,y))}",
            &opts,
        );
        assert_eq!(out, "function f(x,y){return use((eff(),y),y)}");

        let out = minify_stable(
            "function f(x,o){function id(a,b){return b}return use(id(x,o.m)(),id(x,o.n)())}",
            &opts,
        );
        assert_eq!(out, "function f(x,o){return use((0,o.m)(),(0,o.n)())}");

        let out = minify_stable(
            "function f(x,y){function id(a,b){return b}return[id,id(x,y)]}",
            &opts,
        );
        assert!(out.contains("function id(a,b)"));

        let out = minify_stable(
            "function f(y){function first(a,b){return a}return use(first(y,eff()),first(y,1))}",
            &opts,
        );
        assert!(out.contains("function first(a,b)"));

        let out = minify_stable(
            "function f(){function first(a,b){return a}return use(first(1,eff()),first(2,0))}",
            &opts,
        );
        assert_eq!(out, "function f(){return use((eff(),1),2)}");

        let out = minify_stable(
            "function f(){function twice(a){return a+a}function id(a){return a}return[id(twice(1),eff()),id(twice(2))]}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(){function twice(a){return a+a}return[(eff(),twice(1)),twice(2)]}"
        );

        let out = minify_stable(
            "function f(){function id(a){return a}return[id(NaN,eff()),id(Infinity,eff())]}",
            &opts,
        );
        assert_eq!(out, "function f(){return[(eff(),0/0),(eff(),1/0)]}");

        let out = minify_stable(
            "function f(x){function id(a,b){return b}return use(id(x),id(x,1))}",
            &opts,
        );
        assert_eq!(out, "function f(x){return use(void 0,1)}");

        let out = minify_stable("function f(){function c(){return 1}return c()+c()}", &opts);
        assert_eq!(out, "function f(){return 2}");

        let out = minify_stable(
            "function f(){function a(){return(b()|0)+64|0}function b(){return c()|0}function c(){return 2084}return[a(),a()]}",
            &opts,
        );
        assert_eq!(out, "function f(){return[2148,2148]}");

        let out = minify_stable(
            "function f(){function loop(){return loop()}return[loop(),loop()]}",
            &opts,
        );
        assert!(out.contains("function loop()"));

        let keep_names = MinifierOptions {
            compress: Some(CompressOptions {
                keep_fn_names: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let out = minify_stable(
            "function f(x){function id(a,b){return b}const g=id(x,()=>1),h=id(x,()=>2);return[g,g,h,h]}",
            &keep_names,
        );
        assert_eq!(
            out,
            "function f(x){let g=(0,()=>1),h=(0,()=>2);return[g,g,h,h]}"
        );

        let out = minify_with_comments(
            "function f(x,y){function id(a,b){return b}return use(/*#__NOINLINE__*/id(x,y),id(y,x))}",
        );
        assert!(out.contains("/*#__NOINLINE__*/"));
    }

    #[test]
    fn unused_call_arguments() {
        let opts = no_mangle();

        let out = minify_stable(
            "function f(x){function twice(a,b){return a+a}return twice(x,1)+twice(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function twice(a,b){return a+a}return twice(x)+twice(x)}"
        );

        let out = minify_stable(
            "function f(x){function twice(a,b){return a+a}return twice(x,eff())+twice(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function twice(a,b){return a+a}return twice(x,eff())+twice(x)}"
        );

        let out = minify_stable(
            "function f(x){function g(a,b=1){return a+a}return g(x,2)+g(x,3)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function g(a,b=1){return a+a}return g(x,2)+g(x,3)}"
        );

        let out = minify_stable(
            "function f(x){function g(a,{b}){return a+a}return g(x,1)+g(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function g(a,{b}){return a+a}return g(x,1)+g(x,2)}"
        );

        let out = minify_stable(
            "function f(x){function g(a,b){return a+arguments.length}return g(x,1)+g(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function g(a,b){return a+arguments.length}return g(x,1)+g(x,2)}"
        );

        let out = minify_stable(
            "function f(arr){function twice(a,b){return a+a}return twice(...arr,1)+twice(arr,...arr)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(arr){function twice(a,b){return a+a}return twice(...arr,1)+twice(arr,...arr)}"
        );

        let out = minify_stable(
            "function f(){function g(){return something()}function h(){return 1}return(0,g)(h)}",
            &opts,
        );
        assert_eq!(out, "function f(){return something()}");
    }

    #[test]
    fn iife_middle_parameters() {
        let no_arrows = MinifierOptions {
            compress: Some(CompressOptions {
                arrows: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let opts = no_mangle();

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c)}(first(),0,third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,c){return bind(a,c)}(first(),third())}"
        );

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c)}(first(),0,third())}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(){return((a,c)=>bind(a,c))(first(),third())}"
        );

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c)}(first(),eff(),third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,b,c){return bind(a,c)}(first(),eff(),third())}"
        );

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c,arguments.length)}(first(),0,third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,b,c){return bind(a,c,arguments.length)}(first(),0,third())}"
        );

        let out = minify_stable(
            "function f(list){return function(a,b,c){return bind(a,c)}(...list)}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(list){return function(a,b,c){return bind(a,c)}(...list)}"
        );

        let out = minify_stable(
            "function f(){return function(a,b=1,c){return bind(a,c)}(first(),0,third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,b=1,c){return bind(a,c)}(first(),0,third())}"
        );
    }

    #[test]
    fn arrow_iife_conversion() {
        let opts = no_mangle();
        let es5 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 5,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let es2016 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2016,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let es2017 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2017,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let out = minify_stable(
            "function f(value){return function(x){try{return read(x)}catch(error){return recover(error)}}(value)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(value){return(x=>{try{return read(x)}catch(error){return recover(error)}})(value)}"
        );

        let out = minify_stable(
            "function f(value){return function(x){try{return read(x)}catch(error){return recover(error)}}(value)}",
            &es5,
        );
        assert_eq!(
            out,
            "function f(value){return function(x){try{return read(x)}catch(error){return recover(error)}}(value)}"
        );

        let out = minify_stable("!function(){try{a()}catch(e){b(e)}}();", &opts);
        assert_eq!(out, "(()=>{try{a()}catch(e){b(e)}})();");

        let out = minify_stable(
            "function f(){return function(x){return this.v+x}(get())}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable(
            "function f(){return function(x){return arguments[0]+x}(get())}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable(
            "function f(){return function(){return new.target}()}",
            &opts,
        );
        assert!(out.contains("function()"));

        let out = minify_stable(
            "function f(){return function(x){return eval(x)}(get())}",
            &opts,
        );
        assert!(out.contains("function(x)"));

        let out = minify_stable("function f(){return function*(x){yield x}(get())}", &opts);
        assert!(out.contains("function*(x)"));

        let out = minify_stable(
            "function f(){return function g(x){return g(x)}(get())}",
            &opts,
        );
        assert!(out.contains("function g(x)"));

        let out = minify_stable(
            "function f(){return new(function(x){return{x}})(get())}",
            &opts,
        );
        assert!(out.contains("function(x)") && !out.contains("=>"));

        let out = minify_stable(
            "function f(){return function(a,a){try{return a}catch(e){return e}}(first(),second())}",
            &opts,
        );
        assert!(out.contains("function(a,a)"));

        let out = minify_stable(
            "function f(v){return async function(x){return await read(x)}(v)}",
            &es2016,
        );
        assert!(out.contains("async function(x)"));

        let out = minify_stable(
            "function f(v){return async function(x){return await read(x)}(v)}",
            &es2017,
        );
        assert_eq!(out, "function f(v){return(async x=>await read(x))(v)}");

        let out = minify_stable(
            "function f(v){return function(x){try{return function(){return this.a}}catch(e){return x}}(v)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(v){return(x=>{try{return function(){return this.a}}catch{return x}})(v)}"
        );

        let out = minify_stable(
            "function f(c){return c?(function g(){return{m:function(){return this.a}}})():null}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(c){return c?{m:function(){return this.a}}:null}"
        );
    }

    #[test]
    fn canonical_integer_property_keys() {
        let no_mangle = no_mangle();
        let no_properties = MinifierOptions {
            compress: Some(CompressOptions {
                properties: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let input = "function getStatus(handlers){return [{ \"404\": handlers[\"404\"] }, handlers[\"01\"]]}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function getStatus(handlers){return[{404:handlers[404]},handlers[\"01\"]]}"
        );

        let input = "x = { \"0\": a[\"0\"], \"9007199254740991\": a[\"9007199254740991\"] };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={0:a[0],9007199254740991:a[9007199254740991]};");

        let output = minify_stable("x = { \"01\": a[\"-0\"], \"+1\": a[\"1.0\"] };", &no_mangle);
        assert_eq!(output, "x={\"01\":a[\"-0\"],\"+1\":a[\"1.0\"]};");

        let output = minify_stable("x = { \"1e3\": a[\"9007199254740992\"] };", &no_mangle);
        assert_eq!(output, "x={\"1e3\":a[\"9007199254740992\"]};");

        let output = minify_stable("x = 1[\"0\"];", &no_mangle);
        assert_eq!(output, "x=1[0];");

        let output = minify_stable("class C { \"404\"() {} static \"0\" = 1; }", &no_mangle);
        assert_eq!(output, "class C{404(){}static 0=1}");

        let output = minify_stable("const { \"404\": v } = o;", &no_mangle);
        assert_eq!(output, "let{404:v}=o;");

        let output = minify_stable("x = { \"404\": a[\"404\"] };", &no_properties);
        assert_eq!(output, "x={\"404\":a[\"404\"]};");
    }

    #[test]
    fn computed_property_keys() {
        let no_mangle = no_mangle();
        let no_properties = MinifierOptions {
            compress: Some(CompressOptions {
                properties: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let input = r#"function makeRecord(value){return{["name"]:value,["__proto__"]:value}}"#;
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function makeRecord(value){return{name:value,[\"__proto__\"]:value}}"
        );

        let input = "x = { [\"na\" + \"me\"]: 1, [\"404\"]: 2, [\"a-b\"]: 3, [404]: 4 };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={name:1,404:2,\"a-b\":3,404:4};");

        let input = "x = { [\"__pro\" + \"to__\"]: a, get [\"__proto__\"]() { return 1; } };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={[\"__proto__\"]:a,get __proto__(){return 1}};");

        let input = "x = { [-1]: 1, [-0]: 2, [NaN]: 3, [Infinity]: 4 };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={[-1]:1,[-0]:2,[0/0]:3,[1/0]:4};");

        let input = "class C { [\"constructor\"]() {} static [\"prototype\"]() {} [\"#constructor\"]() {} static [\"#constructor\"]() {} [\"name\"]() {} static [\"404\"]() {} }";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "class C{[\"constructor\"](){}static[\"prototype\"](){}[\"#constructor\"](){}static[\"#constructor\"](){}name(){}static 404(){}}"
        );

        let input = "class C { [\"constructor\"] = 1; static [\"constructor\"] = 2; [\"#constructor\"] = 3; static [\"#constructor\"] = 4; static [\"prototype\"] = 5; [\"name\"] = 6; static [\"404\"] = 7; }";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "class C{[\"constructor\"]=1;static [\"constructor\"]=2;[\"#constructor\"]=3;static [\"#constructor\"]=4;static [\"prototype\"]=5;name=6;static 404=7}"
        );

        let input = "const { [\"name\"]: a, [\"404\"]: b, [\"__proto__\"]: c } = o;";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "let{name:a,404:b,__proto__:c}=o;");

        let output = minify_stable("x = { [\"name\"]: 1 };", &no_properties);
        assert_eq!(output, "x={[\"name\"]:1};");
    }

    #[test]
    fn object_shorthand() {
        let default = MinifierOptions::default();
        let no_mangle = no_mangle();
        let es5 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 5,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let mangle_only = MinifierOptions {
            compress: None,
            ..MinifierOptions::default()
        };

        let input = "function f(x){function id(x){return x}return {x:x,y:id(x)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x,y:x}}");

        let input = "function f(x){return { [\"x\"]: x, \"y\": y };}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x,y}}");

        let output = minify_stable("function f(x){let a = x; return { x: a };}", &no_mangle);
        assert_eq!(output, "function f(x){return{x}}");

        let input = "function f(x){let k = (0, \"x\"); return { [k]: x };}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x}}");

        let input = "function f(x){function make(k, v){return { [k]: v };}return make(\"x\", x);}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x}}");

        let output = minify_stable("x = { __proto__: __proto__ };", &no_mangle);
        assert_eq!(output, "x={__proto__:__proto__};");

        let output = minify_stable("x = { __proto__ };", &no_mangle);
        assert_eq!(output, "x={__proto__};");

        let input = "function f(x){function id(x){return x}return {x:x,y:id(x)}}";
        let output = minify_stable(input, &es5);
        assert_eq!(output, "function f(x){return{x:x,y:x}}");

        let output = minify_stable("x = { a };", &es5);
        assert_eq!(output, "x={a};");

        let output = minify_stable("function f(x){return { x: x };}", &default);
        assert_eq!(output, "function f(n){return{x:n}}");

        let output = minify_stable("function f(value){return { n: value };}", &default);
        assert_eq!(output, "function f(n){return{n}}");

        let input = "function f(value){return { n: value, value };}";
        let output = minify_stable(input, &mangle_only);
        assert_eq!(output, "function f(n){return{n:n,value:n}}");
    }
    #[test]
    fn numeric_and_string_identities() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){return x*1}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return 1*x}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return x/1}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return x-0}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return (x|0)*1}", &no_mangle);
        assert_eq!(output, "function f(x){return x|0}");

        let output = minify_stable("function f(x){return +(x|0)}", &no_mangle);
        assert_eq!(output, "function f(x){return x|0}");

        let output = minify_stable("function f(x){return +(+x)}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(a,b){return a+b-0}", &no_mangle);
        assert_eq!(output, "function f(a,b){return a+b-0}");

        let output = minify_stable("function f(x){return (x|0)*-1}", &no_mangle);
        assert_eq!(output, "function f(x){return-(x|0)}");

        let output = minify_stable("function f(x){return x*-1}", &no_mangle);
        assert_eq!(output, "function f(x){return x*-1}");

        let output = minify_stable("function f(x){return ''+typeof x}", &no_mangle);
        assert_eq!(output, "function f(x){return typeof x}");

        let output = minify_stable("function f(x){return `${x}`+''}", &no_mangle);
        assert_eq!(output, "function f(x){return`${x}`}");

        let output = minify_stable("function f(x){return ''+x}", &no_mangle);
        assert_eq!(output, "function f(x){return\"\"+x}");
    }

    #[test]
    fn block_unwrap_module_declarations() {
        let no_mangle = no_mangle();

        let output = minify_stable("a: { export default class C {} }", &no_mangle);
        assert_eq!(output, "a:{export default class C{}}");

        let output = minify_stable("a: { export const x = 1; }", &no_mangle);
        assert_eq!(output, "a:{export const x=1}");
    }

    #[test]
    fn switch_and_try_simplification() {
        let no_mangle = no_mangle();

        let output = minify_stable(
            "function f(x){switch(x){case 1:a();break;default:}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){x===1&&a()}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:a();break;case 2:}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){x===1&&a()}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:case 2:default:a()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){a()}");

        let output = minify_stable("function f(x){switch(x){}}", &no_mangle);
        assert_eq!(output, "function f(x){}");

        let output = minify_stable("function f(){switch(g()){}}", &no_mangle);
        assert_eq!(output, "function f(){g()}");

        let output = minify_stable("function f(){switch(g()){default:a()}}", &no_mangle);
        assert_eq!(output, "function f(){g(),a()}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:if(y)break;a()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){switch(x){case 1:if(y)break;a()}}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:default:a();break;case 1:b()}}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:default:a();break;case 1:b()}}"
        );

        let input = "function f(x){switch(x){default:return 2;case 1:}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){if(x!==1)return 2}");

        let no_conditionals = MinifierOptions {
            compress: Some(CompressOptions {
                conditionals: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let output = minify_stable(input, &no_conditionals);
        assert_eq!(output, "function f(x){switch(x){default:return 2;case 1:}}");

        let input = "function f(x){switch(x){case'a':return 1;default:return 2}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return x===\"a\"?1:2}");

        let input = "function f(x){switch(x){case 1:a();break;default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){x===1?a():b()}");

        let input = "function f(x){switch(x){default:b();break;case 1:a()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){x===1?a():b()}");

        let input = "function f(x){switch(x){case 1:a();default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){switch(x){case 1:a();default:b()}}");

        let input = "function f(x){switch(x){case 1:if(y)break;a();break;default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:if(y)break;a();break;default:b()}}"
        );

        let input = "function f(x){switch(x){case 1:case 2:a()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){x!==1&&x!==2||a()}");

        let input = "function f(){switch(g()){case 1:case 2:a()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){switch(g()){case 1:case 2:a()}}");

        let output = minify_stable(
            "function f(){var x=g();switch(x){case 1:case 2:hit()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){var x=g();x!==1&&x!==2||hit()}");

        let output = minify_stable(
            "(function(x){switch(x){case 1:case 2:hit()}})(2)",
            &no_mangle,
        );
        assert_eq!(output, "hit();");

        let output = minify_stable(
            "(function(x){switch(x){case 1:case 2:hit()}})(g())",
            &no_mangle,
        );
        assert_eq!(output, "(x=>{x!==1&&x!==2||hit()})(g());");

        let input = "function f(){switch(1){case 0:a();break;case 1:b();break;default:c()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){b()}");

        let input = "function f(){switch(2){case 0:a();break;case 1:b();break;default:c()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){c()}");

        let input = "function f(){switch(1){case 0:a();break;case 1:b();case 2:c()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){b(),c()}");

        let input = "function f(){switch(1){case 0:var v=1;case 1:use(v)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(){switch(1){case 0:var v=1;case 1:use(v)}}"
        );

        let input = "function f(){switch(0){case 0:return()=>v;case 1:let v=1}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(){switch(0){case 0:return()=>v;case 1:let v=1}}"
        );

        let input = "function f(){switch(NaN){case NaN:a();break;default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){b()}");

        let input = "function f(x){switch(log(x)){default:let x=next();use(x);use(x)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){log(x);{let x=next();use(x),use(x)}}");

        let input = "function f(x){switch(0){case(g=()=>x),0:let x=1;use(x)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(x){switch(0){case g=()=>x,0:let x=1;use(x)}}"
        );

        let input = "function f(x){switch(x){case 1:return-1;default:return-1}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return-1}");

        let output = minify_stable("function f(){try{a()}finally{}}", &no_mangle);
        assert_eq!(output, "function f(){a()}");

        let output = minify_stable("function f(){try{a()}catch(e){b(e)}finally{}}", &no_mangle);
        assert_eq!(output, "function f(){try{a()}catch(e){b(e)}}");

        let output = minify_stable("function f(){try{}catch(e){b(e)}finally{c()}}", &no_mangle);
        assert_eq!(output, "function f(){c()}");

        let output = minify_stable("function f(){try{}catch(e){b(e)}}", &no_mangle);
        assert_eq!(output, "function f(){}");

        let output = minify_stable("function f(){try{}catch(e){var x=1}return x}", &no_mangle);
        assert_eq!(output, "function f(){try{}catch{var x=1}return x}");
    }

    #[test]
    fn empty_class_elements() {
        let no_mangle = no_mangle();

        let output = minify_stable("class A{constructor(){}m(){}}", &no_mangle);
        assert_eq!(output, "class A{m(){}}");

        let output = minify_stable("class A{constructor(x){}m(){}}", &no_mangle);
        assert_eq!(output, "class A{constructor(x){}m(){}}");

        let output = minify_stable("class A extends B{constructor(){}}", &no_mangle);
        assert_eq!(output, "class A extends B{constructor(){}}");

        let output = minify_stable("class A{static{}m(){}}", &no_mangle);
        assert_eq!(output, "class A{m(){}}");

        let output = minify_stable("class A{static{side()}m(){}}", &no_mangle);
        assert_eq!(output, "class A{static{side()}m(){}}");
    }

    #[test]
    fn throw_conditionals_tail_void_and_computed_member_ternary() {
        let no_mangle = no_mangle();

        let input = "function f(a){if(a)throw Error('a');else throw Error('b')}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(a){throw a?Error(\"a\"):Error(\"b\")}");

        let output = minify_stable("function f(a){if(a)throw x;throw y}", &no_mangle);
        assert_eq!(output, "function f(a){throw a?x:y}");

        let output = minify_stable("function f(){return void side()}", &no_mangle);
        assert_eq!(output, "function f(){side()}");

        let output = minify_stable("async function* f(){return void side()}", &no_mangle);
        assert_eq!(output, "async function*f(){return void side()}");

        let input = "function f(c,i,j){const x=get();return c?x[i]:x[j]}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(c,i,j){return get()[c?i:j]}");

        let output = minify_stable("function f(c,i,j){return c?this[i]:this[j]}", &no_mangle);
        assert_eq!(output, "function f(c,i,j){return this[c?i:j]}");

        let input = "function f(c,i,j){const x=get();return (c?x[i]:x[j])()}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(c,i,j){let x=get();return(c?x[i]:x[j])()}"
        );

        let input = "function f(c,i,j){const x=get();return delete (c?x[i]:x[j])}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(c,i,j){let x=get();return delete(c?x[i]:x[j])}"
        );
    }

    #[test]
    fn logical_flattening_and_typeof_nullish() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(a,b,c,d){return a&&(b&&(c&&d))}", &no_mangle);
        assert_eq!(output, "function f(a,b,c,d){return a&&b&&c&&d}");

        let output = minify_stable("function f(a,b,c){return a||(b||c)}", &no_mangle);
        assert_eq!(output, "function f(a,b,c){return a||b||c}");

        let output = minify_stable("function f(a,b,c){return a??(b??c)}", &no_mangle);
        assert_eq!(output, "function f(a,b,c){return a??b??c}");

        let input = "function f(x){return typeof x==='undefined'||x===null}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return x==null}");

        let input = "function f(x){return x!==null&&typeof x!=='undefined'}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return x!=null}");

        let input = "function f(a,x){return a||typeof x==='undefined'||x===null}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(a,x){return a||x==null}");

        let input = "function f(){return typeof g==='undefined'||g===null}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){return\"u\"<typeof g||g===null}");
    }

    #[test]
    fn typeof_scoped_bindings() {
        let no_mangle = no_mangle();
        let typeofs_only = MinifierOptions {
            compress: Some(CompressOptions {
                typeofs: true,
                ..CompressOptions::disabled()
            }),
            mangle: None,
        };

        let output = minify_stable(
            "function f(){var x;return()=>typeof x==='undefined'}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){var x;return()=>x===void 0}");

        let output = minify_stable(
            "function f(){var x;class C{static{use(typeof x==='undefined')}}return C}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(){var x;class C{static{use(x===void 0)}}return C}"
        );

        let output = minify_stable(
            "function f(a=1){var x;return[a,typeof x==='undefined']}",
            &no_mangle,
        );
        assert_eq!(output, "function f(a=1){var x;return[a,x===void 0]}");

        let output = minify_stable(
            "function g(){function h(a){return typeof a==='undefined'}function f(){var x;return h(x)}return f}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function g(){return function(){var x;return x===void 0}}"
        );

        let output = minify_stable(
            "function f(){var x;return typeof x==='undefined'}",
            &typeofs_only,
        );
        assert_eq!(output, "function f(){var x;return x===void 0}");
    }
    #[test]
    fn drop_undefined_defaults_and_let_inits() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){let{a=void 0,b=1}=x;return[a,b]}", &no_mangle);
        assert_eq!(output, "function f(x){let{a,b=1}=x;return[a,b]}");

        let output = minify_stable(
            "function f(x){let[a=undefined,[b=void 0]=void 0]=x;return[a,b]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){let[a,[b]]=x;return[a,b]}");

        let output = minify_stable("function f(x){let a;({a=void 0}=x);return a}", &no_mangle);
        assert_eq!(output, "function f(x){let a;return{a}=x,a}");

        let output = minify_stable("function f({a=void 0}){return a}", &no_mangle);
        assert_eq!(output, "function f({a}){return a}");

        let output = minify_stable("function f(a=void 0){return a}", &no_mangle);
        assert_eq!(output, "function f(a=void 0){return a}");

        let output = minify_stable("function f(x){let{a=void g()}=x;return a}", &no_mangle);
        assert_eq!(output, "function f(x){let{a=void g()}=x;return a}");

        let output = minify_stable("function f(x){let a=void 0;if(x)a=1;return a}", &no_mangle);
        assert_eq!(output, "function f(x){let a;return x&&(a=1),a}");

        let output = minify_stable(
            "function f(x){for(let i=0;i<2;i++){var a=void 0;if(x)a=1;use(a)}}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(x){for(let i=0;i<2;i++){var a=void 0;x&&(a=1),use(a)}}"
        );

        let output = minify_stable("export const a=void 0;export let b=void 0;", &no_mangle);
        assert_eq!(output, "export const a=void 0;export let b;");
    }

    #[test]
    fn conditional_wrapper_factoring() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(c,a,b){return c?a.length:b.length}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return(c?a:b).length}");

        let output = minify_stable("function f(c,a,b){return c?a.x:b.x}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return c?a.x:b.x}");

        let output = minify_stable("function f(c,a,b){return c?a[0]:b[0]}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return(c?a:b)[0]}");

        let output = minify_stable("function f(c,a,b){return(c?a.fn:b.fn)()}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return(c?a.fn:b.fn)()}");

        let output = minify_stable(
            "function f(c,a,b){return delete(c?a.foo:b.foo)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,a,b){return delete(c?a.foo:b.foo)}");

        let output = minify_stable(
            "class B extends A{m(c,b){return c?super.foo:b.foo}}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "class B extends A{m(c,b){return c?super.foo:b.foo}}"
        );

        let output = minify_stable(
            "function f(c,a,b){function g(x){return x}return c?g(a):g(b)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,a,b){return c?a:b}");

        let output = minify_stable("function f(c,g,a,b){return c?g(a):g(b)}", &no_mangle);
        assert_eq!(output, "function f(c,g,a,b){return g(c?a:b)}");

        let output = minify_stable("function f(c,g,x,a,b){return c?g(x,a):g(x,b)}", &no_mangle);
        assert_eq!(output, "function f(c,g,x,a,b){return g(x,c?a:b)}");

        let output = minify_stable(
            "function f(c,g,a,b){return c?g(h(),a):g(h(),b)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,g,a,b){return c?g(h(),a):g(h(),b)}");

        let output = minify_stable(
            "function f(c,g,a,b){return c?g(a,h()):g(b,h())}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,g,a,b){return g(c?a:b,h())}");

        let output = minify_stable("function f(c,a,b){return c?u(a):u(b)}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return c?u(a):u(b)}");

        let output = minify_stable(
            "function f(c,a,b,x,y){return c?a.run(x,y):b.run(x,y)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,a,b,x,y){return(c?a:b).run(x,y)}");

        let output = minify_stable(
            "function f(c,F,a,b){return c?new F(a):new F(b)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,F,a,b){return new F(c?a:b)}");

        let output = minify_stable("function f(r,e){r===1?e+='a':e+='b';return e}", &no_mangle);
        assert_eq!(output, "function f(r,e){return e+=r===1?\"a\":\"b\"}");

        let output = minify_stable(
            "function f(r,e){r!=null?e+='a':e+='b';return e}",
            &no_mangle,
        );
        assert_eq!(output, "function f(r,e){return e+=r!=null?\"a\":\"b\"}");
    }
    #[test]
    fn bool_cmp_int32_duplicate_logical_and_string_template() {
        let no_mangle = no_mangle();

        let output = minify_stable(
            "function f(a,B){return(a instanceof B)===false}",
            &no_mangle,
        );
        assert_eq!(output, "function f(a,B){return!(a instanceof B)}");

        let output = minify_stable("function f(a,B){return(a instanceof B)==true}", &no_mangle);
        assert_eq!(output, "function f(a,B){return a instanceof B}");

        let output = minify_stable("function f(x){return!!x==!0}", &no_mangle);
        assert_eq!(output, "function f(x){return!!x}");

        let output = minify_stable("function f(x){return x===true}", &no_mangle);
        assert_eq!(output, "function f(x){return x===!0}");

        let output = minify_stable("function f(x){return(x&255)>>0}", &no_mangle);
        assert_eq!(output, "function f(x){return x&255}");

        let output = minify_stable("function f(x){return x&65535|0}", &no_mangle);
        assert_eq!(output, "function f(x){return x&65535}");

        let output = minify_stable("function f(x){return(x>>>1)|0}", &no_mangle);
        assert_eq!(output, "function f(x){return x>>>1}");

        let output = minify_stable("function f(x){return(x>>>0)|0}", &no_mangle);
        assert_eq!(output, "function f(x){return x>>>0|0}");

        let output = minify_stable("function f(x,y){return(x&y)|0}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x&y|0}");

        let output = minify_stable("function f(x){return x&&x}", &no_mangle);
        assert_eq!(output, "function f(x){return x}");

        let output = minify_stable("function f(x){return x||x}", &no_mangle);
        assert_eq!(output, "function f(x){return x}");

        let output = minify_stable("function f(a,x){return a&&x&&x}", &no_mangle);
        assert_eq!(output, "function f(a,x){return a&&x}");

        let output = minify_stable("function f(){return g&&g}", &no_mangle);
        assert_eq!(output, "function f(){return g&&g}");

        let output = minify_stable("function f(x){return delete(x&&x)}", &no_mangle);
        assert_eq!(output, "function f(x){return delete(0,x)}");

        let output = minify_stable("function f(x){return`${typeof x}`}", &no_mangle);
        assert_eq!(output, "function f(x){return typeof x}");

        let output = minify_stable("function f(x){return`${x}`}", &no_mangle);
        assert_eq!(output, "function f(x){return`${x}`}");
    }

    #[test]
    fn void_body_iife_inlining() {
        let no_mangle = no_mangle();

        let output = minify_stable("(() => { a(); b(); })();", &no_mangle);
        assert_eq!(output, "a(),b();");

        let output = minify_stable("(function(x) { a(x); b(x); })(1);", &no_mangle);
        assert_eq!(output, "a(1),b(1);");

        let output = minify_stable("(() => {})();", &no_mangle);
        assert_eq!(output, "");

        let output = minify_stable("var x = (() => {})();", &no_mangle);
        assert_eq!(output, "var x=void 0;");

        let output = minify_stable("var x = (() => { a(); })();", &no_mangle);
        assert_eq!(output, "var x=void a();");

        let output = minify_stable("var x = (() => { 1; })();", &no_mangle);
        assert_eq!(output, "var x=void 0;");

        let output = minify_stable("function f(){return (()=>{a();b();})();}", &no_mangle);
        assert_eq!(output, "function f(){a(),b()}");

        let output = minify_script_stable("(() => { 'use strict'; a(); })();", &no_mangle);
        assert_eq!(output, "(()=>{\"use strict\";a()})();");

        let output = minify_stable("(function() { a(this); })();", &no_mangle);
        assert_eq!(output, "!function(){a(this)}();");

        let output = minify_stable(
            "(() => { return c--, c--, void c.toString(); })();",
            &no_mangle,
        );
        assert_eq!(output, "c--,c--,c.toString();");

        let output = minify_stable("/* @__PURE__ */ (function() { a(); })();", &no_mangle);
        assert_eq!(output, "");
    }

    #[test]
    fn return_void_tail_guards() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(a){if(a)return void g();h()}", &no_mangle);
        assert_eq!(output, "function f(a){a?g():h()}");

        let output = minify_stable("function f(a){if(a){x();return void g()}h()}", &no_mangle);
        assert_eq!(output, "function f(a){a?(x(),g()):h()}");

        let output = minify_stable("async function*f(a){if(a)return void g();h()}", &no_mangle);
        assert_eq!(output, "async function*f(a){if(a)return void g();h()}");
    }

    #[test]
    fn literal_spread_flattening() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(a,b){return[1,...[a,b],...[],2]}", &no_mangle);
        assert_eq!(output, "function f(a,b){return[1,a,b,2]}");

        let output = minify_stable("function f(){return[...[1,,2]]}", &no_mangle);
        assert_eq!(output, "function f(){return[...[1,,2]]}");

        let output = minify_stable("function f(a,b){return g(1,...[a,b],...[])}", &no_mangle);
        assert_eq!(output, "function f(a,b){return g(1,a,b)}");

        let output = minify_stable("function f(a){return new C(...[a,2])}", &no_mangle);
        assert_eq!(output, "function f(a){return new C(a,2)}");

        let output = minify_stable("function f(){return g(...[,],1)}", &no_mangle);
        assert_eq!(output, "function f(){return g(...[,],1)}");

        let output = minify_stable(
            "Array.prototype[Symbol.iterator]=h;function f(a){return[...[a]]}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(a){return[...[a]]}Array.prototype[Symbol.iterator]=h;"
        );

        let output = minify_stable(
            "function f(x){return{...{},a:1,...{b:2,...x},...null,...void 0,...!0,...1}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){return{a:1,b:2,...x}}");

        let output = minify_stable("function f(){return{...'ab'}}", &no_mangle);
        assert_eq!(output, "function f(){return{...\"ab\"}}");

        let output = minify_stable("function f(){return{...void g()}}", &no_mangle);
        assert_eq!(output, "function f(){return{...void g()}}");

        let output = minify_stable("function f(){return{...{get a(){return 1}}}}", &no_mangle);
        assert_eq!(output, "function f(){return{...{get a(){return 1}}}}");

        let output = minify_stable("function f(p){return{...{__proto__:p}}}", &no_mangle);
        assert_eq!(output, "function f(p){return{...{__proto__:p}}}");

        let output = minify_stable("function f(p){return{...{['__proto__']:p}}}", &no_mangle);
        assert_eq!(output, "function f(p){return{[\"__proto__\"]:p}}");

        let output = minify_stable("function f(){return{...{m(){return super.x}}}}", &no_mangle);
        assert_eq!(output, "function f(){return{...{m(){return super.x}}}}");
    }

    #[test]
    fn self_assignments() {
        let no_mangle = no_mangle();
        let es2015 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2015,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let es2021 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2021,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let no_eval = MinifierOptions {
            compress: Some(CompressOptions {
                evaluate: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let output = minify_stable("function f(x,y){x=x+y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x+=y}");

        let output = minify_stable("function f(x){x=x|0;return x}", &no_mangle);
        assert_eq!(output, "function f(x){return x|=0}");

        let output = minify_stable("function f(x){x=x>>>0;return x}", &no_mangle);
        assert_eq!(output, "function f(x){return x>>>=0}");

        let output = minify_stable("function f(x,y){x=x-y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x-=y}");

        let output = minify_stable("function f(x,y){x=x*y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x*=y}");

        let output = minify_stable("function f(x,y){x=x/y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x/=y}");

        let output = minify_stable("function f(x,y){x=x%y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x%=y}");

        let output = minify_stable("function f(x,y){x=x<<y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x<<=y}");

        let output = minify_stable("function f(x,y){x=x>>y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x>>=y}");

        let output = minify_stable("function f(x,y){x=x&y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x&=y}");

        let output = minify_stable("function f(x,y){x=x^y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x^=y}");

        let output = minify_stable("function f(x,y){x=x**y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x**=y}");

        let output = minify_stable("function f(x,y){x=x**y;return x}", &es2015);
        assert_eq!(output, "function f(x,y){return x=x**y}");

        let output = minify_stable("function f(x,y){x=x+y;return x}", &no_eval);
        assert_eq!(output, "function f(x,y){return x=x+y}");

        let output = minify_stable("function f(){g=g+1;return g}", &no_mangle);
        assert_eq!(output, "function f(){return g=g+1,g}");

        let output = minify_stable("function f(x,y){eval('');x=x+y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return eval(\"\"),x=x+y,x}");

        let output = minify_stable("function f(x,y){x=y+x;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x=y+x}");

        let output = minify_stable("function f(x,y){x=x||y;return x}", &es2021);
        assert_eq!(output, "function f(x,y){return x||=y}");

        let output = minify_stable("function f(x,y){x=x&&y;return x}", &es2021);
        assert_eq!(output, "function f(x,y){return x&&=y}");

        let output = minify_stable("function f(x,y){x=x??y;return x}", &es2021);
        assert_eq!(output, "function f(x,y){return x??=y}");

        let output = minify_stable("function f(x,y){x=x||y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x=x||y}");

        let output = minify_stable("function f(y){const x=1;x=x||y;return x}", &es2021);
        assert_eq!(output, "function f(y){const x=1;return x=x||y,x}");

        let output = minify_stable("function f(x){x=x||function(){};return x}", &es2021);
        assert_eq!(output, "function f(x){return x=x||function(){}}");

        let output = minify_stable("function f(){g=g||1;return g}", &es2021);
        assert_eq!(output, "function f(){return g=g||1,g}");
    }
}
