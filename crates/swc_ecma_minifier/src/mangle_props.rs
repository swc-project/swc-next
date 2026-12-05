//! Property name mangling.
//!
//! The names are planned before the traversal from every property name in the
//! program, and the traversal renames property keys by name when it exits
//! them. A key that compression creates, as when `a["b"]` becomes `a.b` or an
//! inlined string becomes a key, is renamed like the other occurrences of its
//! name.
//!
//! Names that a property of an undeclared global reads, such as `b` in
//! `window.b`, are kept, unless `undeclared` is set. So are the names of DOM
//! and JavaScript builtins and the names that the options reserve. Generated
//! names avoid every kept name, every mangled name, and every string literal
//! value, so a renamed property never takes the name of another one.
//!
//! Like terser's property mangling, this assumes that the program reads and
//! writes properties only through static names: a computed key such as
//! `a[name]` is not renamed.

use std::sync::OnceLock;

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    ArgumentData, Ast, AstUtf8, AstWtf8, BinaryOperator, CallExpression, Expr, ExprData, NodeId,
    NodeKindData, PropertyKey, PropertyKeyData,
};
use swc_next_ecma_semantic::{NameResolution, Semantic};

use crate::{PropertyMangleOptions, id_set::IdSet, mangle};

/// Property names of builtins and protocols, one per line.
const BUILTINS: &str = include_str!("mangle_props/builtins.txt");

fn builtins() -> &'static FxHashSet<&'static str> {
    static SET: OnceLock<FxHashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        BUILTINS
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect()
    })
}

/// New names of mangled property names.
#[derive(Default)]
pub(crate) struct PropertyRenames {
    names: FxHashMap<Box<str>, (AstUtf8, AstWtf8)>,
    /// `Object.defineProperty` calls, whose second argument is a property
    /// name.
    define_property_calls: IdSet<NodeId>,
}

/// Occurrences of the property names of a program.
#[derive(Default)]
struct Occurrences<'a> {
    /// Use count and first position of each name in a mangled position.
    counts: FxHashMap<&'a str, (u32, usize)>,
    /// Names that are kept.
    kept: FxHashSet<&'a str>,
    /// String literal values, which generated names avoid.
    strings: FxHashSet<&'a str>,
}

impl<'a> Occurrences<'a> {
    fn add(&mut self, name: &'a str, position: usize) {
        let entry = self.counts.entry(name).or_insert((0, position));
        entry.0 += 1;
    }

    /// Records the name of a property key. Quoted names are kept with
    /// `keep_quoted`.
    fn key(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        key: PropertyKey,
        kept: bool,
        position: usize,
    ) {
        let (name, quoted) = match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(name) => (ast.get_utf8(name.name(ast)), false),
            PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
                ExprData::StringLiteral(literal) => {
                    let Some(name) = ast.get_wtf8(literal.value(ast)).as_str() else {
                        return;
                    };
                    (name, true)
                }
                // A constant template is not renamed.
                ExprData::TemplateLiteral(template) if template.expressions(ast).is_empty() => {
                    if let Some(quasi) = template.quasis(ast).iter().next() {
                        let quasi = ast.get_node_in_sub_range(quasi);
                        if !quasi.is_cooked_undefined(ast)
                            && let Some(name) = ast.get_wtf8(quasi.cooked(ast)).as_str()
                        {
                            self.kept.insert(name);
                        }
                    }
                    return;
                }
                _ => return,
            },
        };
        if kept || quoted && options.keep_quoted {
            self.kept.insert(name);
        } else {
            self.add(name, position);
        }
    }
}

/// Whether `name` has a meaning in syntax, as a class `constructor` or the
/// `__proto__` key of an object literal, and is never mangled, even with
/// `builtins`.
fn is_syntax_name(name: &str) -> bool {
    matches!(name, "constructor" | "__proto__")
}

/// Whether `name` spells a number, which is never mangled.
fn is_numeric(name: &str) -> bool {
    let digits = name.strip_prefix('-').unwrap_or(name);
    digits.starts_with(|c: char| c.is_ascii_digit()) && digits.parse::<f64>().is_ok()
}

impl PropertyRenames {
    /// Plans new names for the property names of the program. An invalid
    /// `regex` mangles nothing.
    pub(crate) fn build(
        ast: &mut Ast<'_>,
        semantic: &Semantic<'_>,
        options: &PropertyMangleOptions,
    ) -> Self {
        let regex = match options.regex.as_deref().map(regex::Regex::new) {
            None => None,
            Some(Ok(regex)) => Some(regex),
            Some(Err(_)) => return Self::default(),
        };
        let mut undeclared = IdSet::default();
        for entry in semantic.iter_references() {
            if entry.reference.resolution() == NameResolution::Unresolved {
                undeclared.insert(entry.reference.node);
            }
        }
        let mut renames = Self::default();
        let occurrences = renames.scan(ast, options, &undeclared);

        let builtins = builtins();
        let mangled = |name: &str| {
            !occurrences.kept.contains(name)
                && !is_syntax_name(name)
                && (options.builtins || !builtins.contains(name))
                && !options.reserved.iter().any(|reserved| reserved == name)
                && !name.is_empty()
                && !is_numeric(name)
                && regex.as_ref().is_none_or(|regex| regex.is_match(name))
        };
        let mut names: Vec<_> = occurrences
            .counts
            .iter()
            .filter(|(name, _)| mangled(name))
            .map(|(&name, &(count, position))| (std::cmp::Reverse(count), position, name))
            .collect();
        names.sort_unstable();
        let mut generated = (0..).map(mangle::name).filter(|name| {
            !builtins.contains(name.as_str())
                && !occurrences.kept.contains(name.as_str())
                && !occurrences.counts.contains_key(name.as_str())
                && !occurrences.strings.contains(name.as_str())
                && !options.reserved.iter().any(|reserved| reserved == name)
        });
        for (_, _, name) in names {
            let new_name = generated.next().unwrap();
            let utf8 = ast.add_utf8(&new_name);
            let wtf8 = ast.add_wtf8(Wtf8::from_str(&new_name));
            renames.names.insert(name.into(), (utf8, wtf8));
        }
        renames
    }

    /// Records the property names of the AST, scanning the arena once without
    /// walking the tree.
    fn scan<'a>(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        undeclared: &IdSet<NodeId>,
    ) -> Occurrences<'a> {
        let mut occurrences = Occurrences::default();
        // Whether the root of each property chain is an undeclared global:
        // 0 unknown, 1 no, 2 yes.
        let mut roots = vec![0u8; ast.node_count()];
        for index in 0..ast.node_count() {
            let node = NodeId::from_usize(index);
            match ast.kind_data(node) {
                NodeKindData::MemberExpression(member) => {
                    let kept = !options.undeclared
                        && undeclared_root(ast, member.object(ast), undeclared, &mut roots);
                    occurrences.key(ast, options, member.property(ast), kept, index);
                }
                NodeKindData::ObjectProperty(property) => {
                    occurrences.key(ast, options, property.key(ast), false, index);
                }
                NodeKindData::BindingProperty(property) => {
                    occurrences.key(ast, options, property.key(ast), false, index);
                }
                NodeKindData::MethodDefinition(method) => {
                    occurrences.key(ast, options, method.key(ast), false, index);
                }
                NodeKindData::PropertyDefinition(property) => {
                    occurrences.key(ast, options, property.key(ast), false, index);
                }
                NodeKindData::BinaryExpression(binary)
                    if binary.operator(ast) == BinaryOperator::In =>
                {
                    if let ExprData::StringLiteral(literal) = ast.expr_data(binary.left(ast))
                        && let Some(name) = ast.get_wtf8(literal.value(ast)).as_str()
                    {
                        occurrences.add(name, index);
                    }
                }
                NodeKindData::CallExpression(call) => {
                    if let Some(name) = self.define_property_name(ast, call, undeclared) {
                        self.define_property_calls.insert(node);
                        occurrences.add(name, index);
                    }
                }
                NodeKindData::StringLiteral(literal) => {
                    if let Some(value) = ast.get_wtf8(literal.value(ast)).as_str() {
                        occurrences.strings.insert(value);
                    }
                }
                _ => {}
            }
        }
        occurrences
    }

    /// The property name that `Object.defineProperty(a, "b", c)` defines,
    /// when `Object` is the global.
    fn define_property_name<'a>(
        &self,
        ast: &Ast<'a>,
        call: CallExpression,
        undeclared: &IdSet<NodeId>,
    ) -> Option<&'a str> {
        let ExprData::MemberExpression(member) = ast.expr_data(call.callee(ast)) else {
            return None;
        };
        let ExprData::IdentifierReference(object) = ast.expr_data(member.object(ast)) else {
            return None;
        };
        let PropertyKeyData::IdentifierName(property) = ast.property_key_data(member.property(ast))
        else {
            return None;
        };
        if ast.get_utf8(object.name(ast)) != "Object"
            || ast.get_utf8(property.name(ast)) != "defineProperty"
            || !undeclared.contains(object.node_id())
        {
            return None;
        }
        let argument = ast.get_node_in_sub_range(call.arguments(ast).iter().nth(1)?);
        let ArgumentData::Expr(argument) = ast.argument_data(argument) else {
            return None;
        };
        let ExprData::StringLiteral(literal) = ast.expr_data(argument) else {
            return None;
        };
        ast.get_wtf8(literal.value(ast)).as_str()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Renames a property key whose name is mangled.
    pub(crate) fn rename_key(&self, ast: &mut Ast<'_>, key: PropertyKey) {
        match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(name) => {
                if let Some(&(new_name, _)) = self.names.get(ast.get_utf8(name.name(ast))) {
                    name.set_name(ast, new_name);
                }
            }
            PropertyKeyData::Expr(expr) => self.rename_string(ast, expr),
        }
    }

    /// Renames a string literal whose value is a mangled name.
    pub(crate) fn rename_string(&self, ast: &mut Ast<'_>, expr: Expr) {
        let ExprData::StringLiteral(literal) = ast.expr_data(expr) else {
            return;
        };
        let Some(name) = ast.get_wtf8(literal.value(ast)).as_str() else {
            return;
        };
        if let Some(&(_, new_name)) = self.names.get(name) {
            literal.set_value(ast, new_name);
            let raw = ast.empty_utf8();
            literal.set_raw(ast, raw);
        }
    }

    /// Whether `node` is an `Object.defineProperty` call whose second
    /// argument names a property.
    pub(crate) fn is_define_property(&self, node: NodeId) -> bool {
        self.define_property_calls.contains(node)
    }
}

/// Whether the chain of property reads and calls that `expr` starts from an
/// undeclared global, as `window` in `window.a.b()`. `roots` memoizes the
/// answer for each node of a chain.
fn undeclared_root(
    ast: &Ast<'_>,
    expr: Expr,
    undeclared: &IdSet<NodeId>,
    roots: &mut [u8],
) -> bool {
    let mut chain = Vec::new();
    let mut expr = expr;
    let answer = loop {
        let known = roots.get(expr.node_id().index()).copied().unwrap_or(0);
        if known != 0 {
            break known == 2;
        }
        chain.push(expr.node_id());
        expr = match ast.expr_data(expr) {
            ExprData::MemberExpression(member) => member.object(ast),
            ExprData::CallExpression(call) => call.callee(ast),
            ExprData::NewExpression(new) => new.callee(ast),
            ExprData::TaggedTemplateExpression(tagged) => tagged.tag(ast),
            ExprData::ChainExpression(chain) => chain.expression(ast),
            ExprData::ParenthesizedExpression(parenthesized) => parenthesized.expression(ast),
            ExprData::IdentifierReference(_) => break undeclared.contains(expr.node_id()),
            _ => break false,
        };
    };
    for node in chain {
        if let Some(root) = roots.get_mut(node.index()) {
            *root = if answer { 2 } else { 1 };
        }
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::{builtins, is_numeric};

    #[test]
    fn names() {
        assert!(is_numeric("0"));

        assert!(is_numeric("-1.5e3"));

        assert!(!is_numeric("a1"));

        assert!(!is_numeric("Infinity"));

        assert!(builtins().contains("prototype"));

        assert!(builtins().contains("enumerable"));
    }
}
