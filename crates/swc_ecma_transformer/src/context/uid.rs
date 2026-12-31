use swc_next_allocator::{IndexSlice, IndexVec};
use swc_next_ecma_ast::{Ast, AstUtf8, AstWtf8, NodeKindData, ReferenceId, SymbolId};
use swc_next_ecma_semantic::DeclarationIterator;

use super::{StringId, StringInterner};

/// Tracks names used in one collision domain using dense [`StringId`] slots.
///
/// Each slot stores `0` when unused, or the next suffix (`>= 1`) to try for
/// that base name once observed or reserved.
#[derive(Debug, Default)]
pub(crate) struct UidGenerator {
    next_suffix: IndexVec<StringId, u64>,
}

impl UidGenerator {
    pub(crate) fn from_source<'a>(
        ast: &Ast<'a>,
        interner: &mut StringInterner<'a>,
        symbols: &IndexSlice<SymbolId, [AstWtf8]>,
        declarations: DeclarationIterator<'_>,
        references: &IndexSlice<ReferenceId, [AstUtf8]>,
    ) -> Self {
        let mut names = Self::default();
        for &name in symbols {
            names.observe_id(interner.intern_wtf8(ast, name));
        }
        // Merged TypeScript declarations can have different source names
        // while sharing a canonical symbol, notably default exports.
        for entry in declarations {
            if let NodeKindData::BindingIdentifier(identifier) =
                ast.kind_data(entry.declaration.node)
            {
                names.observe_id(interner.intern_utf8(ast, identifier.name(ast)));
            }
        }
        for &name in references {
            names.observe_id(interner.intern_utf8(ast, name));
        }
        names
    }

    #[inline]
    fn observe_id(&mut self, id: StringId) {
        if id.index() >= self.next_suffix.len() {
            self.next_suffix.resize(id.index() + 1, 0);
        }
        if self.next_suffix[id] == 0 {
            self.next_suffix[id] = 1;
        }
    }

    #[inline]
    pub(crate) fn observe_str(&mut self, interner: &mut StringInterner<'_>, name: &str) {
        let id = interner.intern_copy(name.as_bytes());
        self.observe_id(id);
    }

    #[inline]
    fn is_used(&self, id: StringId) -> bool {
        self.next_suffix.get(id).copied().unwrap_or(0) != 0
    }

    #[inline]
    fn set_next_suffix(&mut self, id: StringId, value: u64) {
        if id.index() >= self.next_suffix.len() {
            self.next_suffix.resize(id.index() + 1, 0);
        }
        self.next_suffix[id] = value;
    }

    /// Reserves and interns an available generated name based on `base`.
    ///
    /// The unsuffixed base is preferred. If it is occupied, suffixes start at
    /// `min_suffix`, for example `next_name(..., "_temp", 2)` produces `_temp2`.
    pub(crate) fn next_name<'a>(
        &mut self,
        ast: &mut Ast<'a>,
        interner: &mut StringInterner<'a>,
        base: &str,
        min_suffix: u64,
    ) -> AstUtf8 {
        debug_assert!(min_suffix > 0, "generated name suffix must be positive");
        let base_id = interner.intern_copy(base.as_bytes());
        if !self.is_used(base_id) {
            self.set_next_suffix(base_id, min_suffix);
            return ast.add_utf8(base);
        }

        let mut suffix = self.next_suffix[base_id].max(min_suffix);
        let mut stack_buf = [0u8; 128];
        let base_bytes = base.as_bytes();
        let use_stack = base_bytes.len() + 20 <= stack_buf.len();
        if use_stack {
            stack_buf[..base_bytes.len()].copy_from_slice(base_bytes);
        }

        loop {
            if use_stack {
                let total_len = write_u64_decimal(suffix, &mut stack_buf[base_bytes.len()..])
                    + base_bytes.len();
                let candidate = &stack_buf[..total_len];
                if !interner
                    .lookup_bytes(candidate)
                    .is_some_and(|id| self.is_used(id))
                {
                    // SAFETY: `base` is valid UTF-8 and decimal digits are ASCII.
                    let candidate_str = unsafe { std::str::from_utf8_unchecked(candidate) };
                    let handle = ast.add_utf8(candidate_str);
                    let cand_id = interner.intern_utf8(ast, handle);
                    self.set_next_suffix(cand_id, min_suffix);
                    let next_suffix = suffix
                        .checked_add(1)
                        .expect("generated name suffix overflow");
                    self.set_next_suffix(base_id, next_suffix);
                    return handle;
                }
            } else {
                let candidate = format!("{base}{suffix}");
                if !interner
                    .lookup_bytes(candidate.as_bytes())
                    .is_some_and(|id| self.is_used(id))
                {
                    let handle = ast.add_utf8(&candidate);
                    let cand_id = interner.intern_utf8(ast, handle);
                    self.set_next_suffix(cand_id, min_suffix);
                    let next_suffix = suffix
                        .checked_add(1)
                        .expect("generated name suffix overflow");
                    self.set_next_suffix(base_id, next_suffix);
                    return handle;
                }
            }

            suffix = suffix
                .checked_add(1)
                .expect("generated name suffix overflow");
        }
    }
}

#[inline]
pub(crate) fn write_u64_decimal(mut value: u64, dst: &mut [u8]) -> usize {
    let mut tmp = [0u8; 20];
    let mut pos = tmp.len();
    loop {
        pos -= 1;
        tmp[pos] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    let len = tmp.len() - pos;
    dst[..len].copy_from_slice(&tmp[pos..]);
    len
}
