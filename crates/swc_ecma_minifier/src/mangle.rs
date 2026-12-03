//! Name assignment for local bindings.
//!
//! Each mangled symbol gets a slot, and slots get names. A symbol can take any
//! slot except those of the other symbols of its scope and of the outer
//! symbols that occur in its scope, so an inner name never captures a
//! reference to an outer one, while inner scopes reuse the names of outer
//! bindings they do not reference. The most frequently used slots get the
//! shortest names. Generated names avoid every name that is not mangled, so
//! they never capture a global or an unmangled binding either.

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

const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_";
const REST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_0123456789";

/// Returns the `index`th name in order of length. The first character varies
/// fastest.
fn name(mut index: usize) -> String {
    let mut name = String::new();
    name.push(char::from(FIRST[index % FIRST.len()]));
    index /= FIRST.len();
    while index > 0 {
        index -= 1;
        name.push(char::from(REST[index % REST.len()]));
        index /= REST.len();
    }
    name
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
            let mut slot = 0;
            for &(_, id, count) in &own {
                while blocked.get(slot).is_some_and(|&mark| mark == stamp) {
                    slot += 1;
                }
                if frequencies.len() <= slot {
                    frequencies.push(0);
                }
                frequencies[slot] += count;
                slots[id.index()] = slot as u32;
                slot += 1;
            }
        }

        let generated: Vec<String> = (0..)
            .map(name)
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
    use super::name;

    #[test]
    fn names() {
        assert_eq!(name(0), "a");
        assert_eq!(name(53), "_");
        assert_eq!(name(54), "aa");
        assert_eq!(name(55), "ba");
        assert_eq!(name(54 + 54), "ab");
        assert_eq!(name(54 + 54 * 64 - 1), "_9");
        assert_eq!(name(54 + 54 * 64), "aaa");
    }
}
