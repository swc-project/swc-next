//! Shortening the private names of classes, such as `#value` to `#a`.
//!
//! A private name is visible only in the body of the class that declares it
//! and in the classes nested in that body, so each reference resolves to the
//! innermost class body around it that declares the name. The names of a
//! class take the shortest names that the class bodies around it do not use,
//! with the most used names first, so sibling classes reuse names. The
//! heritage of a class is outside its body, as in the specification.
//!
//! A direct `eval` in a class body can read a private name, so no private
//! name is renamed in a program that reads `eval`. A private method's
//! `name` reads its key, as `#a`, and so does the `name` of an anonymous
//! function or class that initializes a private field, so no private name is
//! renamed either when `keep_fnames` or `keep_classnames` keeps such a name,
//! or when a decorator, which receives the name, decorates a private
//! element. A reserved name, as `a` for `#a`, keeps its name, and no other
//! name takes it.

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, ClassBody, ClassElementData, ExprData, NodeKindData, PrivateIdentifier, PropertyKey,
    PropertyKeyData, Visit, VisitWith,
};

/// Characters that can start a name, then the characters that can follow.
const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_$";
const REST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_$0123456789";

/// Renames the private names of the program in place.
pub(crate) fn rename(
    ast: &mut Ast<'_>,
    keep_fnames: bool,
    keep_classnames: bool,
    reserved: &[String],
) {
    let mut collector = Collector {
        ast,
        keep_fnames,
        keep_classnames,
        classes: Vec::new(),
        stack: Vec::new(),
        uses: Vec::new(),
        eval: false,
        kept: false,
    };
    ast.root_program().visit_with(&mut collector);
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
        let mut order: Vec<usize> = (0..class.names.len())
            .filter(|&name| !reserved(&class.names[name].0))
            .collect();
        order.sort_by_key(|&name| std::cmp::Reverse(class.names[name].1));
        ends.push(base + order.len());
        let mut index = vec![None; class.names.len()];
        for (rank, name) in order.into_iter().enumerate() {
            index[name] = Some(base + rank);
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
    keep_fnames: bool,
    keep_classnames: bool,
    classes: Vec<Class>,
    /// The class bodies around the current node, innermost last.
    stack: Vec<usize>,
    /// Each private identifier with its class and the index of its name.
    uses: Vec<(PrivateIdentifier, usize, usize)>,
    /// Whether the program reads `eval`.
    eval: bool,
    /// Whether a function or a class takes a private name that
    /// `keep_fnames` or `keep_classnames` keeps, or a decorator receives
    /// one.
    kept: bool,
}

impl Collector<'_, '_> {
    /// The private names that the elements of `body` declare.
    fn declared(&mut self, body: ClassBody) -> Vec<(Vec<u8>, usize)> {
        let ast = self.ast;
        let mut names: Vec<(Vec<u8>, usize)> = Vec::new();
        for id in body.body(ast).iter() {
            let (key, named) = match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => (
                    method.key(ast),
                    self.keep_fnames || !method.decorators(ast).is_empty(),
                ),
                ClassElementData::PropertyDefinition(property) => (
                    property.key(ast),
                    !property.decorators(ast).is_empty()
                        || property.value(ast).is_some_and(|value| {
                            crate::mangle::takes_name(
                                ast,
                                value,
                                self.keep_fnames,
                                self.keep_classnames,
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

impl<'a> Visit<'a> for Collector<'a, '_> {
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        match node {
            NodeKindData::ClassBody(body) => {
                let names = self.declared(body);
                self.classes.push(Class {
                    parent: self.stack.last().copied(),
                    names,
                });
                self.stack.push(self.classes.len() - 1);
            }
            NodeKindData::PrivateIdentifier(identifier) => {
                let name = self.ast.get_utf8(identifier.name(self.ast)).as_bytes();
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
            NodeKindData::IdentifierReference(reference) => {
                self.eval |= self.ast.get_utf8(reference.name(self.ast)) == "eval";
            }
            _ => {}
        }
    }

    fn leave_node(&mut self, node: NodeKindData) {
        if let NodeKindData::ClassBody(_) = node {
            self.stack.pop();
        }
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
