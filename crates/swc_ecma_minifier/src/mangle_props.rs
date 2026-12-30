//! Opt-in regex-whitelisted property name mangling (`MangleOptions::props`).
//!
//! Renames statically referenced property keys matching `regex` while keeping
//! `constructor`, `__proto__`, numeric strings, and `reserved` names. Computed
//! keys like `a[k]` are not renamed.
//!
//! ```js
//! // Before
//! const user = { _firstName: "Ada", publicName: "Ada" };
//! console.log(user._firstName, user.publicName);
//!
//! // After (with regex: "^_")
//! const user = { a: "Ada", publicName: "Ada" };
//! console.log(user.a, user.publicName);
//! ```

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    Ast, AstUtf8, AstWtf8, BinaryOperator, Expr, ExprData, NodeId, NodeKindData, PropertyKey,
    PropertyKeyData,
};

use crate::{
    PropertyMangleOptions,
    mangle::{self, takes_name},
};

/// New names of mangled property names.
#[derive(Default)]
pub(crate) struct PropertyRenames {
    names: FxHashMap<Box<str>, (AstUtf8, AstWtf8)>,
    mangle_quoted: bool,
}

/// Occurrences of the property names of a program.
#[derive(Default)]
struct Occurrences<'a> {
    /// Use count and first position of each name in a property position.
    counts: FxHashMap<&'a str, (u32, usize)>,
    /// Names that are kept unmangled.
    kept: FxHashSet<&'a str>,
    /// String literal values, which generated names avoid.
    strings: FxHashSet<&'a str>,
}

impl<'a> Occurrences<'a> {
    fn add(&mut self, name: &'a str, position: usize) {
        let entry = self.counts.entry(name).or_insert((0, position));
        entry.0 += 1;
    }

    /// Records a name, which is kept if `kept`.
    fn name(&mut self, name: &'a str, kept: bool, position: usize) {
        if kept {
            self.kept.insert(name);
        } else {
            self.add(name, position);
        }
    }

    /// Records the name of a property key. Quoted names are kept unless
    /// `mangle_quoted` is set.
    fn key(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        key: PropertyKey,
        kept: bool,
        position: usize,
    ) {
        match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(name) => {
                self.name(ast.get_utf8(name.name(ast)), kept, position);
            }
            PropertyKeyData::Expr(expr) => {
                self.strings(ast, expr, kept || !options.mangle_quoted, position);
            }
        }
    }

    /// Records the names that the string expression `expr` can evaluate to,
    /// as `"a"` and `"b"` in `c ? "a" : "b"`. A constant template is not
    /// renamed, so its name is kept.
    fn strings(&mut self, ast: &Ast<'a>, expr: Expr, kept: bool, position: usize) {
        match ast.expr_data(expr) {
            ExprData::StringLiteral(literal) => {
                if let Some(name) = ast.get_wtf8(literal.value(ast)).as_str() {
                    self.name(name, kept, position);
                }
            }
            ExprData::TemplateLiteral(template) if template.expressions(ast).is_empty() => {
                if let Some(quasi) = template.quasis(ast).iter().next() {
                    let quasi = ast.get_node_in_sub_range(quasi);
                    if !quasi.is_cooked_undefined(ast)
                        && let Some(name) = ast.get_wtf8(quasi.cooked(ast)).as_str()
                    {
                        self.kept.insert(name);
                    }
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                self.strings(ast, conditional.consequent(ast), kept, position);
                self.strings(ast, conditional.alternate(ast), kept, position);
            }
            ExprData::SequenceExpression(sequence) => {
                if let Some(last) = sequence.expressions(ast).iter().next_back() {
                    let last = ast.get_node_in_sub_range(last);
                    self.strings(ast, last, kept, position);
                }
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.strings(ast, parenthesized.expression(ast), kept, position);
            }
            _ => {}
        }
    }
}

/// Whether `name` has a meaning in syntax, as a class `constructor` or the
/// `__proto__` key of an object literal, and is never mangled.
fn is_syntax_name(name: &str) -> bool {
    matches!(name, "constructor" | "__proto__")
}

/// Whether `name` spells a number, which is never mangled.
fn is_numeric(name: &str) -> bool {
    let digits = name.strip_prefix('-').unwrap_or(name);
    digits.starts_with(|c: char| c.is_ascii_digit()) && digits.parse::<f64>().is_ok()
}

impl PropertyRenames {
    /// Plans new names for property names matching `options.regex`. An empty or
    /// invalid `regex` mangles nothing. `keep_names` tells whether the `name`
    /// of functions and of classes is kept, which keeps the keys that give
    /// their names to functions and classes.
    pub(crate) fn build(
        ast: &mut Ast<'_>,
        options: &PropertyMangleOptions,
        keep_names: (bool, bool),
    ) -> Self {
        if options.regex.is_empty() {
            return Self::default();
        }
        let Ok(regex) = regex_lite::Regex::new(&options.regex) else {
            return Self::default();
        };
        let exclude_regex = match options.exclude_regex.as_deref().filter(|p| !p.is_empty()) {
            None => None,
            Some(pattern) => match regex_lite::Regex::new(pattern) {
                Ok(regex) => Some(regex),
                Err(_) => return Self::default(),
            },
        };
        let occurrences = scan(ast, options, keep_names);
        let mangled = |name: &str| {
            !occurrences.kept.contains(name)
                && !is_syntax_name(name)
                && !options.reserved.iter().any(|reserved| reserved == name)
                && !name.is_empty()
                && !is_numeric(name)
                && regex.is_match(name)
                && exclude_regex
                    .as_ref()
                    .is_none_or(|exclude| !exclude.is_match(name))
        };
        let mut names: Vec<_> = occurrences
            .counts
            .iter()
            .filter(|(name, _)| mangled(name))
            .map(|(&name, &(count, position))| (std::cmp::Reverse(count), position, name))
            .collect();
        names.sort_unstable();
        let mut generated = (0..).map(mangle::name).filter(|name| {
            !is_syntax_name(name)
                && !occurrences.kept.contains(name.as_str())
                && !occurrences.counts.contains_key(name.as_str())
                && !occurrences.strings.contains(name.as_str())
                && !options.reserved.iter().any(|reserved| reserved == name)
        });
        let mut renames = Self {
            names: FxHashMap::default(),
            mangle_quoted: options.mangle_quoted,
        };
        for (_, _, name) in names {
            let new_name = generated.next().unwrap();
            let utf8 = ast.add_utf8(&new_name);
            let wtf8 = ast.add_wtf8(Wtf8::from_str(&new_name));
            renames.names.insert(name.into(), (utf8, wtf8));
        }
        renames
    }

    #[inline]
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

    /// Renames the string literals whose value is a mangled name and that
    /// the string expression `expr` can evaluate to, as `"a"` and `"b"` in
    /// `c ? "a" : "b"`.
    pub(crate) fn rename_string(&self, ast: &mut Ast<'_>, expr: Expr) {
        if !self.mangle_quoted {
            return;
        }
        match ast.expr_data(expr) {
            ExprData::StringLiteral(literal) => {
                let Some(name) = ast.get_wtf8(literal.value(ast)).as_str() else {
                    return;
                };
                if let Some(&(_, new_name)) = self.names.get(name) {
                    literal.set_value(ast, new_name);
                    let raw = ast.empty_utf8();
                    literal.set_raw(ast, raw);
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                self.rename_string(ast, conditional.consequent(ast));
                self.rename_string(ast, conditional.alternate(ast));
            }
            ExprData::SequenceExpression(sequence) => {
                if let Some(last) = sequence.expressions(ast).iter().next_back() {
                    let last = ast.get_node_in_sub_range(last);
                    self.rename_string(ast, last);
                }
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.rename_string(ast, parenthesized.expression(ast));
            }
            _ => {}
        }
    }
}

/// Records the property names of the AST, scanning the arena once without
/// walking the tree.
fn scan<'a>(
    ast: &Ast<'a>,
    options: &PropertyMangleOptions,
    (keep_fn_names, keep_class_names): (bool, bool),
) -> Occurrences<'a> {
    let mut occurrences = Occurrences::default();
    for index in 0..ast.node_count() {
        let node = NodeId::from_usize(index);
        match ast.kind_data(node) {
            NodeKindData::MemberExpression(member) => {
                occurrences.key(ast, options, member.property(ast), false, index);
            }
            // A key gives its name to an anonymous function or class,
            // as in `{ a: () => {} }` and `{ a() {} }`, whose `name`
            // reads it.
            NodeKindData::ObjectProperty(property) => {
                let named = takes_name(ast, property.value(ast), keep_fn_names, keep_class_names);
                occurrences.key(ast, options, property.key(ast), named, index);
            }
            NodeKindData::BindingProperty(property) => {
                occurrences.key(ast, options, property.key(ast), false, index);
            }
            NodeKindData::MethodDefinition(method) => {
                occurrences.key(ast, options, method.key(ast), keep_fn_names, index);
            }
            NodeKindData::PropertyDefinition(property) => {
                let named = property
                    .value(ast)
                    .is_some_and(|value| takes_name(ast, value, keep_fn_names, keep_class_names));
                occurrences.key(ast, options, property.key(ast), named, index);
            }
            NodeKindData::BinaryExpression(binary)
                if binary.operator(ast) == BinaryOperator::In =>
            {
                occurrences.strings(ast, binary.left(ast), !options.mangle_quoted, index);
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

#[cfg(test)]
mod tests {
    use super::is_numeric;

    #[test]
    fn names() {
        assert!(is_numeric("0"));

        assert!(is_numeric("-1.5e3"));

        assert!(!is_numeric("a1"));

        assert!(!is_numeric("Infinity"));
    }
}
