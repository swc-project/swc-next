//! Mangling for class private names (`#field`, `#method`).
//!
//! Shortens private identifiers per class hierarchy, reusing names across
//! sibling classes while avoiding collisions with enclosing classes and
//! reserved names. Skipped when `eval`, decorators, or `keep_fn_names` /
//! `keep_class_names` can observe the original name.
//!
//! ```js
//! // Before
//! class Counter {
//!   #value = 0;
//!   #increment() { this.#value++; }
//! }
//!
//! // After
//! class Counter {
//!   #a = 0;
//!   #b() { this.#a++; }
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, ClassBody, ClassElementData, ExprData, NodeId, NodeKind, NodeKindData, NodeVisitor,
    PrivateIdentifier, PropertyKey, PropertyKeyData, WalkAction, WalkFilter,
};
use swc_next_ecma_semantic::{Semantic, scope::ScopeKind};

/// Characters that can start a name, then the characters that can follow.
const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_$";
const REST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_$0123456789";

/// Renames the private names of the program in place.
pub(crate) fn rename(
    ast: &mut Ast<'_>,
    semantic: &Semantic<'_>,
    keep_fn_names: bool,
    keep_class_names: bool,
    reserved: &[String],
) {
    // Private identifiers only occur inside class bodies; skip the AST walk
    // when no class declares a private member.
    let has_private = semantic.scopes().iter().any(|scope| {
        scope.kind == ScopeKind::Class
            && matches!(
                ast.kind_data(scope.node),
                NodeKindData::Class(class) if has_private_member(ast, class.body(ast))
            )
    });
    if !has_private {
        return;
    }

    let mut collector = Collector {
        ast,
        keep_fn_names,
        keep_class_names,
        classes: Vec::new(),
        stack: Vec::new(),
        uses: Vec::new(),
        eval: false,
        kept: false,
    };
    ast.walk(
        ast.root_program().node_id(),
        &Collector::FILTER,
        &mut collector,
    );
    if collector.eval || collector.kept || collector.uses.is_empty() {
        return;
    }
    let Collector { classes, uses, .. } = collector;

    let reserved = |name: &[u8]| reserved.iter().any(|reserved| reserved.as_bytes() == name);

    // The first name index of each class, after the names of the classes
    // around it, and the index of each of its names that is not reserved.
    let mut indices: Vec<Vec<Option<usize>>> = Vec::with_capacity(classes.len());
    let mut ends = Vec::with_capacity(classes.len());
    for class in &classes {
        let base = class.parent.map_or(0, |parent: usize| ends[parent]);
        let mut order: Vec<u64> = (0..class.names.len())
            .filter(|&name| !reserved(&class.names[name].0))
            .map(|name| (u64::from(!(class.names[name].1 as u32)) << 32) | (name as u64))
            .collect();
        order.sort_unstable();
        ends.push(base + order.len());
        let mut index = vec![None; class.names.len()];
        for (rank, key) in order.into_iter().enumerate() {
            index[(key as u32) as usize] = Some(base + rank);
        }
        indices.push(index);
    }

    // The short names that are not reserved, in order.
    let mut short_names = Vec::new();
    let mut next = 0;
    let mut names = FxHashMap::default();
    for (identifier, class, name) in uses {
        let Some(index) = indices[class][name] else {
            continue;
        };
        while short_names.len() <= index {
            let name = short_name(next);
            next += 1;
            if !reserved(name.as_bytes()) {
                short_names.push(name);
            }
        }
        let name = *names
            .entry(index)
            .or_insert_with(|| ast.add_utf8(&short_names[index]));
        identifier.set_name(ast, name);
    }
}

/// The name for `index`: `a` to `$`, then `aa` and longer.
fn short_name(mut index: usize) -> String {
    let mut name = vec![FIRST[index % FIRST.len()]];
    index /= FIRST.len();
    while index > 0 {
        index -= 1;
        name.push(REST[index % REST.len()]);
        index /= REST.len();
    }
    String::from_utf8(name).unwrap()
}

/// A class body with the private names that it declares and their use
/// counts.
struct Class {
    parent: Option<usize>,
    names: Vec<(Vec<u8>, usize)>,
}

struct Collector<'a, 'b> {
    ast: &'b Ast<'a>,
    keep_fn_names: bool,
    keep_class_names: bool,
    classes: Vec<Class>,
    /// The class bodies around the current node, innermost last.
    stack: Vec<usize>,
    /// Each private identifier with its class and the index of its name.
    uses: Vec<(PrivateIdentifier, usize, usize)>,
    /// Whether a direct `eval` can access private names.
    eval: bool,
    /// Whether a function or a class takes a private name that
    /// `keep_fn_names` or `keep_class_names` keeps, or a decorator receives
    /// one.
    kept: bool,
}

impl Collector<'_, '_> {
    const FILTER: WalkFilter = WalkFilter::values(&[
        NodeKind::ClassBody,
        NodeKind::PrivateIdentifier,
        NodeKind::CallExpression,
    ]);

    /// The private names that the elements of `body` declare.
    fn declared(&mut self, body: ClassBody) -> Vec<(Vec<u8>, usize)> {
        let ast = self.ast;
        let mut names: Vec<(Vec<u8>, usize)> = Vec::new();
        for id in body.body(ast).iter() {
            let (key, named) = match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => (
                    method.key(ast),
                    self.keep_fn_names || !method.decorators(ast).is_empty(),
                ),
                ClassElementData::PropertyDefinition(property) => (
                    property.key(ast),
                    !property.decorators(ast).is_empty()
                        || property.value(ast).is_some_and(|value| {
                            crate::mangle::takes_name(
                                ast,
                                value,
                                self.keep_fn_names,
                                self.keep_class_names,
                            )
                        }),
                ),
                _ => continue,
            };
            if let Some(name) = private_key(ast, key) {
                self.kept |= named;
                if !names.iter().any(|(declared, _)| *declared == name) {
                    names.push((name, 0));
                }
            }
        }
        names
    }
}

/// Whether `body` declares at least one private method or property.
pub(crate) fn has_private_member(ast: &Ast<'_>, body: ClassBody) -> bool {
    body.body(ast).iter().any(|id| {
        let key = match ast.class_element_data(ast.get_node_in_sub_range(id)) {
            ClassElementData::MethodDefinition(method) => method.key(ast),
            ClassElementData::PropertyDefinition(property) => property.key(ast),
            _ => return false,
        };
        matches!(
            ast.property_key_data(key),
            PropertyKeyData::Expr(expr)
                if matches!(ast.expr_data(expr), ExprData::PrivateIdentifier(_))
        )
    })
}

/// The name of a private key, as `a` for `#a`.
fn private_key(ast: &Ast<'_>, key: PropertyKey) -> Option<Vec<u8>> {
    let PropertyKeyData::Expr(expr) = ast.property_key_data(key) else {
        return None;
    };
    let ExprData::PrivateIdentifier(identifier) = ast.expr_data(expr) else {
        return None;
    };
    Some(ast.get_utf8(identifier.name(ast)).as_bytes().to_vec())
}

impl NodeVisitor for Collector<'_, '_> {
    fn enter(&mut self, node: NodeId) -> WalkAction {
        let ast = self.ast;
        match ast.kind_data(node) {
            NodeKindData::ClassBody(body) => {
                let names = self.declared(body);
                self.classes.push(Class {
                    parent: self.stack.last().copied(),
                    names,
                });
                self.stack.push(self.classes.len() - 1);
                ast.walk_children(node, &Self::FILTER, self);
                self.stack.pop();
                return WalkAction::Skip;
            }
            NodeKindData::PrivateIdentifier(identifier) => {
                let name = ast.get_utf8(identifier.name(ast)).as_bytes();
                for &class in self.stack.iter().rev() {
                    if let Some(index) = self.classes[class]
                        .names
                        .iter()
                        .position(|(declared, _)| declared.as_slice() == name)
                    {
                        self.classes[class].names[index].1 += 1;
                        self.uses.push((identifier, class, index));
                        break;
                    }
                }
            }
            NodeKindData::CallExpression(call) if !self.stack.is_empty() => {
                self.eval |= crate::dynamic::direct_eval(ast, call).is_some();
            }
            _ => {}
        }
        WalkAction::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn names() {
        assert_eq!(short_name(0), "a");
        assert_eq!(short_name(53), "$");
        assert_eq!(short_name(54), "aa");
        assert_eq!(short_name(55), "ba");
        assert_eq!(short_name(54 + 54 * 64), "aaa");
    }
}
