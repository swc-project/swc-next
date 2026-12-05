//! Name assignment for local bindings.
//!
//! Each mangled symbol gets a slot, and slots get names. A symbol can take any
//! slot except those of the other symbols of its scope and of the outer
//! symbols that occur in its scope, so an inner name never captures a
//! reference to an outer one, while inner scopes reuse the names of outer
//! bindings they do not reference. A sloppy block function also avoids the
//! names that its Annex B `var` binding could overwrite or shadow. The most
//! frequently used slots get the shortest names, made of the characters that
//! the rest of the output uses most. Generated names avoid every name that is
//! not mangled, so they never capture a global or an unmangled binding either.

use std::cmp::Reverse;

use rustc_hash::FxHashSet;
use swc_next_allocator::Idx;
use swc_next_ecma_ast::{Ast, NodeId, NodeKind, NodeKindData, ScopeId, SymbolId};
use swc_next_ecma_semantic::{
    Declaration, NameResolution, Semantic, SymbolFlags, scope::ScopeKind,
};

use crate::dynamic::DynamicScopes;

/// Sentinel for a node that keeps its name.
const KEPT: u32 = u32::MAX;

/// New names for the binding and reference nodes of mangled symbols.
#[derive(Default)]
pub(crate) struct Renames {
    /// Symbol of each renamed node, indexed by node id, or `KEPT`.
    nodes: Vec<u32>,
    /// Slot of each symbol, or `KEPT`.
    slots: Vec<u32>,
    /// Name of each slot.
    pub(crate) names: Vec<String>,
}

/// Words that cannot name a binding, and names whose bindings behave
/// differently.
const RESERVED: &str = "do if in for let new try var case else enum eval null this true void \
    with await break catch class const false super throw while yield delete export import \
    public return static switch typeof default extends finally package private continue \
    debugger function arguments interface protected implements instanceof";

/// The characters that can start a name, in default order.
const FIRST: &[u8; 54] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_";
/// The characters that can continue a name, in default order.
const REST: &[u8; 64] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_0123456789";

/// The characters of generated names, ordered so that frequent names use the
/// characters that the rest of the output uses most. Output with fewer
/// distinct characters compresses better.
struct Alphabet {
    first: [u8; 54],
    rest: [u8; 64],
}

impl Alphabet {
    /// Orders the characters by `frequencies`, most frequent first. Ties keep
    /// the default order.
    fn new(frequencies: &[i64; 256]) -> Self {
        let mut rest = *REST;
        rest.sort_by_key(|&char| Reverse(frequencies[usize::from(char)]));
        let mut first = *FIRST;
        let mut chars = rest.iter().filter(|char| !char.is_ascii_digit());
        first.fill_with(|| *chars.next().unwrap());
        Self { first, rest }
    }

    /// Returns the `index`th name in order of length. The first character
    /// varies fastest.
    fn name(&self, mut index: usize) -> String {
        let mut name = String::new();
        name.push(char::from(self.first[index % self.first.len()]));
        index /= self.first.len();
        while index > 0 {
            index -= 1;
            name.push(char::from(self.rest[index % self.rest.len()]));
            index /= self.rest.len();
        }
        name
    }
}

/// The size of a block of source text sampled for character frequencies.
const SAMPLE_BLOCK: usize = 4096;
/// The number of sampled blocks above which blocks are skipped.
const SAMPLE_BLOCKS: usize = 256;

/// Estimates how often each character occurs in the output from the source
/// text without the names of mangled symbols (`renamed_chars`). Comments,
/// whitespace, and punctuation are counted too; they hardly change the order
/// of the name characters.
fn char_frequencies(ast: &Ast<'_>, renamed_chars: &[i64; 256]) -> [i64; 256] {
    let source = ast.source().as_bytes();
    // Only the order matters, so a large source is sampled: one block of
    // every `stride`, scaled back up.
    let blocks = source.len().div_ceil(SAMPLE_BLOCK);
    let stride = blocks.div_ceil(SAMPLE_BLOCKS).max(1);
    // Separate tables avoid a dependency between repeated bytes.
    let mut tables = [[0u32; 256]; 4];
    for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
        let (chunks, remainder) = block.as_chunks::<4>();
        for chunk in chunks {
            for (table, &byte) in tables.iter_mut().zip(chunk) {
                table[usize::from(byte)] += 1;
            }
        }
        for &byte in remainder {
            tables[0][usize::from(byte)] += 1;
        }
    }
    let mut frequencies = [0i64; 256];
    for table in &tables {
        for (frequency, &count) in frequencies.iter_mut().zip(table) {
            *frequency += i64::from(count) * stride as i64;
        }
    }
    for (frequency, renamed) in frequencies.iter_mut().zip(renamed_chars) {
        *frequency -= renamed;
    }
    frequencies
}

impl Renames {
    /// Plans names for the symbols of `semantic` that only local code can see.
    ///
    /// Symbols that dynamic name lookup can see keep their names.
    pub(crate) fn build(ast: &Ast<'_>, semantic: &Semantic<'_>, dynamic: &DynamicScopes) -> Self {
        let program = ast.root_program().node_id();
        let mut reserved: FxHashSet<&[u8]> = RESERVED
            .split_ascii_whitespace()
            .map(str::as_bytes)
            .collect();
        let scopes = ScopeTree::build(ast, semantic);
        let symbol_count = semantic
            .iter_symbols()
            .last()
            .map_or(0, |entry| entry.id.index() + 1);
        for entry in semantic.iter_references() {
            if entry.reference.symbol.is_none() {
                reserved.insert(ast.get_utf8(entry.reference.name).as_bytes());
            }
        }

        // The symbol of each renamed node.
        let mut nodes = vec![KEPT; ast.node_count()];
        let mut symbols = Lists::new(scopes.parents.len());
        // The mangled symbols that occur in each scope or its descendants but
        // belong to an ancestor. A symbol of the scope must not take their
        // slots, or it would capture their references.
        let mut enclosing = Enclosing {
            parents: &scopes.parents,
            marks: vec![KEPT; scopes.parents.len()],
            symbols: Lists::new(scopes.parents.len()),
        };
        // The characters of the mangled names in the source text.
        let mut renamed_chars = [0i64; 256];
        for entry in semantic.iter_symbols() {
            let id = entry.id;
            let home = semantic.scope_of_symbol(id);
            let name = ast.get_wtf8(entry.symbol.name).as_bytes();
            let count = if keeps_name(semantic, dynamic, id, home, name, program) {
                None
            } else {
                mark_occurrences(ast, semantic, &scopes, &mut enclosing, &mut nodes, id, home)
            };
            let Some(count) = count else {
                reserved.insert(name);
                continue;
            };
            for &byte in name {
                renamed_chars[usize::from(byte)] += i64::from(count);
            }
            // The name of a function expression is declared first but takes a
            // slot last, so that it does not shift the parameters.
            let last = entry
                .symbol
                .flags
                .contains(SymbolFlags::FUNCTION_EXPRESSION);
            symbols.push(home, (last, id, count));
        }

        // Each symbol takes the lowest slot that no symbol of its scope and no
        // enclosed symbol uses. Scopes are created before their descendants,
        // in id order, so ancestor symbols have slots already.
        let mut slots = vec![KEPT; symbol_count];
        let mut blocked: Vec<u32> = Vec::new();
        let mut frequencies: Vec<u32> = Vec::new();
        let mut own = Vec::new();
        // The slots that the names visible in an Annex B hoist target use.
        let mut hoisted: Option<(ScopeId, Vec<u32>)> = None;
        for entry in semantic.iter_scopes() {
            let scope = entry.id.index();
            let stamp = scope as u32;
            let mut block = |slot: u32| {
                let slot = slot as usize;
                if blocked.len() <= slot {
                    blocked.resize(slot + 1, KEPT);
                }
                blocked[slot] = stamp;
            };
            for id in enclosing.symbols.iter(entry.id) {
                let slot = slots[id.index()];
                if slot != KEPT {
                    block(slot);
                }
            }
            // A lexical declaration of a function body or a `catch` block
            // cannot redeclare a parameter even in a separate scope, and the
            // `var` declarations of a separate function body start with the
            // value of the parameter of the same name.
            if let Some(parent) = entry.scope.parent
                && separates_parameters(ast, semantic, entry.scope.kind, entry.scope.node, parent)
            {
                for (_, id, _) in symbols.iter(parent) {
                    block(slots[id.index()]);
                }
            }
            // Symbols take slots in declaration order, so the parameters of
            // different functions get the same names, which compresses better.
            own.clear();
            own.extend(symbols.iter(entry.id));
            own.sort_unstable();
            let taken = |blocked: &[u32], slot: usize| blocked.get(slot) == Some(&stamp);
            let mut slot = 0;
            for &(_, id, count) in &own {
                while taken(&blocked, slot) {
                    slot += 1;
                }
                let mut chosen = slot;
                // A sloppy block function that a lexical name keeps from
                // Annex B hoisting can lose that name. Its new name must then
                // be unused where it would hoist to, or the hoisted `var`
                // would overwrite or shadow a binding there.
                if let Some(target) = annex_b_target(semantic, id) {
                    let avoided = match &mut hoisted {
                        Some((scope, avoided)) if *scope == target => avoided,
                        hoisted => {
                            let mut avoided: Vec<u32> = symbols
                                .iter(target)
                                .map(|(_, id, _)| id)
                                .chain(enclosing.symbols.iter(target))
                                .map(|id| slots[id.index()])
                                .collect();
                            avoided.sort_unstable();
                            &mut hoisted.insert((target, avoided)).1
                        }
                    };
                    while taken(&blocked, chosen) || avoided.binary_search(&(chosen as u32)).is_ok()
                    {
                        chosen += 1;
                    }
                }
                if frequencies.len() <= chosen {
                    frequencies.resize(chosen + 1, 0);
                }
                frequencies[chosen] += count;
                slots[id.index()] = chosen as u32;
                if chosen == slot {
                    slot += 1;
                } else {
                    if blocked.len() <= chosen {
                        blocked.resize(chosen + 1, KEPT);
                    }
                    blocked[chosen] = stamp;
                }
            }
        }

        let alphabet = Alphabet::new(&char_frequencies(ast, &renamed_chars));
        let generated: Vec<String> = (0..)
            .map(|index| alphabet.name(index))
            .filter(|name| !reserved.contains(name.as_bytes()))
            .take(frequencies.len())
            .collect();
        // The most frequently used slots get the shortest names. Names of the
        // same length go to slots in slot order, so that the symbols at the
        // same position in different scopes, such as the first parameters,
        // share a name, which compresses better.
        let mut order: Vec<u32> = (0..frequencies.len() as u32).collect();
        order.sort_by_key(|&slot| Reverse(frequencies[slot as usize]));
        let mut names = vec![String::new(); frequencies.len()];
        let mut start = 0;
        for length in generated.chunk_by(|a, b| a.len() == b.len()) {
            let slots = &mut order[start..start + length.len()];
            slots.sort_unstable();
            for (&slot, name) in slots.iter().zip(length) {
                names[slot as usize] = name.clone();
            }
            start += length.len();
        }
        Self {
            nodes,
            slots,
            names,
        }
    }

    /// The slot of a renamed node.
    pub(crate) fn slot(&self, node: NodeId) -> Option<usize> {
        let symbol = *self.nodes.get(node.index())?;
        (symbol != KEPT).then(|| self.slots[symbol as usize] as usize)
    }
}

/// Whether the bindings of a scope must not reuse the slots of the
/// parameters in its parent: the separate body of a function with parameter
/// expressions, and the block of a `catch` clause whose parameter has them.
fn separates_parameters(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    kind: ScopeKind,
    node: NodeId,
    parent: ScopeId,
) -> bool {
    match kind {
        ScopeKind::FunctionBody => true,
        ScopeKind::Block => match ast.kind_data(semantic.scope(parent).node) {
            NodeKindData::CatchClause(catch) => catch.body(ast).node_id() == node,
            _ => false,
        },
        _ => false,
    }
}

/// The scope that the `var` binding of a function declaration would hoist to
/// under Annex B if no lexical declaration of its name prevented it: the
/// function scope of an ordinary sloppy function declared in a block or as the
/// body of an `if` statement.
fn annex_b_target(semantic: &Semantic<'_>, id: SymbolId) -> Option<ScopeId> {
    let flags = semantic.symbol(id).flags;
    if !flags.contains(SymbolFlags::FUNCTION)
        || flags.intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION)
    {
        return None;
    }
    let home = semantic.scope(semantic.scope_of_symbol(id));
    // The name of an `if` statement body is local to the function's own scope.
    let block = if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) {
        semantic.scope(home.parent?)
    } else if home.kind.is_hoist_target() || home.flags.strict {
        return None;
    } else {
        home
    };
    Some(block.hoist_target)
}

/// Records the scopes that each mangled symbol occurs in, between an
/// occurrence and the scope of the symbol.
struct Enclosing<'a> {
    parents: &'a [Option<ScopeId>],
    /// The symbol that last marked each scope.
    marks: Vec<u32>,
    /// The symbols that occur in each scope.
    symbols: Lists<SymbolId>,
}

impl Enclosing<'_> {
    /// Marks the scopes from `scope` up to `home`, excluding `home`. Returns
    /// `false` if `home` is not an ancestor of `scope`.
    fn mark(&mut self, scope: ScopeId, home: ScopeId, id: SymbolId) -> bool {
        let mut scope = Some(scope);
        let mark = id.index() as u32;
        while let Some(current) = scope {
            // A marked scope means the path above it is marked already.
            if current == home || self.marks[current.index()] == mark {
                return true;
            }
            self.marks[current.index()] = mark;
            self.symbols.push(current, id);
            scope = self.parents[current.index()];
        }
        false
    }
}

/// A list of values for each scope, in reverse order of insertion.
struct Lists<T> {
    /// Index of the last value of each list, or `KEPT`.
    heads: Vec<u32>,
    /// Values and the index of the previous value of their list.
    values: Vec<(T, u32)>,
}

impl<T: Copy> Lists<T> {
    fn new(len: usize) -> Self {
        Self {
            heads: vec![KEPT; len],
            values: Vec::new(),
        }
    }

    fn push(&mut self, scope: ScopeId, value: T) {
        let head = &mut self.heads[scope.index()];
        self.values.push((value, *head));
        *head = (self.values.len() - 1) as u32;
    }

    fn iter(&self, scope: ScopeId) -> impl Iterator<Item = T> + '_ {
        let mut next = self.heads[scope.index()];
        std::iter::from_fn(move || {
            let (value, previous) = *self.values.get(next as usize)?;
            next = previous;
            Some(value)
        })
    }
}

/// The parent of each scope, and the source range of its node.
struct ScopeTree {
    parents: Vec<Option<ScopeId>>,
    ranges: Vec<(u32, u32)>,
    /// The id after the last descendant of each scope. Scopes are created
    /// before their descendants, in id order.
    ends: Vec<u32>,
    /// Whether the ranges start in id order.
    sorted: bool,
}

impl ScopeTree {
    fn build(ast: &Ast<'_>, semantic: &Semantic<'_>) -> Self {
        let mut parents = Vec::new();
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        let mut sorted = true;
        for entry in semantic.iter_scopes() {
            parents.push(entry.scope.parent);
            let span = ast.span(entry.scope.node);
            sorted &= ranges.last().is_none_or(|&(start, _)| start <= span.start);
            ranges.push((span.start, span.end));
        }
        let mut ends: Vec<u32> = (1..=parents.len() as u32).collect();
        for (index, parent) in parents.iter().enumerate().rev() {
            if let Some(parent) = parent {
                ends[parent.index()] = ends[parent.index()].max(ends[index]);
            }
        }
        Self {
            parents,
            ranges,
            ends,
            sorted,
        }
    }

    /// The innermost scope that contains a declaration. A `var` declaration
    /// belongs to the enclosing function, but can be nested in blocks.
    fn lexical_scope(&self, ast: &Ast<'_>, declaration: Declaration) -> ScopeId {
        let home = declaration.scope;
        if !declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
            || declaration
                .flags
                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
        {
            return home;
        }
        let position = ast.span(declaration.node).start;
        let contains = |scope: usize| {
            let (start, end) = self.ranges[scope];
            start <= position && position < end
        };
        // Ranges nest, so the innermost descendant that contains the position
        // is the last one in id order.
        let descendants = home.index() + 1..self.ends[home.index()] as usize;
        let innermost = if self.sorted {
            // The innermost scope is the last descendant that starts before
            // the position or one of its ancestors.
            let ranges = &self.ranges[descendants.clone()];
            let count = ranges.partition_point(|&(start, _)| start <= position);
            let mut scope = count.checked_sub(1).map(|count| descendants.start + count);
            while let Some(current) = scope
                && !contains(current)
            {
                scope = self.parents[current]
                    .filter(|&parent| parent != home)
                    .map(ScopeId::index);
            }
            scope
        } else {
            descendants.rev().find(|&scope| contains(scope))
        };
        innermost.map_or(home, ScopeId::from_usize)
    }
}

/// Whether a symbol must keep its name for a reason other than its
/// occurrences.
fn keeps_name(
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    id: SymbolId,
    home: ScopeId,
    name: &[u8],
    program: NodeId,
) -> bool {
    // Linked symbols share one name across scopes.
    semantic.linked_symbols(id).nth(1).is_some()
        // Top-level names are visible to other scripts and modules.
        || semantic.scope(home).node == program
        // `eval` and `with` look names up at run time.
        || dynamic.contains(semantic, id)
        // `var arguments` keeps the arguments object, and the shorthand `{ __proto__ }`
        // defines an own property where `{ __proto__: a }` sets the prototype.
        || matches!(name, b"arguments" | b"__proto__")
}

/// Records the scopes that the declarations and uses of a symbol occur in and
/// maps their nodes to the symbol. Returns their count, or `None` when the
/// symbol must keep its name.
fn mark_occurrences(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    scopes: &ScopeTree,
    enclosing: &mut Enclosing<'_>,
    nodes: &mut [u32],
    id: SymbolId,
    home: ScopeId,
) -> Option<u32> {
    let mut count = 0;
    let mut renamable = true;
    for declaration in semantic.declarations(id) {
        // A `var` declaration in a block also conflicts with the block's
        // bindings, as in `{ let a; var a }`.
        let scope = scopes.lexical_scope(ast, declaration);
        if ast.node_kind(declaration.node) != NodeKind::BindingIdentifier
            || !enclosing.mark(scope, home, id)
        {
            renamable = false;
            break;
        }
        nodes[declaration.node.index()] = id.index() as u32;
        count += 1;
    }
    if renamable {
        for &reference in semantic.uses(id) {
            let reference = semantic.reference(reference);
            if !matches!(reference.resolution(), NameResolution::Resolved(_))
                || ast.node_kind(reference.node) != NodeKind::IdentifierReference
                // Keep a symbol whose uses are outside its scope.
                || !enclosing.mark(reference.scope, home, id)
            {
                renamable = false;
                break;
            }
            nodes[reference.node.index()] = id.index() as u32;
            count += 1;
        }
    }
    if renamable {
        return Some(count);
    }
    // The scopes marked for this symbol stay marked, but a kept symbol has no
    // slot to block.
    for declaration in semantic.declarations(id) {
        nodes[declaration.node.index()] = KEPT;
    }
    for &reference in semantic.uses(id) {
        nodes[semantic.reference(reference).node.index()] = KEPT;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::Alphabet;

    #[test]
    fn names() {
        let alphabet = Alphabet::new(&[0; 256]);
        assert_eq!(alphabet.name(0), "a");
        assert_eq!(alphabet.name(53), "_");
        assert_eq!(alphabet.name(54), "aa");
        assert_eq!(alphabet.name(55), "ba");
        assert_eq!(alphabet.name(54 + 54), "ab");
        assert_eq!(alphabet.name(54 + 54 * 64 - 1), "_9");
        assert_eq!(alphabet.name(54 + 54 * 64), "aaa");
    }

    #[test]
    fn frequencies() {
        let mut frequencies = [0; 256];
        frequencies[usize::from(b'e')] = 3;
        frequencies[usize::from(b'1')] = 2;
        frequencies[usize::from(b't')] = 1;
        let alphabet = Alphabet::new(&frequencies);
        assert_eq!(alphabet.name(0), "e");
        assert_eq!(alphabet.name(1), "t");
        assert_eq!(alphabet.name(2), "a");
        assert_eq!(alphabet.name(54), "ee");
        assert_eq!(alphabet.name(54 + 54), "e1");
    }
}
