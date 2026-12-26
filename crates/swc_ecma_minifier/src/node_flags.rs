//! Packed per-node analysis flags (`NodeFlags`).
//!
//! Consolidates per-`NodeId` membership sets populated during
//! `Candidates::build` and queried during `Compressor::walk_program` into a
//! single byte-per-node array (`Vec<u8>`). Flags from strictly disjoint AST
//! syntactic categories (`Expr`, `BindingIdentifier`, `FormalParameters`,
//! `FunctionBody`) share physical bit positions inside the byte, while a
//! 32-bit `present` bitmask tracks each logical flag independently so absent
//! sparse flags return `false` without touching the backing array.

use swc_next_ecma_ast::NodeId;

/// Domain 1: `Expr` nodes (`IdentifierReference`, plus `MemberExpression` for
/// `EXPR_REPLACED`). No bit in this domain is shared with any other `Expr`
/// flag so queries that accept arbitrary `Expr` values cannot collide.
pub(crate) const EXPR_TWO_USE_FUNC: u8 = 1 << 0;
pub(crate) const EXPR_REPLACED: u8 = 1 << 1;
pub(crate) const EXPR_LOCAL_REF: u8 = 1 << 2;
pub(crate) const EXPR_COLLAPSE_STABLE: u8 = 1 << 3;
pub(crate) const EXPR_PURE_READ: u8 = 1 << 4;
pub(crate) const EXPR_STABLE_BASE: u8 = 1 << 5;
pub(crate) const EXPR_COLLAPSE_CAPTURED: u8 = 1 << 6;
pub(crate) const EXPR_COLLAPSE_ASSIGNABLE: u8 = 1 << 7;

/// Mask of `IdentifierReference` flags preserved by `iife::clone_movable`.
pub(crate) const EXPR_CLONE_MOVABLE: u8 = EXPR_PURE_READ | EXPR_LOCAL_REF | EXPR_COLLAPSE_STABLE;
/// Mask of `IdentifierReference` flags preserved by `switch_try` duplication.
pub(crate) const EXPR_CLONE_SWITCH: u8 = EXPR_LOCAL_REF | EXPR_COLLAPSE_STABLE;

/// Domain 2: `BindingIdentifier` nodes (disjoint from `Expr`,
/// `FormalParameters`, and `FunctionBody`). Within `BindingIdentifier`,
/// `VariableDeclarator` flags (`BIND_COLLAPSE`, `BIND_COLLAPSE_PAIR`,
/// `BIND_KEPT_CONST`) are syntactically disjoint from `CatchParameter`
/// (`BIND_UNUSED_CATCH_PARAM`), so `BIND_COLLAPSE_PAIR` shares bit 6 while
/// using its own presence bit in `NodeFlags::present`.
pub(crate) const BIND_UNUSED: u8 = 1 << 0;
pub(crate) const BIND_CONSTANT: u8 = 1 << 1;
pub(crate) const BIND_COLLAPSE: u8 = 1 << 2;
pub(crate) const BIND_KEPT_CONST: u8 = 1 << 3;
pub(crate) const BIND_REMOVED_FUNC: u8 = 1 << 4;
pub(crate) const BIND_UNUSED_NAME: u8 = 1 << 5;
pub(crate) const BIND_UNUSED_CATCH_PARAM: u8 = 1 << 6;
pub(crate) const BIND_COLLAPSE_PAIR: u8 = 1 << 6;
pub(crate) const BIND_REMOVED_CLASS: u8 = 1 << 7;

/// Domain 3: `FormalParameters` nodes (disjoint from all other domains).
pub(crate) const PARAMS_COMPLEX: u8 = 1 << 0;

/// Domain 4: `FunctionBody` nodes (disjoint from all other domains).
pub(crate) const BODY_STRICT: u8 = 1 << 0;

// Logical presence bitmask flags in `NodeFlags::present`.
const P_TWO_USE_FUNC: u32 = 1 << 0;
const P_REPLACED: u32 = 1 << 1;
#[cfg(test)]
const P_LOCAL_REF: u32 = 1 << 2;
const P_COLLAPSE_STABLE: u32 = 1 << 3;
const P_PURE_READ: u32 = 1 << 4;
const P_COLLAPSE_ASSIGNABLE: u32 = 1 << 7;
const P_UNUSED: u32 = 1 << 8;
const P_CONSTANT: u32 = 1 << 9;
const P_COLLAPSE_BINDING: u32 = 1 << 10;
const P_KEPT_CONST: u32 = 1 << 11;
const P_REMOVED_FUNC: u32 = 1 << 12;
const P_UNUSED_NAME: u32 = 1 << 13;
const P_UNUSED_CATCH_PARAM: u32 = 1 << 14;
const P_REMOVED_CLASS: u32 = 1 << 15;
const P_COMPLEX_PARAMS: u32 = 1 << 16;
const P_STRICT_BODY: u32 = 1 << 17;
const P_COLLAPSE_PAIR: u32 = 1 << 18;

#[derive(Default)]
pub(crate) struct NodeFlags {
    flags: Vec<u8>,
    initial_len: usize,
    present: u32,
}

impl NodeFlags {
    /// Creates an empty flag table that allocates `initial_len` bytes on its
    /// first write so analysis-free runs (such as mangle-only) allocate nothing.
    #[inline]
    pub(crate) fn with_initial_len(initial_len: usize) -> Self {
        Self {
            flags: Vec::new(),
            initial_len,
            present: 0,
        }
    }

    /// Ensures the backing slice covers `0..len` and marks `presence` bits so
    /// tight bulk-write loops can write directly to the returned slice without
    /// per-element growth checks or repeated `present` updates.
    #[inline]
    pub(crate) fn bulk_mut(&mut self, len: usize, presence: u32) -> &mut [u8] {
        self.present |= presence;
        if self.flags.len() < len {
            let target = self.initial_len.max(len);
            self.flags.resize(target, 0);
        }
        &mut self.flags[..len]
    }

    #[inline(always)]
    pub(crate) fn mark_expr_present(&mut self, expr_bits: u8) {
        const _: () = {
            assert!(P_TWO_USE_FUNC == EXPR_TWO_USE_FUNC as u32);
            assert!(P_REPLACED == EXPR_REPLACED as u32);
            assert!(P_COLLAPSE_STABLE == EXPR_COLLAPSE_STABLE as u32);
            assert!(P_PURE_READ == EXPR_PURE_READ as u32);
            assert!(P_COLLAPSE_ASSIGNABLE == EXPR_COLLAPSE_ASSIGNABLE as u32);
        };
        self.present |= u32::from(expr_bits);
    }

    #[inline(always)]
    pub(crate) fn raw(&self, id: NodeId) -> u8 {
        self.flags.get(id.index()).copied().unwrap_or(0)
    }

    #[inline(always)]
    fn set(&mut self, id: NodeId, bit: u8, presence: u32) {
        self.present |= presence;
        let idx = id.index();
        if let Some(slot) = self.flags.get_mut(idx) {
            *slot |= bit;
            return;
        }
        self.set_grow(idx, bit);
    }

    #[cold]
    #[inline(never)]
    fn set_grow(&mut self, idx: usize, bit: u8) {
        let needed = idx + 1;
        let target = if self.flags.is_empty() {
            self.initial_len.max(needed)
        } else {
            let step = (self.flags.len() >> 3).max(64);
            needed.max(self.flags.len() + step)
        };
        self.flags.reserve_exact(target - self.flags.len());
        self.flags.resize(target, 0);
        self.flags[idx] = bit;
    }

    #[inline(always)]
    fn clear(&mut self, id: NodeId, bit: u8) {
        if let Some(slot) = self.flags.get_mut(id.index()) {
            *slot &= !bit;
        }
    }

    // ---- Domain 1: Expr flags ----

    #[inline(always)]
    pub(crate) fn set_two_use_func(&mut self, id: NodeId) {
        self.set(id, EXPR_TWO_USE_FUNC, P_TWO_USE_FUNC);
    }

    #[inline(always)]
    pub(crate) fn set_replaced(&mut self, id: NodeId) {
        self.set(id, EXPR_REPLACED, P_REPLACED);
    }

    #[inline(always)]
    pub(crate) fn clear_replaced(&mut self, id: NodeId) {
        self.clear(id, EXPR_REPLACED);
    }

    #[inline(always)]
    pub(crate) fn set_collapse_stable(&mut self, id: NodeId) {
        self.set(id, EXPR_COLLAPSE_STABLE, P_COLLAPSE_STABLE);
    }

    #[inline(always)]
    pub(crate) fn set_pure_read(&mut self, id: NodeId) {
        self.set(id, EXPR_PURE_READ, P_PURE_READ);
    }

    /// Copies the masked `Expr` flags from `orig_id` onto `new_id` in one load
    /// and (if non-zero) one store.
    #[inline]
    pub(crate) fn copy_expr_flags(&mut self, orig_id: NodeId, new_id: NodeId, mask: u8) {
        let copied = self.raw(orig_id) & mask;
        if copied != 0 {
            self.set(new_id, copied, u32::from(copied));
        }
    }

    #[inline(always)]
    pub(crate) fn is_two_use_func(&self, id: NodeId) -> bool {
        self.present & P_TWO_USE_FUNC != 0 && self.raw(id) & EXPR_TWO_USE_FUNC != 0
    }

    #[inline(always)]
    pub(crate) fn is_stable_base_non_two_use(&self, id: NodeId) -> bool {
        self.raw(id) & (EXPR_STABLE_BASE | EXPR_TWO_USE_FUNC) == EXPR_STABLE_BASE
    }

    #[inline(always)]
    pub(crate) fn is_replaced(&self, id: NodeId) -> bool {
        self.raw(id) & EXPR_REPLACED != 0
    }

    #[inline(always)]
    pub(crate) fn is_local_ref(&self, id: NodeId) -> bool {
        self.raw(id) & EXPR_LOCAL_REF != 0
    }

    #[inline(always)]
    pub(crate) fn is_collapse_stable(&self, id: NodeId) -> bool {
        self.raw(id) & EXPR_COLLAPSE_STABLE != 0
    }

    #[inline(always)]
    pub(crate) fn is_collapse_stable_or_captured(&self, id: NodeId, suspends: bool) -> bool {
        let bits = self.raw(id);
        let mask = if suspends {
            EXPR_COLLAPSE_STABLE
        } else {
            EXPR_COLLAPSE_STABLE | EXPR_COLLAPSE_CAPTURED
        };
        bits & mask != 0
    }

    #[inline(always)]
    pub(crate) fn is_pure_read(&self, id: NodeId) -> bool {
        self.raw(id) & EXPR_PURE_READ != 0
    }

    #[inline(always)]
    pub(crate) fn is_replaced_or_pure_read(&self, id: NodeId) -> bool {
        self.raw(id) & (EXPR_REPLACED | EXPR_PURE_READ) != 0
    }

    #[inline(always)]
    pub(crate) fn is_stable_base(&self, id: NodeId) -> bool {
        self.raw(id) & EXPR_STABLE_BASE != 0
    }

    #[inline(always)]
    pub(crate) fn has_collapse_assignable(&self) -> bool {
        self.present & P_COLLAPSE_ASSIGNABLE != 0
    }

    #[inline(always)]
    pub(crate) fn has_collapse_binding(&self) -> bool {
        self.present & P_COLLAPSE_BINDING != 0
    }

    #[inline(always)]
    pub(crate) fn has_collapse_pair(&self) -> bool {
        self.present & P_COLLAPSE_PAIR != 0
    }

    #[inline(always)]
    pub(crate) fn has_collapse_work(&self) -> bool {
        self.present & (P_COLLAPSE_BINDING | P_COLLAPSE_PAIR | P_COLLAPSE_ASSIGNABLE) != 0
    }

    // ---- Domain 2: BindingIdentifier flags ----

    #[inline(always)]
    pub(crate) fn set_unused(&mut self, id: NodeId) {
        self.set(id, BIND_UNUSED, P_UNUSED);
    }

    #[inline(always)]
    pub(crate) fn set_constant_binding(&mut self, id: NodeId) {
        self.set(id, BIND_CONSTANT, P_CONSTANT);
    }

    #[inline(always)]
    pub(crate) fn set_collapse_binding(&mut self, id: NodeId) {
        self.set(id, BIND_COLLAPSE, P_COLLAPSE_BINDING);
    }

    #[inline(always)]
    pub(crate) fn set_collapse_pair_binding(&mut self, id: NodeId) {
        self.set(id, BIND_COLLAPSE_PAIR, P_COLLAPSE_PAIR);
    }

    #[inline(always)]
    pub(crate) fn set_kept_const(&mut self, id: NodeId) {
        self.set(id, BIND_KEPT_CONST, P_KEPT_CONST);
    }

    #[inline(always)]
    pub(crate) fn set_removed_function(&mut self, id: NodeId) {
        self.set(id, BIND_REMOVED_FUNC, P_REMOVED_FUNC);
    }

    #[inline(always)]
    pub(crate) fn set_unused_name(&mut self, id: NodeId) {
        self.set(id, BIND_UNUSED_NAME, P_UNUSED_NAME);
    }

    #[inline(always)]
    pub(crate) fn set_unused_catch_param(&mut self, id: NodeId) {
        self.set(id, BIND_UNUSED_CATCH_PARAM, P_UNUSED_CATCH_PARAM);
    }

    #[inline(always)]
    pub(crate) fn set_removed_class(&mut self, id: NodeId) {
        self.set(id, BIND_REMOVED_CLASS, P_REMOVED_CLASS);
    }

    #[inline(always)]
    pub(crate) fn is_unused(&self, id: NodeId) -> bool {
        self.raw(id) & BIND_UNUSED != 0
    }

    #[inline(always)]
    pub(crate) fn is_kept_const(&self, id: NodeId) -> bool {
        self.present & P_KEPT_CONST != 0 && self.raw(id) & BIND_KEPT_CONST != 0
    }

    #[inline(always)]
    pub(crate) fn has_kept_consts(&self) -> bool {
        self.present & P_KEPT_CONST != 0
    }

    #[inline(always)]
    pub(crate) fn is_removed_function(&self, id: NodeId) -> bool {
        self.present & P_REMOVED_FUNC != 0 && self.raw(id) & BIND_REMOVED_FUNC != 0
    }

    #[inline(always)]
    pub(crate) fn is_unused_name(&self, id: NodeId) -> bool {
        self.present & P_UNUSED_NAME != 0 && self.raw(id) & BIND_UNUSED_NAME != 0
    }

    #[inline(always)]
    pub(crate) fn is_unused_catch_param(&self, id: NodeId) -> bool {
        self.present & P_UNUSED_CATCH_PARAM != 0 && self.raw(id) & BIND_UNUSED_CATCH_PARAM != 0
    }

    #[inline(always)]
    pub(crate) fn is_removed_class(&self, id: NodeId) -> bool {
        self.present & P_REMOVED_CLASS != 0 && self.raw(id) & BIND_REMOVED_CLASS != 0
    }

    // ---- Domain 3: FormalParameters flags ----

    #[inline(always)]
    pub(crate) fn set_complex_params(&mut self, id: NodeId) {
        self.set(id, PARAMS_COMPLEX, P_COMPLEX_PARAMS);
    }

    #[inline(always)]
    pub(crate) fn has_complex_params(&self) -> bool {
        self.present & P_COMPLEX_PARAMS != 0
    }

    #[inline(always)]
    pub(crate) fn is_complex_params(&self, id: NodeId) -> bool {
        self.present & P_COMPLEX_PARAMS != 0 && self.raw(id) & PARAMS_COMPLEX != 0
    }

    // ---- Domain 4: FunctionBody flags ----

    #[inline(always)]
    pub(crate) fn set_strict_body(&mut self, id: NodeId) {
        self.set(id, BODY_STRICT, P_STRICT_BODY);
    }

    #[inline(always)]
    pub(crate) fn is_strict_body(&self, id: NodeId) -> bool {
        self.present & P_STRICT_BODY != 0 && self.raw(id) & BODY_STRICT != 0
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::NodeId;

    use super::{
        BIND_COLLAPSE, BIND_COLLAPSE_PAIR, EXPR_CLONE_MOVABLE, EXPR_LOCAL_REF, NodeFlags,
        P_LOCAL_REF,
    };

    #[test]
    fn flags_growth_and_copy() {
        let mut flags = NodeFlags::with_initial_len(16);
        let a = NodeId::from_usize(4);
        let b = NodeId::from_usize(200);
        assert!(!flags.is_replaced(a));
        assert!(!flags.is_replaced(b));

        flags.set_replaced(a);
        flags.set_pure_read(a);
        flags.set_collapse_stable(a);
        flags.bulk_mut(16, P_LOCAL_REF)[a.index()] |= EXPR_LOCAL_REF;
        assert!(flags.is_replaced_or_pure_read(a));
        assert!(flags.is_local_ref(a));
        assert!(flags.is_collapse_stable(a));

        flags.copy_expr_flags(a, b, EXPR_CLONE_MOVABLE);
        assert!(flags.is_pure_read(b));
        assert!(flags.is_local_ref(b));
        assert!(flags.is_collapse_stable(b));
        assert!(!flags.is_replaced(b));

        flags.clear_replaced(a);
        assert!(!flags.is_replaced(a));
        assert!(flags.is_pure_read(a));

        let c = NodeId::from_usize(7);
        let d = NodeId::from_usize(8);
        assert!(!flags.has_collapse_work());
        assert!(!flags.has_collapse_assignable());
        assert!(!flags.has_collapse_binding());
        assert!(!flags.has_collapse_pair());
        flags.set_collapse_pair_binding(c);
        assert!(flags.has_collapse_work());
        assert!(flags.has_collapse_pair());
        assert!(!flags.has_collapse_binding());
        assert_ne!(flags.raw(c) & BIND_COLLAPSE_PAIR, 0);
        assert_eq!(flags.raw(c) & BIND_COLLAPSE, 0);
        assert!(!flags.is_unused_catch_param(c));
        flags.set_collapse_binding(d);
        assert!(flags.has_collapse_binding());
        assert_ne!(flags.raw(d) & BIND_COLLAPSE, 0);
        assert_eq!(flags.raw(d) & BIND_COLLAPSE_PAIR, 0);
    }
}
