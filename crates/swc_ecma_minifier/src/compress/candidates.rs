//! Upfront semantic analysis and candidate planning (`Candidates::build`).
//!
//! Runs semantic analysis once before compression traversal to plan global
//! replacements, fixed-point unused removal and constant inlining,
//! `collapse_vars` read/write pairs, IIFE inlining, and name/property mangling
//! in a single pass.
//!
//! ```js
//! // Before
//! function f(x) {
//!   const base = 10;
//!   const unused = base + 1;
//!   const value = compute(x);
//!   return value + base;
//! }
//!
//! // After
//! function f(x) {
//!   return compute(x) + 10;
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArrowFunctionBodyData, Ast, AstCtx, BindingPatternData, ForStatementLeftData,
    FormalParameterItemData, FormalParameterPatternData, FormalParameters, NodeId, NodeKind,
    NodeKindData, ScopeId, SourceType, SymbolId, VariableDeclaration, VariableDeclarator,
    VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    AnalyzeOptions, Declaration, Semantic, SymbolFlags, analyze,
    scope::{ScopeFlags, ScopeKind},
};

use super::{
    builtins, calls,
    collapse::{self, Collapse},
    declarations,
    defines::{self, Defines},
    iife,
    inline::MovedFunctions,
    modern,
    order::{CONTAINER_BIT, Extent, TreeOrder},
    parameters,
    reduce::{self, Constant, Declarations, Reduction},
};
use crate::{
    CompressOptions, MangleOptions,
    dynamic::DynamicScopes,
    id_set::IdSet,
    mangle::Renames,
    mangle_props::PropertyRenames,
    node_flags::{
        EXPR_COLLAPSE_ASSIGNABLE, EXPR_COLLAPSE_CAPTURED, EXPR_COLLAPSE_STABLE, EXPR_LOCAL_REF,
        EXPR_PURE_READ, EXPR_REPLACED, EXPR_STABLE_BASE, NodeFlags,
    },
};

const SCOPE_ID_MASK: u32 = (1 << 26) - 1;
const SCOPE_ID_NONE: u32 = SCOPE_ID_MASK;
const SCOPE_MODE_SHIFT: u32 = 30;
const SCOPE_MODE_MASK: u32 = 0b11 << SCOPE_MODE_SHIFT;
const SCOPE_MODE_ANY: u32 = 0 << SCOPE_MODE_SHIFT;
const SCOPE_MODE_VAR: u32 = 1 << SCOPE_MODE_SHIFT;
const SCOPE_MODE_BOUNDARY: u32 = 2 << SCOPE_MODE_SHIFT;

/// Compact 8-byte per-symbol rule for fused reference-flag stamping.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct SymRefRule {
    /// Packed bytes:
    /// - byte 0: `read_bits` (unconditional read-only bits)
    /// - byte 1: `write_bits` (`EXPR_LOCAL_REF | EXPR_COLLAPSE_ASSIGNABLE`)
    /// - byte 2: `same_bits` (conditional pass bits)
    /// - byte 3: `diff_bits` (conditional fail bits: `EXPR_COLLAPSE_CAPTURED` or `0`)
    bits: u32,
    /// Top 2 bits: `SCOPE_MODE_*`; low 26 bits: target `ScopeId` index or
    /// `SCOPE_ID_NONE`.
    scope_rule: u32,
}

impl SymRefRule {
    const PURE_MASK: u32 = (EXPR_PURE_READ as u32) | ((EXPR_PURE_READ as u32) << 16);
    const COLLAPSE_STABLE_MASK: u32 = ((EXPR_COLLAPSE_STABLE | EXPR_STABLE_BASE) as u32)
        | (((EXPR_COLLAPSE_STABLE | EXPR_STABLE_BASE) as u32) << 16);

    #[inline(always)]
    fn pack(read_bits: u8, write_bits: u8, same_bits: u8, diff_bits: u8, scope_rule: u32) -> Self {
        Self {
            bits: u32::from(read_bits)
                | (u32::from(write_bits) << 8)
                | (u32::from(same_bits) << 16)
                | (u32::from(diff_bits) << 24),
            scope_rule,
        }
    }

    #[inline(always)]
    fn clear_pure(&mut self) {
        self.bits &= !Self::PURE_MASK;
    }

    #[inline(always)]
    fn has_pure(self) -> bool {
        self.bits & Self::PURE_MASK != 0
    }

    #[inline(always)]
    fn clear_param_collapse_stable(&mut self) {
        self.bits &= !Self::COLLAPSE_STABLE_MASK;
    }
}

/// Computes the `EXPR_PURE_READ` rule for a multi-declaration symbol excluded
/// from the single-declaration fast path.
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn pure_rule_multi_decl(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    scope_info: &ScopeInfo,
    dynamic: &DynamicScopes,
    starts: &mut ParameterStarts<'_>,
    sym_id: SymbolId,
    sym_flags: SymbolFlags,
    has_dynamic: bool,
    drop_fn_expr_names: bool,
) -> (SymRefRule, u32) {
    if !is_initialized(sym_flags)
        || (drop_fn_expr_names && sym_flags.contains(SymbolFlags::FUNCTION_EXPRESSION))
    {
        return (SymRefRule::default(), 0);
    }
    let mut param_scope = None;
    for decl_id in semantic.declaration_ids(sym_id) {
        let declaration = semantic.declaration(decl_id);
        if (has_dynamic && dynamic.is_visible(declaration.scope))
            || (declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                && scope_info.is_global(declaration.scope))
        {
            return (SymRefRule::default(), 0);
        }
        if param_scope.is_none()
            && declaration
                .flags
                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
        {
            param_scope = Some(declaration.scope);
        }
    }
    let start = match param_scope {
        Some(scope) => match starts.get(ast, semantic, scope) {
            Some(start) => start,
            None => return (SymRefRule::default(), 0),
        },
        None => {
            if sym_flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR) {
                return (SymRefRule::default(), 0);
            }
            0
        }
    };
    if start == 0 {
        (SymRefRule::pack(EXPR_PURE_READ, 0, 0, 0, SCOPE_MODE_ANY), 0)
    } else {
        (
            SymRefRule::pack(0, 0, EXPR_PURE_READ, 0, SCOPE_MODE_ANY),
            start,
        )
    }
}

/// Clears collapse stability flags for parameter symbols of functions whose
/// resolved `arguments` binding was discovered during Pass A.
#[cold]
#[inline(never)]
fn clear_resolved_arguments_params(
    semantic: &Semantic<'_>,
    own_arguments: &IdSet<NodeId>,
    sym_rules: &mut [SymRefRule],
) {
    for (sym_id, &flags) in semantic.symbol_flags_slice().iter_enumerated() {
        if !flags.contains(SymbolFlags::PARAMETER) || sym_rules[sym_id.index()].bits == 0 {
            continue;
        }
        let decl = semantic.declaration(semantic.symbol_declaration(sym_id));
        if decl.flags.contains(SymbolFlags::PARAMETER)
            && own_arguments.contains(semantic.scope(decl.scope).node)
        {
            sym_rules[sym_id.index()].clear_param_collapse_stable();
        }
    }
}

#[inline(always)]
fn stamp_one_no_order(
    reference: swc_next_ecma_semantic::Reference,
    symbol: SymbolId,
    scopes: &[ScopeEntryInfo],
    sym_rules: &[SymRefRule],
    slice: &mut [u8],
    written_mask: &mut u8,
) {
    let rule = sym_rules[symbol.index()];
    let pack = rule.bits;
    let read_base = pack as u8;
    let write_bits = (pack >> 8) as u8;
    let same_bits = (pack >> 16) as u8;
    let diff_bits = (pack >> 24) as u8;
    let ref_fn = scopes[reference.scope.index()].fn_and_flags & SCOPE_ID_MASK;
    let decl_fn = rule.scope_rule & SCOPE_ID_MASK;
    let same = (ref_fn == SCOPE_ID_NONE) | (ref_fn == decl_fn);
    let read_bits = read_base | if same { same_bits } else { diff_bits };
    let other_bits = if reference.flags.is_write() {
        write_bits
    } else {
        write_bits & EXPR_LOCAL_REF
    };
    let bits = if reference.flags.is_read_only() {
        read_bits
    } else {
        other_bits
    };
    if bits != 0 {
        slice[reference.node.index()] |= bits;
        *written_mask |= bits;
    }
}

/// Fused sequential reference-flag stamping and AST identifier renaming when no
/// symbol needs a `TreeOrder` start check or block-scoped boundary check.
fn stamp_and_rename_no_order(
    ast: &mut Ast<'_>,
    semantic: &Semantic<'_>,
    renames: &Renames,
    scope_info: &ScopeInfo,
    sym_rules: &[SymRefRule],
    slice: &mut [u8],
) -> u8 {
    let scopes = scope_info.entries.as_slice();
    let mut written_mask: u8 = 0;
    if renames.is_empty() {
        for entry in semantic.iter_references() {
            if let Some(symbol) = entry.reference.symbol {
                stamp_one_no_order(
                    entry.reference,
                    symbol,
                    scopes,
                    sym_rules,
                    slice,
                    &mut written_mask,
                );
            }
        }
        return written_mask;
    }
    renames.apply_declarations(ast, semantic);
    let (slots, names) = renames.slots_and_names(semantic);
    for entry in semantic.iter_references() {
        if let Some(symbol) = entry.reference.symbol {
            stamp_one_no_order(
                entry.reference,
                symbol,
                scopes,
                sym_rules,
                slice,
                &mut written_mask,
            );
            Renames::apply_reference(ast, entry.reference, symbol, slots, names);
        }
    }
    renames.apply_exports_if_any(ast);
    written_mask
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn stamp_one_with_order(
    reference: swc_next_ecma_semantic::Reference,
    symbol: SymbolId,
    scopes: &[ScopeEntryInfo],
    order: &TreeOrder,
    leaf_starts: &[u32],
    sym_rules: &[SymRefRule],
    min_starts: &[u32],
    slice: &mut [u8],
    written_mask: &mut u8,
) {
    let sym_idx = symbol.index();
    let rule = sym_rules[sym_idx];
    let min_start = min_starts[sym_idx];
    let pack = rule.bits;
    let read_base = pack as u8;
    let write_bits = (pack >> 8) as u8;
    let same_bits = (pack >> 16) as u8;
    let diff_bits = (pack >> 24) as u8;
    let mode = rule.scope_rule & SCOPE_MODE_MASK;
    let target_scope = rule.scope_rule & SCOPE_ID_MASK;
    let scope_entry = scopes[reference.scope.index()];
    let ref_fn = scope_entry.fn_and_flags & SCOPE_ID_MASK;
    let ref_boundary = scope_entry.boundary;
    let is_boundary = mode == SCOPE_MODE_BOUNDARY;
    let encl = if is_boundary { ref_boundary } else { ref_fn };
    let scope_match = (encl == target_scope) | (!is_boundary & (encl == SCOPE_ID_NONE));
    let scope_ok = (mode == SCOPE_MODE_ANY) | scope_match;
    let node_idx = reference.node.index();
    let raw = leaf_starts.get(node_idx).copied().unwrap_or(0);
    let node_start = if raw < CONTAINER_BIT {
        raw
    } else {
        order.start(reference.node)
    };
    let pass = scope_ok & (node_start >= min_start);
    let read_bits = read_base | if pass { same_bits } else { diff_bits };
    let other_bits = if reference.flags.is_write() {
        write_bits
    } else {
        write_bits & EXPR_LOCAL_REF
    };
    let bits = if reference.flags.is_read_only() {
        read_bits
    } else {
        other_bits
    };
    if bits != 0 {
        slice[node_idx] |= bits;
        *written_mask |= bits;
    }
}

/// Branchless fused sequential reference-flag stamping and AST identifier
/// renaming when at least one symbol uses a `TreeOrder` start check or
/// block-scoped boundary check (`let`/`const` or complex parameters).
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn stamp_and_rename_with_order(
    ast: &mut Ast<'_>,
    semantic: &Semantic<'_>,
    renames: &Renames,
    scope_info: &ScopeInfo,
    order: &TreeOrder,
    sym_rules: &[SymRefRule],
    min_starts: &[u32],
    slice: &mut [u8],
) -> u8 {
    assert_eq!(sym_rules.len(), min_starts.len());
    let scopes = scope_info.entries.as_slice();
    let leaf_starts = order.leaf_starts();
    let mut written_mask: u8 = 0;
    if renames.is_empty() {
        for entry in semantic.iter_references() {
            if let Some(symbol) = entry.reference.symbol {
                stamp_one_with_order(
                    entry.reference,
                    symbol,
                    scopes,
                    order,
                    leaf_starts,
                    sym_rules,
                    min_starts,
                    slice,
                    &mut written_mask,
                );
            }
        }
        return written_mask;
    }
    renames.apply_declarations(ast, semantic);
    let (slots, names) = renames.slots_and_names(semantic);
    for entry in semantic.iter_references() {
        if let Some(symbol) = entry.reference.symbol {
            stamp_one_with_order(
                entry.reference,
                symbol,
                scopes,
                order,
                leaf_starts,
                sym_rules,
                min_starts,
                slice,
                &mut written_mask,
            );
            Renames::apply_reference(ast, entry.reference, symbol, slots, names);
        }
    }
    renames.apply_exports_if_any(ast);
    written_mask
}

#[allow(clippy::too_many_arguments)]
#[cold]
#[inline(never)]
fn rescan_after_eval<'a>(
    ast: &'a Ast<'a>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    options: &CompressOptions,
    defines: &Defines<'_>,
    collapse_enabled: bool,
    track_globals: bool,
    candidates: &mut Candidates,
    collapse: &mut Option<collapse::Builder<'a>>,
    constructor_reads: &mut Vec<(NodeId, u8)>,
    written_constructors: &mut u32,
    math_candidates: &mut Vec<NodeId>,
    math_written: &mut bool,
    console: &mut IdSet<NodeId>,
    chain_roots: &mut IdSet<NodeId>,
) {
    let has_define_names = !defines.names.is_empty();
    let has_define_chains = !defines.chains.is_empty();
    let has_defines = has_define_names || has_define_chains;
    candidates.collections = IdSet::default();
    for &node in candidates.globals.keys() {
        candidates.flags.clear_replaced(node);
    }
    candidates.globals.clear();
    candidates.collapse = Collapse::default();
    constructor_reads.clear();
    *written_constructors = 0;
    math_candidates.clear();
    *math_written = false;
    *console = IdSet::default();
    *chain_roots = IdSet::default();
    *collapse = collapse_enabled.then(|| collapse::Builder::new(track_globals));
    let ref_names = semantic.reference_names();
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        let read_only = reference.flags.is_read_only();
        if reference.flags.is_read()
            && dynamic.shadows(reference.scope)
            && let Some(collapse) = collapse.as_ref()
        {
            collapse.record_dynamic(reference.node, &mut candidates.collapse);
        }
        if reference.symbol.is_some() {
            continue;
        }
        let ref_name = ref_names[entry.id];
        let name_len = ref_name.len() as usize;
        if !has_defines && !(3..=17).contains(&name_len) {
            continue;
        }
        let name = ast.get_utf8(ref_name);
        let first = name.as_bytes().first().copied().unwrap_or(0);
        if !has_defines
            && !first.is_ascii_uppercase()
            && !matches!(first, b'a' | b'c' | b'i' | b'p' | b'u')
        {
            continue;
        }
        if first.is_ascii_uppercase()
            && let Some(collapse) = collapse.as_mut()
        {
            collapse.record_unresolved(ast, dynamic, reference, name);
        }
        if options.pristine_globals
            && (5..=17).contains(&name_len)
            && (first.is_ascii_uppercase() || matches!(first, b'i' | b'p'))
            && let Some(index) = builtins::constructor_index(name.as_bytes())
        {
            if reference.flags.is_write() {
                *written_constructors |= 1u32 << index;
            } else if !dynamic.shadows(reference.scope)
                && ast.node_kind(reference.node) == NodeKind::IdentifierReference
            {
                constructor_reads.push((reference.node, index as u8));
            }
        }
        if read_only && !dynamic.shadows(reference.scope) {
            if options.drop_console && name_len == 7 && name == "console" {
                console.insert(reference.node);
            }
            if has_define_chains && defines.is_chain_root(name) {
                chain_roots.insert(reference.node);
            }
            let global = if has_define_names && let Some(&constant) = defines.names.get(name) {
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
            candidates.flags.set_replaced(reference.node);
        }
    }
}

/// Compact map from reference `NodeId` to `SymbolId` for resolved references
/// whose lookup cannot run user code or change between reads.
///
/// Populated in `semantic.iter_references()` order (typically already sorted by
/// `NodeId`) and queried only on the rare conditional and logical-assignment
/// candidates, avoiding both hash-table overhead and a full-AST dense array.
#[derive(Default)]
pub(super) struct StableBindings {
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

    fn apply_aliases(
        &mut self,
        alias_reads: &[reduce::AliasedRead],
        stable_symbols: &IdSet<SymbolId>,
    ) {
        if self.entries.is_empty() || alias_reads.is_empty() {
            return;
        }
        let mut drop_nodes = IdSet::default();
        let mut any_dropped = false;
        for &aliased in alias_reads {
            if let Ok(index) = self
                .entries
                .binary_search_by_key(&aliased.node, |&(id, _)| id)
            {
                if stable_symbols.contains(aliased.target) {
                    self.entries[index].1 = aliased.target;
                } else {
                    drop_nodes.insert(aliased.node);
                    any_dropped = true;
                }
            }
        }
        if any_dropped {
            self.entries.retain(|&(node, _)| !drop_nodes.contains(node));
        }
    }
}

/// Compact map from reference `NodeId` to binding `NodeId` for reads of
/// unwritten function-local `var` bindings in scopes that can reach a `typeof`.
#[derive(Default)]
pub(super) struct TypeofBindings {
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

struct TypeofAliases<'a> {
    removed_symbols: &'a IdSet<SymbolId>,
    alias_removed_refs: &'a IdSet<swc_next_ecma_semantic::ReferenceId>,
    alias_target_reads: &'a FxHashMap<SymbolId, Vec<swc_next_ecma_semantic::ReferenceId>>,
}

#[allow(clippy::too_many_arguments)]
fn collect_typeof_symbol(
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    not_read_only: &IdSet<SymbolId>,
    aliases: &TypeofAliases<'_>,
    root_program: NodeId,
    symbol_id: SymbolId,
    reads: &mut Vec<(NodeId, NodeId)>,
) {
    if aliases.removed_symbols.contains(symbol_id)
        || !semantic
            .symbol_flags(symbol_id)
            .contains(SymbolFlags::FUNCTION_SCOPED_VAR)
    {
        return;
    }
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
            .any(|id| semantic.symbol_flags(id).contains(SymbolFlags::CATCH_VAR))
    {
        return;
    }
    if not_read_only.contains(symbol_id)
        && uses
            .iter()
            .any(|&id| semantic.reference(id).flags.is_write())
    {
        return;
    }
    for &id in uses {
        if aliases.alias_removed_refs.contains(id) {
            continue;
        }
        let reference = semantic.reference(id);
        if reference.symbol == Some(symbol_id) {
            reads.push((reference.node, declaration.node));
        }
    }
    if let Some(extra) = aliases.alias_target_reads.get(&symbol_id) {
        for &id in extra {
            reads.push((semantic.reference(id).node, declaration.node));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_typeof_var(
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    not_read_only: &IdSet<SymbolId>,
    aliases: &TypeofAliases<'_>,
    declarations: &Declarations,
    catch_linked: Option<&IdSet<SymbolId>>,
    symbol_id: SymbolId,
    binding_id: NodeId,
    in_scope: impl Fn(ScopeId) -> bool,
    reads: &mut Vec<(NodeId, NodeId)>,
) {
    if aliases.removed_symbols.contains(symbol_id) {
        return;
    }
    let mut decls = semantic.declarations(symbol_id);
    let (Some(declaration), None) = (decls.next(), decls.next()) else {
        return;
    };
    if declaration.node != binding_id
        || declaration.flags != SymbolFlags::FUNCTION_SCOPED_VAR
        || !in_scope(declaration.scope)
    {
        return;
    }
    let uses = semantic.uses(symbol_id);
    if uses.is_empty() {
        return;
    }
    if not_read_only.contains(symbol_id)
        && uses
            .iter()
            .any(|&id| semantic.reference(id).flags.is_write())
    {
        return;
    }
    if !dynamic.is_empty() && dynamic.is_visible(declaration.scope) {
        return;
    }
    if declarations.statement(symbol_id, binding_id).is_none() {
        return;
    }
    let is_catch_linked = catch_linked.is_some_and(|set| set.contains(symbol_id));
    debug_assert_eq!(is_catch_linked, has_linked_catch_var(semantic, symbol_id));
    if is_catch_linked {
        return;
    }
    for &id in uses {
        if aliases.alias_removed_refs.contains(id) {
            continue;
        }
        let reference = semantic.reference(id);
        if reference.symbol == Some(symbol_id) {
            reads.push((reference.node, binding_id));
        }
    }
    if let Some(extra) = aliases.alias_target_reads.get(&symbol_id) {
        for &id in extra {
            reads.push((semantic.reference(id).node, binding_id));
        }
    }
}

#[inline]
fn in_outermost_loop(outermost_loops: &[Extent], cursor: &mut usize, extent: Extent) -> bool {
    let mut i = *cursor;
    if i < outermost_loops.len() && outermost_loops[i].start <= extent.start {
        while i + 1 < outermost_loops.len() && outermost_loops[i + 1].start <= extent.start {
            i += 1;
        }
        *cursor = i;
        return outermost_loops[i].contains(extent);
    }
    if i == 0 {
        return false;
    }
    if outermost_loops[i - 1].end <= extent.start {
        return false;
    }
    let index = outermost_loops.partition_point(|loop_extent| loop_extent.start <= extent.start);
    index > 0 && outermost_loops[index - 1].contains(extent)
}

#[derive(Default)]
pub(super) struct Candidates {
    /// Resolved references whose lookup cannot run user code or change between reads.
    pub(super) stable_bindings: StableBindings,
    /// Symbols in `stable_bindings` that cannot be mutated after initialization,
    /// so repeated reads across arbitrary code (getters, calls) yield the same value.
    pub(super) immutable_bindings: IdSet<SymbolId>,
    /// Symbols in `stable_bindings` whose binding can be written without
    /// throwing `TypeError` (excludes `const`, `import`, class names, and
    /// named function expressions).
    pub(super) writable_bindings: IdSet<SymbolId>,
    pub(super) nullish_rewrites: FxHashMap<NodeId, modern::NullishRewrite>,
    /// The constant that replaces each read of a global name or property
    /// chain.
    pub(super) globals: FxHashMap<NodeId, Constant>,
    pub(super) typeofs: TypeofBindings,
    /// Packed per-node analysis flags consolidated into one byte per node.
    pub(super) flags: NodeFlags,
    /// Tight 1-bit-per-node filter for `IdentifierReference` fast-path actions
    /// (`moved` uses or `replaced` globals/inlined constants), kept at 1 bit/node
    /// so hot traversal scans stay L2-resident on large files.
    pub(super) ident_action: IdSet<NodeId>,
    /// Reads of the global constructors in `builtins::constructor_index` that
    /// no binding, assignment, `eval`, or `with` statement can change.
    pub(super) constructors: IdSet<NodeId>,
    /// Unresolved reads of the global constructors that
    /// `builtins::is_collection` accepts, with a target of ES2015 or later,
    /// and without a direct `eval`, a `with` statement, or a define of the
    /// name. `pristine_globals` assumes that the program does not modify
    /// these constructors.
    pub(super) collections: IdSet<NodeId>,
    /// Number of AST nodes present when `Declarations::scan` ran, or `0` if
    /// the scan did not run.
    pub(super) scanned_nodes: usize,
    /// Reads of the global `Math` object that no binding, assignment, property
    /// mutation, `eval`, or `with` statement can change.
    pub(super) math_reads: IdSet<NodeId>,
    pub(super) has_math_reads: bool,
    /// Whether the program mentions `String.prototype`, so that the string
    /// methods may not be the built-in ones.
    pub(super) string_prototype_used: bool,
    /// Whether static methods on the global `Number` object (such as
    /// `Number.isNaN`) are unshadowed and unpatched.
    pub(super) number_static_safe: bool,
    /// Whether static methods on the global `String` object (such as
    /// `String.fromCharCode`) are unshadowed and unpatched.
    pub(super) string_static_safe: bool,
    /// Whether the program mentions `Array.prototype`, so that array methods
    /// may not be the built-in ones.
    pub(super) array_prototype_used: bool,
    /// Assignments to dead bindings or their properties, replaced with their values.
    pub(super) dropped_writes: IdSet<NodeId>,
    /// Classes that their heritage or computed keys keep; see `reduce::keeps_class`.
    pub(super) kept_classes: IdSet<NodeId>,
    /// The constant that replaces each read of an inlined binding.
    pub(super) inlined: FxHashMap<NodeId, Constant>,
    /// Reads of eliminated `this` aliases that become `this`.
    pub(super) this_reads: IdSet<NodeId>,
    /// Whether `EXPR_REPLACED` contains any `MemberExpression` nodes (from chain
    /// `defines`), so `MemberExpression` traversal can skip `flags` probes
    /// in the common case.
    pub(super) has_replaced_members: bool,
    /// The parameters that each function keeps, by function node.
    pub(super) parameters: FxHashMap<NodeId, parameters::Kept>,
    /// The arguments that each call keeps after trimming unused pure trailing
    /// arguments and middle IIFE arguments, by call node.
    pub(super) trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
    /// Direct calls to trivial local wrapper functions to inline,
    /// by call node.
    pub(super) wrapper_calls: FxHashMap<NodeId, reduce::WrapperBody>,
    /// Single-use functions that move to their use.
    pub(super) moved: MovedFunctions,
    /// Local references that write a value which the binding may not hold
    /// after the write; see `holds_written_value`.
    pub(super) lossy_writes: IdSet<NodeId>,
    /// Calls and chains that `drop_console` replaces with `void 0`.
    pub(super) dropped_calls: IdSet<NodeId>,
    /// Branches whose tests the analysis found constant, with whether the
    /// first branch is kept; see `Reduction::branches`. The traversal
    /// removes the other branch even when it cannot fold the test itself,
    /// because the analysis already counts the reads there as removed.
    pub(super) branches: FxHashMap<NodeId, bool>,
    /// Keys of `branches` whose tests have side effects to keep; see
    /// `Reduction::kept_tests`.
    pub(super) kept_tests: IdSet<NodeId>,
    /// Calls of `pure_funcs`, found before their callees are renamed.
    pub(super) pure_calls: IdSet<NodeId>,
    /// Functions whose calls become their values; see `iife`.
    pub(super) inline: iife::Inline,
    /// Statements after a jump that the traversal removes; see
    /// `Reduction::unreachable`.
    pub(super) unreachable: IdSet<NodeId>,
    pub(super) collapse: Collapse,
    pub(super) property_renames: PropertyRenames,
}

impl Candidates {
    pub(super) fn build(
        ast: &mut AstCtx<'_>,
        options: &CompressOptions,
        mangle: Option<&MangleOptions>,
    ) -> Self {
        let mut candidates = Self::default();
        if !options.global_defs
            && !options.booleans
            && !options.collapse_vars
            && !options.comparisons
            && !options.conditionals
            && !options.const_to_let
            && !options.evaluate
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
        // Start with `with` scopes only; direct `eval` references are detected
        // during the main reference/symbol scans to avoid an extra full scan
        // over `semantic.reference_names` on eval-free inputs.
        let mut dynamic = DynamicScopes::from_with_scopes(&semantic);
        if let Some(mangle) = mangle {
            crate::mangle_private::rename(
                ast,
                &semantic,
                mangle.keep_fn_names,
                mangle.keep_class_names,
                &mangle.reserved,
            );
            if let Some(props) = &mangle.props {
                let keep_names = (mangle.keep_fn_names, mangle.keep_class_names);
                candidates.property_renames = PropertyRenames::build(ast, props, keep_names);
            }
        }
        let track_math = options.pristine_globals && (options.evaluate || options.target >= 2016);
        // Unused `Object.keys` calls; see `builtins::listed_object`.
        let track_unused_calls = options.pristine_globals && options.side_effects;
        let mut track_globals = (options.collapse_vars || track_math || track_unused_calls)
            && options.pristine_globals
            && dynamic.is_empty();
        let track_collapse = options.collapse_vars || options.conditionals;
        // Removing empty collections; see `builtins::is_collection`. A
        // direct `eval` or a `with` statement can bind any name, and ES5
        // runtimes can lack these ES2015 constructors.
        let track_collections =
            options.pristine_globals && options.target >= 2015 && dynamic.is_empty();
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
        let node_count = ast.node_count();
        candidates.flags = NodeFlags::with_initial_len(node_count);
        let (mut declarations, order) = if positions {
            Declarations::scan(ast, &semantic, options, track_globals)
        } else {
            Default::default()
        };
        for id in declarations.complex_params.drain(..) {
            candidates.flags.set_complex_params(id);
        }
        candidates.scanned_nodes = if positions { node_count } else { 0 };
        let scope_info = ScopeInfo::build(
            ast,
            &semantic,
            options.directives,
            track_collapse,
            positions.then_some(&declarations),
            &mut candidates.flags,
            &mut candidates.kept_classes,
        );
        let symbol_count = semantic.symbol_count();
        let collapse_enabled = track_collapse;
        let mut collapse =
            (track_collapse || track_unused_calls).then(|| collapse::Builder::new(track_globals));
        let mut starts =
            ParameterStarts::new(&order, scope_info.len(), &declarations.parameter_ends);
        let root_program = ast.root_program().node_id();
        let is_module = ast.source_type() == SourceType::Module;
        let track_stable = options.conditionals && options.target >= 2020;
        let track_immutable = options.conditionals && options.target >= 2021;
        let track_catch_params = options.unused && options.target >= 2019;
        let find_arguments = options.collapse_vars
            || options.conditionals
            || options.reduce_vars
            || options.reduce_funcs
            || options.iife_params
            || options.side_effects
            || !options.keep_fargs
            || track_immutable;
        let outermost_loops = if track_stable && track_immutable && !declarations.loops.is_empty() {
            let mut outermost: Vec<Extent> = Vec::new();
            let mut last_end = 0u32;
            for &loop_extent in &declarations.loops {
                if loop_extent.start >= last_end {
                    outermost.push(loop_extent);
                    last_end = loop_extent.end;
                }
            }
            debug_assert!(
                outermost
                    .windows(2)
                    .all(|pair| pair[0].end <= pair[1].start)
            );
            outermost
        } else {
            Vec::new()
        };
        let prealloc_symbols = symbol_count >= 64;
        let collect_pure = options.side_effects && symbol_count > 0;
        // `join_vars` moves property assignments only into local objects.
        let track_local_refs_opt = options.booleans
            || options.conditionals
            || options.comparisons
            || options.evaluate
            || (options.join_vars && options.sequences && options.pristine_globals);
        let build_ref_rules =
            (track_local_refs_opt || collapse_enabled || collect_pure) && symbol_count > 0;
        let track_written = collapse_enabled || options.const_to_let || track_immutable;
        let check_lossy_writes = track_local_refs_opt && options.comparisons;
        let check_global_var_lossy = options.top_level && !is_module;
        let check_module_consts = is_module && options.const_to_let;

        // Constructor names that the program assigns.
        let mut written_constructors = 0u32;
        let mut constructor_reads: Vec<(NodeId, u8)> = Vec::new();
        let mut math_written = false;
        let mut math_candidates = Vec::new();
        let defines = Defines::new(ast, &options.defines);
        let has_define_names = !defines.names.is_empty();
        let has_define_chains = !defines.chains.is_empty();
        let has_defines = has_define_names || has_define_chains;
        let mut console = IdSet::default();
        let mut chain_roots = IdSet::default();
        // Symbols with a use that does not only read them, such as a write.
        let mut not_read_only = if prealloc_symbols {
            IdSet::with_capacity(symbol_count)
        } else {
            IdSet::default()
        };
        // Symbols with at least one write reference.
        let mut written_symbols = if prealloc_symbols && track_written {
            IdSet::with_capacity(symbol_count)
        } else {
            IdSet::default()
        };
        let mut has_written_symbols = false;
        let mut module_ident_name_symbols = IdSet::default();
        let mut has_module_ident_names = false;
        let mut lossy_write_candidates: Vec<(SymbolId, NodeId)> = Vec::new();
        // Functions whose own `arguments` object is referenced.
        let mut own_arguments = IdSet::default();
        let mut has_own_arguments = false;

        let mut has_dynamic = !dynamic.is_empty();
        let mut has_eval_ref = false;
        let mut any_replaced = false;
        let mut ref_flags = build_ref_rules.then(|| candidates.flags.bulk_mut(node_count, 0));
        let ref_names = semantic.reference_names();
        for entry in semantic.iter_references() {
            let reference = entry.reference;
            let read_only = reference.flags.is_read_only();
            if has_dynamic
                && reference.flags.is_read()
                && dynamic.shadows(reference.scope)
                && let Some(collapse) = &collapse
            {
                collapse.record_dynamic(reference.node, &mut candidates.collapse);
            }
            match reference.symbol {
                Some(symbol) => {
                    if !read_only {
                        not_read_only.insert(symbol);
                        if reference.flags.is_write() {
                            if track_written {
                                written_symbols.insert(symbol);
                                has_written_symbols = true;
                            }
                        } else if check_module_consts
                            && semantic
                                .symbol_flags(symbol)
                                .contains(SymbolFlags::CONST_VAR)
                            && ast.node_kind(reference.node) == NodeKind::IdentifierName
                        {
                            module_ident_name_symbols.insert(symbol);
                            has_module_ident_names = true;
                        }
                        if check_lossy_writes {
                            let sym_flags = semantic.symbol_flags(symbol);
                            let maybe_lossy = sym_flags.contains(SymbolFlags::FUNCTION_EXPRESSION)
                                || (check_global_var_lossy
                                    && sym_flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                                    && !holds_written_value(&semantic, symbol));
                            if maybe_lossy {
                                lossy_write_candidates.push((symbol, reference.node));
                            }
                        }
                    } else if check_module_consts
                        && semantic
                            .symbol_flags(symbol)
                            .contains(SymbolFlags::CONST_VAR)
                        && ast.node_kind(reference.node) == NodeKind::IdentifierName
                    {
                        module_ident_name_symbols.insert(symbol);
                        has_module_ident_names = true;
                    }
                }
                None => {
                    let ref_name = ref_names[entry.id];
                    let name_len = ref_name.len() as usize;
                    let mut name_cache: Option<&str> = None;
                    // Only `collapse_vars` reads the unassigned globals.
                    if options.collapse_vars
                        && !has_dynamic
                        && let Some(collapse) = &mut collapse
                    {
                        let name = ast.get_utf8(ref_name);
                        name_cache = Some(name);
                        collapse.record_global(ast, &dynamic, reference, name);
                    }
                    if !has_defines && !(3..=17).contains(&name_len) {
                        continue;
                    }
                    let name = name_cache.unwrap_or_else(|| ast.get_utf8(ref_name));
                    let first = name.as_bytes().first().copied().unwrap_or(0);
                    if !has_defines
                        && !first.is_ascii_uppercase()
                        && !matches!(first, b'a' | b'c' | b'e' | b'i' | b'p' | b'u')
                    {
                        continue;
                    }
                    if name_len == 4 && first == b'e' && reference.flags.is_read() && name == "eval"
                    {
                        has_eval_ref = true;
                    }
                    if find_arguments && name_len == 9 && name == "arguments" {
                        has_own_arguments |=
                            add_own_arguments(ast, &semantic, reference.scope, &mut own_arguments);
                    }
                    if first.is_ascii_uppercase()
                        && let Some(collapse) = &mut collapse
                    {
                        collapse.record_unresolved(ast, &dynamic, reference, name);
                    }
                    if options.pristine_globals
                        && (5..=17).contains(&name_len)
                        && (first.is_ascii_uppercase() || matches!(first, b'i' | b'p'))
                        && let Some(index) = builtins::constructor_index(name.as_bytes())
                    {
                        if reference.flags.is_write() {
                            written_constructors |= 1u32 << index;
                        } else if (!has_dynamic || !dynamic.shadows(reference.scope))
                            && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                        {
                            constructor_reads.push((reference.node, index as u8));
                        }
                    }
                    if track_collections
                        && read_only
                        && matches!(name_len, 3 | 7)
                        && builtins::is_collection(name.as_bytes())
                        && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                        // A define replaces the constructor.
                        && !(has_define_names && defines.names.contains_key(name))
                    {
                        candidates.collections.insert(reference.node);
                    }
                    if track_math && !has_dynamic && name_len == 4 && name == "Math" {
                        if reference.flags.is_write() {
                            math_written = true;
                        } else if ast.node_kind(reference.node) == NodeKind::IdentifierReference {
                            math_candidates.push(reference.node);
                        }
                    }
                    if read_only && (!has_dynamic || !dynamic.shadows(reference.scope)) {
                        if options.drop_console && name_len == 7 && name == "console" {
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
                        if let Some(slice) = ref_flags.as_deref_mut() {
                            slice[reference.node.index()] |= EXPR_REPLACED;
                            any_replaced = true;
                        }
                    }
                }
            }
        }
        let had_ref_flags = ref_flags.is_some();
        if any_replaced {
            candidates.flags.mark_expr_present(EXPR_REPLACED);
        } else if !had_ref_flags && !candidates.globals.is_empty() {
            for &node in candidates.globals.keys() {
                candidates.flags.set_replaced(node);
            }
        }
        // Check for a local binding named `eval` that is read.
        if !has_eval_ref {
            has_eval_ref = semantic
                .symbol_names()
                .iter_enumerated()
                .any(|(sym, &name)| {
                    name.len() == 4
                        && ast.get_wtf8(name).as_bytes() == b"eval"
                        && semantic
                            .uses(sym)
                            .iter()
                            .any(|&id| semantic.reference(id).flags.is_read())
                });
        }
        if has_eval_ref && dynamic.collect_eval_calls(ast, &semantic) {
            // Direct `eval` call found: refresh dynamic/unresolved tracking.
            has_dynamic = !dynamic.is_empty();
            track_globals = (options.collapse_vars || track_math || track_unused_calls)
                && options.pristine_globals
                && !has_dynamic;
            rescan_after_eval(
                ast,
                &semantic,
                &dynamic,
                options,
                &defines,
                track_collapse || track_unused_calls,
                track_globals,
                &mut candidates,
                &mut collapse,
                &mut constructor_reads,
                &mut written_constructors,
                &mut math_candidates,
                &mut math_written,
                &mut console,
                &mut chain_roots,
            );
        }

        let mut stable_symbols = if prealloc_symbols && track_stable {
            IdSet::with_capacity(symbol_count)
        } else {
            IdSet::default()
        };
        if prealloc_symbols && track_stable && track_immutable {
            candidates.writable_bindings = IdSet::with_capacity(symbol_count);
            candidates.immutable_bindings = IdSet::with_capacity(symbol_count);
        }
        let mut stable_ref_count = 0usize;
        let mut in_function = if prealloc_symbols {
            IdSet::with_capacity(symbol_count)
        } else {
            IdSet::default()
        };
        let mut has_in_function = false;
        let drop_fn_expr_names = options.unused && !options.keep_fn_names;
        let track_stable_bases = options.conditionals;
        let mut stack_rules = [SymRefRule::default(); 8];
        let mut heap_rules = Vec::new();
        let sym_rules: &mut [SymRefRule] = if !build_ref_rules {
            &mut []
        } else if symbol_count <= stack_rules.len() {
            &mut stack_rules[..symbol_count]
        } else {
            heap_rules.resize(symbol_count, SymRefRule::default());
            &mut heap_rules
        };
        let mut min_starts: Vec<u32> = Vec::new();
        let mut any_rule = false;
        let mut has_resolved_arguments = false;
        // Top-level `const` bindings that other code can see, whose reads
        // can still take their value.
        let mut exposed_consts = Vec::new();
        // The bindings of `catch` clauses that are identifiers, which are
        // removed when they are unused.
        let mut catch_params = IdSet::default();
        // Used names of function and class expressions.
        let mut expression_names = Vec::new();
        // Unused `let` and `const` bindings, which stay when they keep a
        // function in a nested block from binding its name in the enclosing
        // function.
        let mut unused_lexical = Vec::new();
        // Parameter symbols that are candidates for `immutable_bindings` once
        // `own_arguments` is known.
        let mut immutable_params = Vec::new();
        // Precompute symbols linked to a `CATCH_VAR` from the recorded catch
        // scopes so the main symbol scan avoids per-symbol hash lookups in
        // `semantic.linked_symbols`.
        let mut catch_linked = IdSet::default();
        let mut has_catch_linked = false;
        if positions && !declarations.catch_scopes.is_empty() {
            for &scope in &declarations.catch_scopes {
                for sym in semantic.bindings(scope) {
                    if semantic.symbol_flags(sym).contains(SymbolFlags::CATCH_VAR) {
                        let mut linked = semantic.linked_symbols(sym);
                        let first = linked.next();
                        if let Some(second) = linked.next() {
                            if !has_catch_linked {
                                catch_linked.grow_to(symbol_count);
                                has_catch_linked = true;
                            }
                            if let Some(first) = first {
                                catch_linked.insert(first);
                            }
                            catch_linked.insert(second);
                            for id in linked {
                                catch_linked.insert(id);
                            }
                        }
                    }
                }
            }
        }
        let mut loop_cursor = 0usize;
        for (sym_id, &flags) in semantic.symbol_flags_slice().iter_enumerated() {
            let uses = semantic.uses(sym_id);
            if find_arguments && !uses.is_empty() {
                let name = semantic.symbol_name(sym_id);
                if name.len() == 9 && ast.get_wtf8(name).as_bytes() == b"arguments" {
                    for &id in uses {
                        let reference = semantic.reference(id);
                        if reference.symbol == Some(sym_id)
                            && add_own_arguments(
                                ast,
                                &semantic,
                                reference.scope,
                                &mut own_arguments,
                            )
                        {
                            has_own_arguments = true;
                            has_resolved_arguments = true;
                        }
                    }
                }
            }
            let mut decls = semantic.declarations(sym_id);
            let has_multiple_decls = decls.len() > 1;
            let first_decl = decls.next();
            if positions && flags.contains(SymbolFlags::FUNCTION) {
                declarations.record_block_function(
                    ast,
                    &semantic,
                    &scope_info,
                    sym_id,
                    flags,
                    first_decl,
                    has_multiple_decls,
                );
            }
            let is_dynamic = has_dynamic
                && first_decl.is_some_and(|decl| {
                    dynamic.is_visible(decl.scope)
                        || (has_multiple_decls && decls.any(|d| dynamic.is_visible(d.scope)))
                });
            if options.const_to_let && flags.contains(SymbolFlags::CONST_VAR) {
                let has_kept_ref = !uses.is_empty()
                    && ((has_written_symbols && written_symbols.contains(sym_id))
                        || (has_module_ident_names && module_ident_name_symbols.contains(sym_id)));
                declarations::classify_const(
                    &semantic,
                    &scope_info,
                    sym_id,
                    flags,
                    is_dynamic,
                    is_module,
                    first_decl,
                    has_multiple_decls,
                    has_kept_ref,
                    &mut candidates.flags,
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
                if collect_pure && !uses.is_empty() {
                    let (rule, min_start) = pure_rule_multi_decl(
                        ast,
                        &semantic,
                        &scope_info,
                        &dynamic,
                        &mut starts,
                        sym_id,
                        flags,
                        has_dynamic,
                        drop_fn_expr_names,
                    );
                    if rule.bits != 0 {
                        let idx = sym_id.index();
                        sym_rules[idx] = rule;
                        if min_start != 0 {
                            if min_starts.is_empty() {
                                min_starts.resize(symbol_count, 0);
                            }
                            min_starts[idx] = min_start;
                        }
                        any_rule = true;
                    }
                }
                continue;
            }
            let is_catch_param = track_catch_params
                && flags.contains(SymbolFlags::CATCH_VAR)
                && is_catch_param_decl(ast, &semantic, declaration);
            if is_catch_param {
                catch_params.insert(sym_id);
            }
            // In `catch (e) { var e = 1 }`, the initializer writes the catch
            // parameter, not the `var` binding, so neither binding has all
            // its writes in its references.
            let is_catch_linked = if positions {
                let linked = has_catch_linked && catch_linked.contains(sym_id);
                debug_assert_eq!(linked, has_linked_catch_var(&semantic, sym_id));
                linked
            } else {
                has_linked_catch_var(&semantic, sym_id)
            };
            if is_catch_linked {
                if collect_pure && !uses.is_empty() && !is_catch_param {
                    let (rule, min_start) = pure_rule_multi_decl(
                        ast,
                        &semantic,
                        &scope_info,
                        &dynamic,
                        &mut starts,
                        sym_id,
                        flags,
                        has_dynamic,
                        drop_fn_expr_names,
                    );
                    if rule.bits != 0 {
                        let idx = sym_id.index();
                        sym_rules[idx] = rule;
                        if min_start != 0 {
                            if min_starts.is_empty() {
                                min_starts.resize(symbol_count, 0);
                            }
                            min_starts[idx] = min_start;
                        }
                        any_rule = true;
                    }
                }
                continue;
            }
            if options.unused
                && (!options.keep_fn_names && flags.contains(SymbolFlags::FUNCTION_EXPRESSION)
                    || !options.keep_class_names && flags.contains(SymbolFlags::CLASS_EXPRESSION))
            {
                if uses.is_empty() {
                    candidates.flags.set_unused_name(declaration.node);
                } else {
                    expression_names.push((sym_id, declaration.node));
                }
            }
            let top_level = scope_info.top_level(declaration.scope);
            if track_stable && (!top_level || is_module) && !uses.is_empty() {
                stable_symbols.insert(sym_id);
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
                        candidates.writable_bindings.insert(sym_id);
                    }
                    if !(has_written_symbols && written_symbols.contains(sym_id))
                        && !flags.intersects(SymbolFlags::IMPORT | SymbolFlags::IMPORT_EQUALS)
                        && (!flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                            || (!scope_info.in_generator(declaration.scope)
                                && (outermost_loops.is_empty()
                                    || !in_outermost_loop(
                                        &outermost_loops,
                                        &mut loop_cursor,
                                        order.extent(declaration.node),
                                    ))))
                    {
                        candidates.immutable_bindings.insert(sym_id);
                        if declaration.flags.contains(SymbolFlags::PARAMETER) {
                            immutable_params.push((sym_id, semantic.scope(declaration.scope).node));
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
            if !local_binding {
                // No code can assign a `const` of the program scope, so its
                // reads can take its value even when the declaration stays.
                if options.reduce_vars
                    && flags.contains(SymbolFlags::CONST_VAR)
                    && !uses.is_empty()
                    && matches!(
                        semantic.scope(declaration.scope).kind,
                        ScopeKind::Global | ScopeKind::Module
                    )
                {
                    exposed_consts.push(sym_id);
                }
            } else {
                in_function.insert(sym_id);
                has_in_function = true;
                if options.unused && uses.is_empty() {
                    if flags.contains(SymbolFlags::BLOCK_SCOPED_VAR) {
                        unused_lexical.push((semantic.symbol_name(sym_id), declaration.node));
                    } else {
                        candidates.flags.set_unused(declaration.node);
                    }
                }
            }
            if build_ref_rules && !uses.is_empty() {
                let mut read_bits: u8 = 0;
                let mut write_bits: u8 = 0;
                let mut same_bits: u8 = 0;
                let mut diff_bits: u8 = 0;
                let mut scope_rule: u32 = SCOPE_MODE_ANY;
                let mut min_start: u32 = 0;
                if track_local_refs_opt && local_binding {
                    read_bits |= EXPR_LOCAL_REF;
                    write_bits |= EXPR_LOCAL_REF;
                }
                let is_global = scope_info.is_global(declaration.scope);
                let init = is_initialized(flags);
                let mut param_start_cache: Option<Option<u32>> = None;
                if collapse_enabled
                    && !(is_global && declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR))
                {
                    let is_written = has_written_symbols && written_symbols.contains(sym_id);
                    if is_written {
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
                        ) {
                            let name = semantic.symbol_name(sym_id);
                            if name.len() != 9 || ast.get_wtf8(name).as_bytes() != b"__proto__" {
                                write_bits |= EXPR_COLLAPSE_ASSIGNABLE;
                            }
                        }
                    } else {
                        let stable_bits = if track_stable_bases && local_binding {
                            EXPR_COLLAPSE_STABLE | EXPR_STABLE_BASE
                        } else {
                            EXPR_COLLAPSE_STABLE
                        };
                        if init
                            && !(is_global && declaration.flags.contains(SymbolFlags::FUNCTION))
                            && !(flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                                && scope_info.in_generator(declaration.scope))
                        {
                            if declaration
                                .flags
                                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                            {
                                let aliased_by_arguments =
                                    declaration.flags.contains(SymbolFlags::PARAMETER)
                                        && has_own_arguments
                                        && own_arguments
                                            .contains(semantic.scope(declaration.scope).node);
                                if !aliased_by_arguments {
                                    let start = starts.get(ast, &semantic, declaration.scope);
                                    param_start_cache = Some(start);
                                    if let Some(start) = start {
                                        if start == 0 {
                                            read_bits |= stable_bits;
                                        } else {
                                            scope_rule = SCOPE_MODE_ANY;
                                            same_bits |= stable_bits;
                                            min_start = start;
                                        }
                                    }
                                }
                            } else if flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
                                let fn_id = scope_info.enclosing_fn_raw(declaration.scope);
                                scope_rule = SCOPE_MODE_VAR | fn_id;
                                same_bits = stable_bits;
                                diff_bits = EXPR_COLLAPSE_CAPTURED;
                            } else {
                                read_bits |= stable_bits;
                            }
                        } else if track_stable_bases
                            && local_binding
                            && flags.contains(SymbolFlags::BLOCK_SCOPED_VAR)
                            && (!scope_info.is_block(declaration.scope)
                                || ast.node_kind(semantic.scope(declaration.scope).node)
                                    != NodeKind::SwitchStatement)
                            && let Some(decl_info) =
                                declarations.statement(sym_id, declaration.node)
                        {
                            let boundary = scope_info.enclosing_boundary_raw(declaration.scope);
                            scope_rule = SCOPE_MODE_BOUNDARY | boundary;
                            same_bits = EXPR_STABLE_BASE;
                            min_start = decl_info.extent.end;
                        }
                    }
                }
                if collect_pure
                    && init
                    && !(drop_fn_expr_names && flags.contains(SymbolFlags::FUNCTION_EXPRESSION))
                    && !is_catch_param
                {
                    let pure_start: Option<u32> = if flags
                        .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                    {
                        if declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) && is_global
                        {
                            None
                        } else if declaration
                            .flags
                            .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                        {
                            param_start_cache
                                .unwrap_or_else(|| starts.get(ast, &semantic, declaration.scope))
                        } else {
                            None
                        }
                    } else if !is_module
                        && flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                        && declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                        && is_global
                    {
                        None
                    } else {
                        Some(0)
                    };
                    if let Some(start) = pure_start {
                        if start == 0 {
                            read_bits |= EXPR_PURE_READ;
                        } else {
                            debug_assert!(
                                min_start == 0
                                    || (scope_rule == SCOPE_MODE_ANY && min_start == start)
                            );
                            scope_rule = SCOPE_MODE_ANY;
                            same_bits |= EXPR_PURE_READ;
                            min_start = start;
                        }
                    }
                }
                if (read_bits | write_bits | same_bits | diff_bits) != 0 {
                    let idx = sym_id.index();
                    sym_rules[idx] =
                        SymRefRule::pack(read_bits, write_bits, same_bits, diff_bits, scope_rule);
                    if min_start != 0 || (scope_rule & SCOPE_MODE_MASK) == SCOPE_MODE_BOUNDARY {
                        if min_starts.is_empty() {
                            min_starts.resize(symbol_count, 0);
                        }
                        min_starts[idx] = min_start;
                    }
                    any_rule = true;
                }
            }
        }
        if has_resolved_arguments && collapse_enabled && any_rule {
            clear_resolved_arguments_params(&semantic, &own_arguments, sym_rules);
        }
        let track_local_refs = track_local_refs_opt && has_in_function;
        if track_local_refs && !lossy_write_candidates.is_empty() {
            for (symbol, node) in lossy_write_candidates {
                if in_function.contains(symbol) {
                    candidates.lossy_writes.insert(node);
                }
            }
        }
        let has_stable_symbols = stable_ref_count > 0;
        if has_stable_symbols {
            candidates.stable_bindings = StableBindings::with_capacity(stable_ref_count);
            let mut stable_sorted = true;
            let mut last_stable_node = NodeId::from_usize(0);
            for entry in semantic.iter_references() {
                let reference = entry.reference;
                if let Some(symbol) = reference.symbol
                    && stable_symbols.contains(symbol)
                {
                    if reference.node < last_stable_node {
                        stable_sorted = false;
                    }
                    last_stable_node = reference.node;
                    candidates
                        .stable_bindings
                        .entries
                        .push((reference.node, symbol));
                }
            }
            candidates.stable_bindings.finish(stable_sorted);
        }
        candidates.string_prototype_used =
            !track_globals || declarations.patched_globals & (1 << collapse::STRING_INDEX) != 0;
        let mut number_static_safe = track_globals
            && declarations.patched_globals & (1 << collapse::NUMBER_INDEX) == 0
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
        let mut constructors_grown = false;
        for (node, index) in constructor_reads {
            if written_constructors & (1u32 << index) == 0 {
                if !constructors_grown {
                    candidates.constructors.grow_to(node_count);
                    constructors_grown = true;
                }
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
        if has_own_arguments {
            for (symbol, function) in immutable_params {
                if own_arguments.contains(function) {
                    candidates.immutable_bindings.remove(symbol);
                }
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
            candidates.math_reads.grow_to(node_count);
            for node in math_candidates {
                candidates.math_reads.insert(node);
            }
        }
        if let Some(collapse) = collapse {
            collapse.finish_globals(
                &dynamic,
                node_count,
                declarations.patched_globals,
                &declarations.safe_global_reads,
                &mut candidates.collapse,
                &mut candidates.flags,
            );
        }

        if !defines.chains.is_empty() {
            for (node, constant) in defines.chain_reads(ast, &chain_roots) {
                candidates.globals.insert(node, constant);
                candidates.flags.set_replaced(node);
                candidates.has_replaced_members = true;
            }
        }
        // User constants that writes and `delete` operands keep. Writes to
        // properties of `undefined`, `NaN`, and `Infinity` behave the same
        // after the replacement, and the traversal keeps `delete` operands.
        if !options.defines.is_empty() {
            for node in defines::kept_reads(ast) {
                if candidates.globals.remove(&node).is_some() {
                    candidates.flags.clear_replaced(node);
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
        let renames = if let Some(mangle) = mangle {
            let alias_reads = if options.reduce_vars && !declarations.ident_declarators.is_empty() {
                declarations.alias_references(ast, &semantic, &in_function, &not_read_only)
            } else {
                Vec::new()
            };
            Renames::build(ast, &semantic, &dynamic, mangle, alias_reads)
        } else {
            Renames::default()
        };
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
            exposed_consts: &exposed_consts,
            globals: &candidates.globals,
            globals_filter: reduce::GlobalsFilter::new(&candidates.globals, &candidates.flags),
            name_length: &name_length,
            renames: &renames,
            removed_code: &removed_code,
            dropped_calls: &candidates.dropped_calls,
            dynamic: &dynamic,
            own_arguments: &own_arguments,
            order: &order,
            not_read_only: &not_read_only,
            scopes: &scope_info,
            flags: &candidates.flags,
            collections: &candidates.collections,
            namespaces: &candidates.collapse.namespaces,
        };
        let mut reduction = Reduction::build(ast, &context, &mut declarations);
        if has_stable_symbols && !reduction.alias_reads.is_empty() {
            candidates
                .stable_bindings
                .apply_aliases(&reduction.alias_reads, &stable_symbols);
        }
        // Collect `collapse_vars` read/write targets from `declarator_list`.
        // Reference flags (`EXPR_LOCAL_REF`, `EXPR_COLLAPSE_*`,
        // `EXPR_STABLE_BASE`, `EXPR_PURE_READ`) are stamped at the end of
        // `Candidates::build` together with `Renames::apply`.
        if options.collapse_vars {
            reduction.collect_collapse_candidates(ast, &context, &declarations, options.unused);
        }
        if options.conditionals && options.reduce_funcs {
            let has_alias_targets = !reduction.alias_targets.is_known_empty();
            for symbol in reduction.moved.pending_symbols() {
                let is_alias_target = has_alias_targets && reduction.alias_targets.contains(symbol);
                let count = if !is_alias_target {
                    let count = reduction.live_use_count(&semantic, symbol);
                    if count < 2 {
                        continue;
                    }
                    count
                } else {
                    0
                };
                let flags = semantic.symbol_flags(symbol);
                let own_extent = if flags.contains(SymbolFlags::FUNCTION)
                    && !flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                {
                    let decl = semantic.declaration(semantic.symbol_declaration(symbol));
                    declarations
                        .function(symbol, decl.node)
                        .map(|function| order.extent(function.node_id()))
                } else {
                    None
                };
                if !is_alias_target && own_extent.is_none() && count != 2 {
                    continue;
                }
                // Self-references inside the function, including reads
                // redirected there from eliminated aliases, do not count.
                let outside = |id: swc_next_ecma_semantic::ReferenceId| {
                    own_extent.is_none_or(|extent| {
                        !extent.contains_start(order.start(semantic.reference(id).node))
                    })
                };
                let (a, b, c) = if is_alias_target {
                    let mut uses = reduction
                        .post_alias_live_uses(&semantic, symbol)
                        .map(|(id, _)| id)
                        .filter(|&id| outside(id));
                    (uses.next(), uses.next(), uses.next())
                } else {
                    let mut uses = reduction
                        .live_uses(&semantic, symbol)
                        .filter(|&id| outside(id));
                    (uses.next(), uses.next(), uses.next())
                };
                if let (Some(a), Some(b), None) = (a, b, c) {
                    candidates
                        .flags
                        .set_two_use_func(semantic.reference(a).node);
                    candidates
                        .flags
                        .set_two_use_func(semantic.reference(b).node);
                }
            }
        }
        for (name, node) in unused_lexical {
            if !declarations.blocks_function(ast, name) {
                candidates.flags.set_unused(node);
            }
        }
        // A name whose uses are all in removed code, such as the `console`
        // calls that `drop_console` removes, is unused.
        for (symbol, node) in expression_names {
            if !reduction.is_used(&semantic, symbol) {
                candidates.flags.set_unused_name(node);
            }
        }
        for symbol in catch_params.iter() {
            if !reduction.is_used(&semantic, symbol)
                && let Some(declaration) = semantic.declarations(symbol).next()
                && !redeclares_catch_param(ast, &semantic, symbol, declaration.scope)
            {
                candidates.flags.set_unused_catch_param(declaration.node);
            }
        }
        if options.inline {
            candidates.inline = iife::Inline::build(ast, &declarations, &reduction);
        }
        candidates.moved = std::mem::take(&mut reduction.moved);
        candidates
            .moved
            .write_declarator_flags(&mut candidates.flags);
        if candidates.moved.uses_len() != 0
            || !candidates.globals.is_empty()
            || !reduction.inlined.is_empty()
            || !reduction.this_reads.is_empty()
        {
            candidates.ident_action = IdSet::with_capacity(node_count);
            for &id in candidates.globals.keys() {
                candidates.ident_action.insert(id);
            }
            for &id in reduction.inlined.keys() {
                candidates.ident_action.insert(id);
            }
            for &id in &reduction.this_reads {
                candidates.ident_action.insert(id);
            }
            candidates.moved.for_each_use_node(|id| {
                candidates.ident_action.insert(id);
            });
        }
        if !reduction.functions.is_known_empty() {
            for id in reduction.functions.iter() {
                candidates.flags.set_removed_function(id);
            }
        }
        candidates.dropped_writes = std::mem::take(&mut reduction.dropped_writes);
        if !reduction.classes.is_known_empty() {
            for id in reduction.classes.iter() {
                candidates.flags.set_removed_class(id);
            }
        }
        // The analysis removed these reads with the unused values that hold
        // them.
        if !reduction.dropped_reads.is_known_empty() {
            for id in reduction.dropped_reads.iter() {
                candidates.flags.set_pure_read(id);
            }
        }
        if !reduction.removed.is_known_empty() {
            for id in reduction.removed.iter() {
                candidates.flags.set_unused(id);
            }
        }
        if !reduction.extracted.is_known_empty() {
            for id in reduction.extracted.iter() {
                candidates.flags.set_unused(id);
            }
        }
        for &id in reduction.inlined.keys() {
            candidates.flags.set_replaced(id);
        }
        if !reduction.this_reads.is_empty() {
            candidates.this_reads = IdSet::with_capacity(node_count);
            for &id in &reduction.this_reads {
                candidates.flags.set_replaced(id);
                candidates.this_reads.insert(id);
            }
        }
        candidates.has_replaced_members |= reduction.has_inlined_members;
        candidates.inlined = reduction.inlined;
        if !reduction.constant_bindings.is_known_empty() {
            for id in reduction.constant_bindings.iter() {
                candidates.flags.set_constant_binding(id);
            }
        }
        candidates.branches = std::mem::take(&mut reduction.branches);
        candidates.kept_tests = std::mem::take(&mut reduction.kept_tests);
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
            reduction.collapse_groups,
            reduction.single_writes,
            &mut candidates.flags,
        );

        if !options.pure_funcs.is_empty() {
            let mut pure_roots = IdSet::default();
            let mut has_pure_roots = false;
            for entry in semantic.iter_references() {
                let reference = entry.reference;
                if !reference.flags.is_read_only() {
                    continue;
                }
                let name = ast.get_utf8(semantic.reference_names()[entry.id]);
                if !options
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
                    || reference
                        .symbol
                        .is_some_and(|symbol| reduction.removable.contains(symbol));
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
            let typeof_aliases = TypeofAliases {
                removed_symbols: &reduction.removed_symbols,
                alias_removed_refs: &reduction.alias_removed_refs,
                alias_target_reads: &reduction.alias_target_reads,
            };
            let catch_linked_ref = has_catch_linked.then_some(&catch_linked);
            if !positions {
                for sym_id in semantic.symbol_ids() {
                    collect_typeof_symbol(
                        &semantic,
                        &dynamic,
                        &not_read_only,
                        &typeof_aliases,
                        root_program,
                        sym_id,
                        &mut candidates.typeofs.reads,
                    );
                }
            } else if let Some(first_fn) = declarations.typeof_fn
                && !declarations.typeof_vars.is_empty()
            {
                if declarations.typeof_functions.is_empty()
                    && !candidates.moved.has_function(first_fn)
                    && let Some(scope_id) = semantic.scope_of(first_fn)
                    && semantic
                        .scope(scope_id)
                        .parent
                        .and_then(|parent| scope_info.enclosing_function(parent))
                        .is_none_or(|enc| semantic.scope(enc).node == root_program)
                {
                    let body_scope = semantic.scope_function_body(scope_id);
                    for &(symbol_id, binding_id) in &declarations.typeof_vars {
                        collect_typeof_var(
                            &semantic,
                            &dynamic,
                            &not_read_only,
                            &typeof_aliases,
                            &declarations,
                            catch_linked_ref,
                            symbol_id,
                            binding_id,
                            |scope| scope == scope_id || body_scope == Some(scope),
                            &mut candidates.typeofs.reads,
                        );
                    }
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
                                if let Some(body_scope) = semantic.scope_function_body(id) {
                                    typeof_scopes.insert(body_scope);
                                }
                                if let Some(target_ref) = candidates.moved.target(scope.node) {
                                    worklist.push(semantic.reference(target_ref).scope);
                                }
                            }
                            cur = scope
                                .parent
                                .and_then(|parent| scope_info.enclosing_function(parent));
                        }
                    }
                    for &(symbol_id, binding_id) in &declarations.typeof_vars {
                        collect_typeof_var(
                            &semantic,
                            &dynamic,
                            &not_read_only,
                            &typeof_aliases,
                            &declarations,
                            catch_linked_ref,
                            symbol_id,
                            binding_id,
                            |scope| typeof_scopes.contains(scope),
                            &mut candidates.typeofs.reads,
                        );
                    }
                }
            }
            candidates.typeofs.finish();
        }

        if any_rule {
            if collect_pure && !reduction.removable.is_known_empty() {
                for sym_id in reduction.removable.iter() {
                    sym_rules[sym_id.index()].clear_pure();
                }
            }
            let slice = candidates.flags.bulk_mut(node_count, 0);
            let mut written_mask = if !min_starts.is_empty() {
                stamp_and_rename_with_order(
                    ast,
                    &semantic,
                    &renames,
                    &scope_info,
                    &order,
                    sym_rules,
                    &min_starts,
                    slice,
                )
            } else {
                stamp_and_rename_no_order(ast, &semantic, &renames, &scope_info, sym_rules, slice)
            };
            if collect_pure && !reduction.alias_target_reads.is_empty() {
                for (&sym_id, extra) in &reduction.alias_target_reads {
                    if sym_rules[sym_id.index()].has_pure() {
                        for &ref_id in extra {
                            slice[semantic.reference(ref_id).node.index()] |= EXPR_PURE_READ;
                            written_mask |= EXPR_PURE_READ;
                        }
                    }
                }
            }
            if written_mask != 0 {
                candidates.flags.mark_expr_present(written_mask);
            }
        } else {
            renames.apply(ast, &semantic);
        }
        reduce::apply_aliases(ast, &reduction.alias_reads);
        candidates
    }
}

/// Whether `symbol` is linked to another symbol in an equivalence class
/// containing a `catch` parameter binding.
#[inline]
fn has_linked_catch_var(semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
    let mut linked = semantic.linked_symbols(symbol);
    let Some(first) = linked.next() else {
        return false;
    };
    let Some(second) = linked.next() else {
        return false;
    };
    semantic
        .symbol_flags(first)
        .contains(SymbolFlags::CATCH_VAR)
        || semantic
            .symbol_flags(second)
            .contains(SymbolFlags::CATCH_VAR)
        || linked.any(|id| semantic.symbol_flags(id).contains(SymbolFlags::CATCH_VAR))
}

/// Adds the function whose own `arguments` object a reference in `scope`
/// names. Arrow functions do not have their own.
fn add_own_arguments(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    scope: ScopeId,
    functions: &mut IdSet<NodeId>,
) -> bool {
    let mut scope = Some(scope);
    while let Some(id) = scope {
        let entry = semantic.scope(id);
        if entry.kind == ScopeKind::Function
            && entry.flags.contains(ScopeFlags::ARGUMENTS_BARRIER)
            && ast.node_kind(entry.node) == NodeKind::Function
        {
            functions.insert(entry.node);
            return true;
        }
        scope = entry.parent;
    }
    false
}

/// Whether every declaration of a symbol initializes it before code can read
/// it, so a read cannot throw. Lexical declarations have a temporal dead zone,
/// and imports can be read before their module runs.
#[inline]
pub(super) fn is_initialized(flags: SymbolFlags) -> bool {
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
pub(super) fn is_global_var(scope: ScopeKind, flags: SymbolFlags) -> bool {
    scope == ScopeKind::Global && flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
}

/// Whether `symbol` holds a value after code writes the value to it. Sloppy
/// code ignores a write of the name of a function expression, and a global
/// `var` such as `name` in a browser can be an accessor that converts it.
fn holds_written_value(semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
    !semantic
        .symbol_flags(symbol)
        .contains(SymbolFlags::FUNCTION_EXPRESSION)
        && !semantic.declarations(symbol).any(|declaration| {
            is_global_var(semantic.scope(declaration.scope).kind, declaration.flags)
        })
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
pub(super) fn parameters_end(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    order: &TreeOrder,
    scope: ScopeId,
) -> Option<u32> {
    let scope_data = semantic.scope(scope);
    let pattern = match ast.kind_data(scope_data.node) {
        NodeKindData::Function(function) => {
            if semantic.scope_function_body(scope).is_none() {
                return Some(0);
            }
            function.params(ast).node_id()
        }
        NodeKindData::ArrowFunctionExpression(arrow) => {
            let params = arrow.params(ast);
            let has_expr = match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::FunctionBody(_) => {
                    semantic.scope_function_body(scope).is_some()
                }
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

/// Per-scope metadata precomputed in one pass over `semantic.scopes()`.
pub(super) struct ScopeInfo {
    entries: Vec<ScopeEntryInfo>,
}

const SCOPE_FLAG_SHIFT: u32 = 26;
const SCOPE_TOP_LEVEL: u32 = 1 << SCOPE_FLAG_SHIFT;
const SCOPE_IN_GENERATOR: u32 = 1 << (SCOPE_FLAG_SHIFT + 1);
const SCOPE_STRICT: u32 = 1 << (SCOPE_FLAG_SHIFT + 2);
const SCOPE_GLOBAL: u32 = 1 << (SCOPE_FLAG_SHIFT + 3);
const SCOPE_BLOCK: u32 = 1 << (SCOPE_FLAG_SHIFT + 4);
const SCOPE_NON_STRICT_BLOCK: u32 = 1 << (SCOPE_FLAG_SHIFT + 5);

#[derive(Clone, Copy)]
#[repr(C)]
struct ScopeEntryInfo {
    /// Low 26 bits: nearest enclosing `ScopeKind::Function` or
    /// `ScopeKind::StaticBlock` scope index (or `SCOPE_ID_NONE`).
    /// Top 6 bits: packed `SCOPE_*` flags.
    fn_and_flags: u32,
    /// Nearest enclosing `ScopeKind::Function`, `ScopeKind::Class`, or
    /// `ScopeKind::StaticBlock` scope index (or `SCOPE_ID_NONE`).
    boundary: u32,
}

impl ScopeEntryInfo {
    #[inline(always)]
    const fn new(enclosing_fn: u32, boundary: u32, flags: u32) -> Self {
        Self {
            fn_and_flags: enclosing_fn | flags,
            boundary,
        }
    }
}

impl ScopeInfo {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        collect_directives: bool,
        track_generators: bool,
        scanned: Option<&Declarations>,
        flags: &mut NodeFlags,
        kept_classes: &mut IdSet<NodeId>,
    ) -> Self {
        let root_program = ast.root_program().node_id();
        let scopes = semantic.scopes();
        assert!(scopes.len() < SCOPE_ID_NONE as usize);
        let mut entries: Vec<ScopeEntryInfo> = Vec::with_capacity(scopes.len());
        if let Some(declarations) = scanned {
            let has_generators = track_generators && !declarations.generator_functions.is_empty();
            // Scopes are created before their descendants, in id order.
            for (id, &scope) in scopes.iter_enumerated() {
                let index = id.index();
                let id_raw = index as u32;
                let (parent_fn, parent_boundary, parent_flags) = match scope.parent {
                    Some(pid) => {
                        let p = entries[pid.index()];
                        (
                            p.fn_and_flags & SCOPE_ID_MASK,
                            p.boundary,
                            p.fn_and_flags & !SCOPE_ID_MASK,
                        )
                    }
                    None => (SCOPE_ID_NONE, SCOPE_ID_NONE, SCOPE_TOP_LEVEL),
                };
                let strict = scope.flags.contains(ScopeFlags::STRICT);
                let info = match scope.kind {
                    ScopeKind::Block => ScopeEntryInfo::new(
                        parent_fn,
                        parent_boundary,
                        (parent_flags & (SCOPE_TOP_LEVEL | SCOPE_IN_GENERATOR))
                            | SCOPE_BLOCK
                            | if strict {
                                SCOPE_STRICT
                            } else {
                                SCOPE_NON_STRICT_BLOCK
                            },
                    ),
                    ScopeKind::Function => {
                        let mut f = if strict { SCOPE_STRICT } else { 0 };
                        if scope.node == root_program {
                            f |= SCOPE_TOP_LEVEL;
                        } else if has_generators
                            && scope.flags.contains(ScopeFlags::ARGUMENTS_BARRIER)
                            && declarations.generator_functions.contains(scope.node)
                        {
                            f |= SCOPE_IN_GENERATOR;
                        }
                        ScopeEntryInfo::new(id_raw, id_raw, f)
                    }
                    ScopeKind::FunctionBody => {
                        let mut f = parent_flags & SCOPE_IN_GENERATOR;
                        if scope.node == root_program {
                            f |= SCOPE_TOP_LEVEL;
                        }
                        if strict {
                            f |= SCOPE_STRICT;
                        }
                        ScopeEntryInfo::new(parent_fn, parent_boundary, f)
                    }
                    ScopeKind::Global => ScopeEntryInfo::new(
                        parent_fn,
                        parent_boundary,
                        (parent_flags & SCOPE_TOP_LEVEL)
                            | SCOPE_GLOBAL
                            | if strict { SCOPE_STRICT } else { 0 },
                    ),
                    ScopeKind::Module => ScopeEntryInfo::new(
                        parent_fn,
                        parent_boundary,
                        (parent_flags & SCOPE_TOP_LEVEL) | if strict { SCOPE_STRICT } else { 0 },
                    ),
                    ScopeKind::Class => {
                        if let NodeKindData::Class(class) = ast.kind_data(scope.node)
                            && reduce::keeps_class(ast, semantic, class)
                        {
                            kept_classes.insert(scope.node);
                        }
                        ScopeEntryInfo::new(
                            parent_fn,
                            id_raw,
                            (parent_flags & SCOPE_TOP_LEVEL)
                                | if strict {
                                    SCOPE_STRICT
                                } else {
                                    SCOPE_NON_STRICT_BLOCK
                                },
                        )
                    }
                    ScopeKind::StaticBlock => ScopeEntryInfo::new(
                        id_raw,
                        id_raw,
                        (parent_flags & SCOPE_TOP_LEVEL)
                            | if strict {
                                SCOPE_STRICT
                            } else {
                                SCOPE_NON_STRICT_BLOCK
                            },
                    ),
                    ScopeKind::With => ScopeEntryInfo::new(
                        parent_fn,
                        parent_boundary,
                        (parent_flags & (SCOPE_TOP_LEVEL | SCOPE_IN_GENERATOR))
                            | if strict {
                                SCOPE_STRICT
                            } else {
                                SCOPE_NON_STRICT_BLOCK
                            },
                    ),
                    _ => ScopeEntryInfo::new(
                        parent_fn,
                        parent_boundary,
                        (parent_flags & SCOPE_TOP_LEVEL)
                            | if strict {
                                SCOPE_STRICT
                            } else {
                                SCOPE_NON_STRICT_BLOCK
                            },
                    ),
                };
                debug_assert_eq!(index, entries.len());
                entries.push(info);
            }
            if collect_directives && !declarations.directive_bodies.is_empty() {
                for &(fn_node, body_node) in &declarations.directive_bodies {
                    if let Some(scope_id) = semantic.scope_of(fn_node) {
                        let scope = semantic.scope(scope_id);
                        if scope.kind == ScopeKind::Function
                            && scope.parent.is_some_and(|p| {
                                entries[p.index()].fn_and_flags & SCOPE_STRICT != 0
                            })
                        {
                            flags.set_strict_body(body_node);
                        }
                    }
                }
            }
            return Self { entries };
        }
        let mut has_directives: Option<bool> = None;
        // Scopes are created before their descendants, in id order.
        for (id, &scope) in scopes.iter_enumerated() {
            let index = id.index();
            let id_raw = index as u32;
            let (parent_fn, parent_boundary, parent_flags) = match scope.parent {
                Some(pid) => {
                    let p = entries[pid.index()];
                    (
                        p.fn_and_flags & SCOPE_ID_MASK,
                        p.boundary,
                        p.fn_and_flags & !SCOPE_ID_MASK,
                    )
                }
                None => (SCOPE_ID_NONE, SCOPE_ID_NONE, SCOPE_TOP_LEVEL),
            };
            let strict = scope.flags.contains(ScopeFlags::STRICT);
            let info = match scope.kind {
                ScopeKind::Block => ScopeEntryInfo::new(
                    parent_fn,
                    parent_boundary,
                    (parent_flags & (SCOPE_TOP_LEVEL | SCOPE_IN_GENERATOR))
                        | SCOPE_BLOCK
                        | if strict {
                            SCOPE_STRICT
                        } else {
                            SCOPE_NON_STRICT_BLOCK
                        },
                ),
                ScopeKind::Function => {
                    let mut f = if strict { SCOPE_STRICT } else { 0 };
                    if scope.node == root_program {
                        f |= SCOPE_TOP_LEVEL;
                    }
                    let parent_strict = collect_directives
                        && parent_flags & SCOPE_STRICT != 0
                        && *has_directives.get_or_insert_with(|| {
                            ast.node_kinds().raw.contains(&NodeKind::Directive)
                        });
                    let check_generator = track_generators
                        && scope.flags.contains(ScopeFlags::ARGUMENTS_BARRIER)
                        && scope.node != root_program;
                    if parent_strict || check_generator {
                        match ast.kind_data(scope.node) {
                            NodeKindData::Function(function) => {
                                if check_generator && function.generator(ast) {
                                    f |= SCOPE_IN_GENERATOR;
                                }
                                if parent_strict {
                                    let body = function.body(ast);
                                    if !body.directives(ast).is_empty() {
                                        flags.set_strict_body(body.node_id());
                                    }
                                }
                            }
                            NodeKindData::ArrowFunctionExpression(arrow) if parent_strict => {
                                if let ArrowFunctionBodyData::FunctionBody(body) =
                                    ast.arrow_function_body_data(arrow.body(ast))
                                    && !body.directives(ast).is_empty()
                                {
                                    flags.set_strict_body(body.node_id());
                                }
                            }
                            _ => {}
                        }
                    }
                    ScopeEntryInfo::new(id_raw, id_raw, f)
                }
                ScopeKind::FunctionBody => {
                    let mut f = parent_flags & SCOPE_IN_GENERATOR;
                    if scope.node == root_program {
                        f |= SCOPE_TOP_LEVEL;
                    }
                    if strict {
                        f |= SCOPE_STRICT;
                    }
                    ScopeEntryInfo::new(parent_fn, parent_boundary, f)
                }
                ScopeKind::Global => ScopeEntryInfo::new(
                    parent_fn,
                    parent_boundary,
                    (parent_flags & SCOPE_TOP_LEVEL)
                        | SCOPE_GLOBAL
                        | if strict { SCOPE_STRICT } else { 0 },
                ),
                ScopeKind::Module => ScopeEntryInfo::new(
                    parent_fn,
                    parent_boundary,
                    (parent_flags & SCOPE_TOP_LEVEL) | if strict { SCOPE_STRICT } else { 0 },
                ),
                ScopeKind::Class => {
                    if let NodeKindData::Class(class) = ast.kind_data(scope.node)
                        && reduce::keeps_class(ast, semantic, class)
                    {
                        kept_classes.insert(scope.node);
                    }
                    ScopeEntryInfo::new(
                        parent_fn,
                        id_raw,
                        (parent_flags & SCOPE_TOP_LEVEL)
                            | if strict {
                                SCOPE_STRICT
                            } else {
                                SCOPE_NON_STRICT_BLOCK
                            },
                    )
                }
                ScopeKind::StaticBlock => ScopeEntryInfo::new(
                    id_raw,
                    id_raw,
                    (parent_flags & SCOPE_TOP_LEVEL)
                        | if strict {
                            SCOPE_STRICT
                        } else {
                            SCOPE_NON_STRICT_BLOCK
                        },
                ),
                ScopeKind::With => ScopeEntryInfo::new(
                    parent_fn,
                    parent_boundary,
                    (parent_flags & (SCOPE_TOP_LEVEL | SCOPE_IN_GENERATOR))
                        | if strict {
                            SCOPE_STRICT
                        } else {
                            SCOPE_NON_STRICT_BLOCK
                        },
                ),
                _ => ScopeEntryInfo::new(
                    parent_fn,
                    parent_boundary,
                    (parent_flags & SCOPE_TOP_LEVEL)
                        | if strict {
                            SCOPE_STRICT
                        } else {
                            SCOPE_NON_STRICT_BLOCK
                        },
                ),
            };
            debug_assert_eq!(index, entries.len());
            entries.push(info);
        }
        Self { entries }
    }

    #[inline]
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub(super) fn top_level(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].fn_and_flags & SCOPE_TOP_LEVEL != 0
    }

    #[inline]
    pub(super) fn in_generator(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].fn_and_flags & SCOPE_IN_GENERATOR != 0
    }

    #[inline]
    pub(super) fn is_global(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].fn_and_flags & SCOPE_GLOBAL != 0
    }

    #[inline]
    pub(super) fn is_block(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].fn_and_flags & SCOPE_BLOCK != 0
    }

    #[inline]
    pub(super) fn is_non_strict_block(&self, scope: ScopeId) -> bool {
        self.entries[scope.index()].fn_and_flags & SCOPE_NON_STRICT_BLOCK != 0
    }

    #[inline]
    pub(super) fn enclosing_function(&self, scope: ScopeId) -> Option<ScopeId> {
        let raw = self.entries[scope.index()].fn_and_flags & SCOPE_ID_MASK;
        (raw != SCOPE_ID_NONE).then(|| ScopeId::from_usize(raw as usize))
    }

    #[inline]
    pub(super) fn enclosing_boundary(&self, scope: ScopeId) -> Option<ScopeId> {
        let raw = self.entries[scope.index()].boundary;
        (raw != SCOPE_ID_NONE).then(|| ScopeId::from_usize(raw as usize))
    }

    #[inline(always)]
    fn enclosing_fn_raw(&self, scope: ScopeId) -> u32 {
        self.entries[scope.index()].fn_and_flags & SCOPE_ID_MASK
    }

    #[inline(always)]
    fn enclosing_boundary_raw(&self, scope: ScopeId) -> u32 {
        self.entries[scope.index()].boundary
    }
}

/// `parameters_end` for each scope. The parameters of a function share their
/// scope, so each scope is looked up once.
pub(super) struct ParameterStarts<'o> {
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

    /// The tree position from which reads of a parameter or `catch` binding in
    /// `scope` are initialized, or `0` when always initialized.
    #[inline]
    pub(super) fn get(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        scope: ScopeId,
    ) -> Option<u32> {
        let index = scope.index();
        if let Some(&cached) = self.starts.get(index)
            && cached != Self::UNCOMPUTED
        {
            let start = (cached != Self::NONE).then_some(cached);
            debug_assert_eq!(start, parameters_end(ast, semantic, self.order, scope));
            return start;
        }
        self.compute(ast, semantic, scope)
    }

    #[cold]
    #[inline(never)]
    fn compute(&mut self, ast: &Ast<'_>, semantic: &Semantic<'_>, scope: ScopeId) -> Option<u32> {
        let index = scope.index();
        if self.starts.is_empty() {
            self.starts = vec![Self::UNCOMPUTED; self.scope_count.max(index + 1)];
        } else if index >= self.starts.len() {
            self.starts.resize(index + 1, Self::UNCOMPUTED);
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
    let name = ast.get_wtf8(semantic.symbol_name(symbol));
    let mut finder = Redeclaration {
        ast,
        name: name.as_bytes(),
        depth: 0,
        found: false,
    };
    clause.body(ast).visit_with(&mut finder);
    finder.found
}
