use rustc_hash::FxHashMap;
use swc_next_allocator::{CloneIn, IndexSlice};
use swc_next_ecma_ast::{Ast, AstUtf8, AstWtf8, NodeKindData, ReferenceId, SymbolId};
use swc_next_ecma_semantic::{DeclarationIterator, ScopeModel, Semantic};

/// Names occupied at the first reservation. The mutable model can append
/// bindings and references as lowering proceeds.
#[derive(Debug)]
struct SourceCounts {
    symbols: usize,
    references: usize,
}

/// A spelling maps to the next suffix to try, including names reserved by
/// other plug-ins. Borrow stable spellings from the source or the AST arena.
#[derive(Debug)]
pub(crate) struct UidGenerator<'a> {
    next_suffix: FxHashMap<&'a [u8], u64>,
    deferred: Option<SourceCounts>,
}

impl<'a> UidGenerator<'a> {
    pub(crate) fn from_source(
        ast: &Ast<'a>,
        symbols: &IndexSlice<SymbolId, [AstWtf8]>,
        declarations: DeclarationIterator<'_>,
        references: &IndexSlice<ReferenceId, [AstUtf8]>,
        is_typescript: bool,
        additional_names: impl Iterator<Item = ReferenceId>,
    ) -> Self {
        // Most generated bindings start with '_'. Appending a numeric
        // suffix preserves that prefix, so other spellings cannot collide.
        let mut next_suffix = FxHashMap::default();
        for &name in symbols {
            let key = ast.get_wtf8(name).as_bytes();
            if key.starts_with(b"_") {
                next_suffix.insert(key, 1);
            }
        }
        // Merged TypeScript declarations can have different source names
        // while sharing a canonical symbol, notably default exports. Capture
        // these aliases before their binding nodes can be rewritten.
        if is_typescript {
            for entry in declarations {
                let decl = entry.declaration;
                if let NodeKindData::BindingIdentifier(binding) = ast.kind_data(decl.node)
                    && AstWtf8::from(binding.name(ast)) != symbols[decl.symbol]
                {
                    next_suffix.insert(ast.get_utf8(binding.name(ast)).as_bytes(), 1);
                }
            }
        }
        for id in additional_names {
            let key = ast.get_utf8(references[id]).as_bytes();
            if key.starts_with(b"_") {
                next_suffix.insert(key, 1);
            }
        }
        Self {
            next_suffix,
            deferred: Some(SourceCounts {
                symbols: symbols.len(),
                references: references.len(),
            }),
        }
    }

    /// Refresh only inserts references to source bindings and names it has
    /// already reserved. Rebinding can renumber entries, so take the new
    /// boundaries while retaining callback roots and generated suffixes.
    pub(crate) fn after_refresh(&mut self, semantic: &Semantic<'_>) {
        self.deferred = Some(SourceCounts {
            symbols: semantic.symbol_names().len(),
            references: semantic.reference_names().len(),
        });
    }

    /// A wrapper parameter such as `State2` can collide with any source
    /// spelling, including a free read. Expand the index at most once.
    pub(crate) fn include_other_prefixes(&mut self, ast: &Ast<'a>, model: &ScopeModel<'a>) {
        let Some(counts) = self.deferred.take() else {
            return;
        };
        for &name in model.symbol_names().iter().take(counts.symbols) {
            self.next_suffix
                .entry(ast.get_wtf8(name).as_bytes())
                .or_insert(1);
        }
        for id in model
            .additional_name_references()
            .take_while(|id| id.index() < counts.references)
        {
            self.next_suffix
                .entry(ast.get_utf8(model.reference_names()[id]).as_bytes())
                .or_insert(1);
        }
    }

    pub(crate) fn observe_str(&mut self, ast: &Ast<'a>, name: &str) {
        if !self.next_suffix.contains_key(name.as_bytes()) {
            self.next_suffix
                .insert(name.as_bytes().clone_in(ast.allocator()), 1);
        }
    }

    /// Prefer the unsuffixed base. When occupied, start at `min_suffix`,
    /// for example `next_name(..., "_temp", 2)` produces `_temp2`.
    pub(crate) fn next_name(&mut self, ast: &mut Ast<'a>, base: &str, min_suffix: u64) -> AstUtf8 {
        debug_assert!(min_suffix > 0);
        debug_assert!(base.starts_with('_') || self.deferred.is_none());
        let Some(&next) = self.next_suffix.get(base.as_bytes()) else {
            return self.reserve(ast, base, min_suffix);
        };

        let mut suffix = next.max(min_suffix);
        let mut buffer = [0; 128];
        let short = base.len() + 20 <= buffer.len();
        if short {
            buffer[..base.len()].copy_from_slice(base.as_bytes());
        }
        let handle = loop {
            let long;
            let candidate = if short {
                let len = write_u64_decimal(suffix, &mut buffer[base.len()..]);
                std::str::from_utf8(&buffer[..base.len() + len]).unwrap()
            } else {
                long = format!("{base}{suffix}");
                &long
            };
            if !self.next_suffix.contains_key(candidate.as_bytes()) {
                break self.reserve(ast, candidate, min_suffix);
            }
            suffix = suffix
                .checked_add(1)
                .expect("generated name suffix overflow");
        };
        *self.next_suffix.get_mut(base.as_bytes()).unwrap() = suffix
            .checked_add(1)
            .expect("generated name suffix overflow");
        handle
    }

    fn reserve(&mut self, ast: &mut Ast<'a>, name: &str, min_suffix: u64) -> AstUtf8 {
        let handle = ast.add_utf8(name);
        self.next_suffix
            .insert(ast.get_utf8(handle).as_bytes(), min_suffix);
        handle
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
