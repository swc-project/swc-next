//! Opt-in property name mangling (`MangleOptions::props`).
//!
//! Renames statically referenced property keys while keeping builtins,
//! `with`-object lookups, reserved names, JSX attribute and member names, and
//! (unless `undeclared` is set) properties of undeclared globals and imports.
//! Computed keys like `a[k]` are not renamed.
//!
//! ```js
//! // Before
//! const user = { firstName: "Ada" };
//! console.log(user.firstName);
//!
//! // After
//! const user = { a: "Ada" };
//! console.log(user.a);
//! ```

use std::{borrow::Cow, cell::RefCell, collections::hash_map::Entry, sync::OnceLock};

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    ArgumentData, ArrayPattern, AssignmentExpression, AssignmentOperator, AssignmentTarget,
    AssignmentTargetData, Ast, AstUtf8, AstWtf8, BinaryOperator, BindingIdentifier, BindingPattern,
    BindingPatternData, CallExpression, Class, ClassElementData, Expr, ExprData, ForStatementLeft,
    ForStatementLeftData, FormalParameter, FormalParameterItemData, FormalParameterPatternData,
    Function, FunctionType, JsxAttributeNameData, MemberExpression, NodeId, NodeKind, NodeKindData,
    ObjectExpression, ObjectPattern, ObjectPropertyKindData, PropertyKey, PropertyKeyData, ScopeId,
    SimpleAssignmentTarget, SimpleAssignmentTargetData, SourceType, Super, SymbolId,
    ThisExpression, Visit, VisitWith,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags, scope::ScopeKind};

use crate::{
    PropertyMangleOptions,
    compress::skip_parentheses,
    dynamic::DynamicScopes,
    id_set::IdSet,
    mangle::{self, takes_name},
};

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
    /// Calls such as `Object.defineProperty(a, "b", c)`, with the index of
    /// their argument that is a property name.
    property_name_calls: FxHashMap<NodeId, usize>,
    /// Member expressions, `in` expressions, and pattern properties that
    /// read a computed name from an external object, as `window[KEY]`.
    /// Compression can make the name a string, as when it inlines
    /// `const KEY = "b"`, and the string is not renamed.
    external_reads: IdSet<NodeId>,
}

/// Occurrences of the property names of a program.
#[derive(Default)]
struct Occurrences<'a> {
    /// Use count and first position of each name in a mangled position.
    counts: FxHashMap<&'a str, (u32, usize)>,
    /// Names that are kept. A named regex group whose name has escapes
    /// owns its decoded name.
    kept: FxHashSet<Cow<'a, str>>,
    /// String literal values, which generated names avoid.
    strings: FxHashSet<&'a str>,
    /// Reads of computed names from external objects.
    external_reads: IdSet<NodeId>,
    /// The names in arrays that variables hold, which calls such as
    /// `JSON.stringify(a, keys)` read, as `"b"` in `const keys = ["b"]`,
    /// when no other code reads the arrays.
    constant_names: Vec<Expr>,
}

impl<'a> Occurrences<'a> {
    fn add(&mut self, name: &'a str, position: usize) {
        let entry = self.counts.entry(name).or_insert((0, position));
        entry.0 += 1;
    }

    /// Records a name, which is kept if `kept`.
    fn name(&mut self, name: &'a str, kept: bool, position: usize) {
        if kept {
            self.kept.insert(Cow::Borrowed(name));
        } else {
            self.add(name, position);
        }
    }

    /// Keeps the names of the property keys that `pattern` reads, as in
    /// `const { a: { b } } = window`, where the value is a property of an
    /// undeclared global.
    fn keep_pattern(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        pattern: BindingPattern,
    ) {
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::AssignmentPattern(pattern) => {
                self.keep_pattern(ast, options, pattern.left(ast));
            }
            BindingPatternData::BindingRestElement(rest) => {
                self.keep_pattern(ast, options, rest.argument(ast));
            }
            BindingPatternData::ArrayPattern(pattern) => {
                self.keep_array_pattern(ast, options, pattern);
            }
            BindingPatternData::ObjectPattern(pattern) => {
                self.keep_object_pattern(ast, options, pattern);
            }
            BindingPatternData::BindingIdentifier(_)
            | BindingPatternData::SimpleAssignmentTarget(_) => {}
        }
    }

    fn keep_array_pattern(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        pattern: ArrayPattern,
    ) {
        for id in pattern.elements(ast).iter() {
            if let Some(element) = ast.get_node_in_sub_range(id) {
                self.keep_pattern(ast, options, element);
            }
        }
        if let Some(rest) = pattern.rest(ast) {
            self.keep_pattern(ast, options, rest.argument(ast));
        }
    }

    fn keep_object_pattern(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        pattern: ObjectPattern,
    ) {
        for id in pattern.properties(ast).iter() {
            let property = ast.get_node_in_sub_range(id);
            if matches!(
                ast.property_key_data(property.key(ast)),
                PropertyKeyData::Expr(_)
            ) {
                self.external_reads.insert(property.node_id());
            }
            self.key(ast, options, property.key(ast), true, 0);
            self.keep_pattern(ast, options, property.value(ast));
        }
        if let Some(rest) = pattern.rest(ast) {
            self.keep_pattern(ast, options, rest.argument(ast));
        }
    }

    /// Keeps the names of the property keys that the parameter `parameter`
    /// destructures, as in `function f({ a } = window) {}`.
    fn keep_parameter(
        &mut self,
        ast: &Ast<'a>,
        options: &PropertyMangleOptions,
        parameter: FormalParameter,
    ) {
        match ast.formal_parameter_pattern_data(parameter.pattern(ast)) {
            FormalParameterPatternData::BindingIdentifier(_) => {}
            FormalParameterPatternData::ArrayPattern(pattern) => {
                self.keep_array_pattern(ast, options, pattern);
            }
            FormalParameterPatternData::ObjectPattern(pattern) => {
                self.keep_object_pattern(ast, options, pattern);
            }
        }
    }

    /// Keeps the names of the named groups of the regex `pattern`, which are
    /// properties of a match's `groups`, as `a` in
    /// `/(?<a>.)/.exec(b).groups.a`. A name can be written with escapes, as
    /// `\u0061` for `a`. Every string and template is read as a pattern too,
    /// because `RegExp` can get one through a variable, a concatenation, or
    /// a template with substitutions, as in ``new RegExp(`(?<a>.)${b}`)``.
    fn keep_group_names(&mut self, pattern: &'a str) {
        for (start, _) in pattern.match_indices("(?<") {
            let rest = &pattern[start + 3..];
            if !rest.starts_with(['=', '!'])
                && let Some(end) = rest.find('>')
            {
                let name = &rest[..end];
                self.kept.insert(if name.contains('\\') {
                    Cow::Owned(unescape_group_name(name))
                } else {
                    Cow::Borrowed(name)
                });
            }
        }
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
        match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(name) => {
                self.name(ast.get_utf8(name.name(ast)), kept, position);
            }
            PropertyKeyData::Expr(expr) => {
                self.strings(ast, expr, kept || options.keep_quoted, position);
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
                        self.kept.insert(Cow::Borrowed(name));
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
    /// `regex` mangles nothing. `keep_names` tells whether the `name` of
    /// functions and of classes is kept, which keeps the keys that give their
    /// names to functions and classes.
    pub(crate) fn build(
        ast: &mut Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        options: &PropertyMangleOptions,
        keep_names: (bool, bool),
    ) -> Self {
        let regex = match options.regex.as_deref().map(regex::Regex::new) {
            None => None,
            Some(Ok(regex)) => Some(regex),
            Some(Err(_)) => return Self::default(),
        };
        let mut undeclared = IdSet::default();
        // Reads whose properties other code names: undeclared globals and
        // imports.
        let mut external = IdSet::default();
        // The number of writes of each variable, by symbol index, so that a
        // check for each assignment takes constant time.
        let mut writes = vec![0u32; semantic.iter_symbols().len()];
        for entry in semantic.iter_references() {
            if let Some(symbol) = entry.reference.symbol
                && entry.reference.flags.is_write()
            {
                writes[symbol.index()] += 1;
            }
            match entry.reference.symbol {
                None => {
                    undeclared.insert(entry.reference.node);
                    external.insert(entry.reference.node);
                }
                Some(symbol)
                    if semantic
                        .symbol(symbol)
                        .flags
                        .intersects(SymbolFlags::IMPORT) =>
                {
                    external.insert(entry.reference.node);
                }
                _ => {}
            }
        }
        if !options.undeclared {
            add_aliases(ast, semantic, &mut external);
        }
        let mut renames = Self::default();
        let functions = function_aliases(ast, semantic, dynamic, &undeclared);
        let constants = constant_arrays(ast, semantic, dynamic, &writes);
        let mut occurrences = renames.scan(
            ast,
            semantic,
            options,
            keep_names,
            &undeclared,
            &functions,
            &constants,
            &external,
        );
        renames.external_reads = std::mem::take(&mut occurrences.external_reads);
        keep_with_names(ast, semantic, &mut occurrences);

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
        let constant_names = std::mem::take(&mut occurrences.constant_names);
        for name in constant_names {
            renames.rename_string(ast, name);
        }
        renames
    }

    /// Records the property names of the AST, scanning the arena once without
    /// walking the tree.
    #[expect(clippy::too_many_arguments)]
    fn scan<'a>(
        &mut self,
        ast: &Ast<'a>,
        semantic: &Semantic<'_>,
        options: &PropertyMangleOptions,
        (keep_fn_names, keep_class_names): (bool, bool),
        undeclared: &IdSet<NodeId>,
        functions: &FunctionAliases,
        constants: &ConstantArrays,
        external: &IdSet<NodeId>,
    ) -> Occurrences<'a> {
        let mut occurrences = Occurrences::default();
        // The reads of constant arrays that calls such as
        // `JSON.stringify(a, keys)` read the names of.
        let mut name_reads = IdSet::default();
        // The values that code stores in constant arrays, as `"b"` in
        // `keys[0] = "b"` and `keys.push("b")`, with the reads of the arrays
        // and whether the elements of the value are stored, as those of
        // `defaults` in `keys.push(...defaults)`.
        let mut stored = Vec::new();
        let mut store = |array: Expr, value: Expr, spread: bool| {
            if let ExprData::IdentifierReference(array) = ast.expr_data(array)
                && constants.reads.contains_key(&array.node_id())
            {
                stored.push((array.node_id(), value, spread));
            }
        };
        // Whether the root of each property chain is external: 0 unknown, 1
        // no, 2 yes.
        let mut roots = vec![0u8; ast.node_count()];
        // Whether the properties of `expr` are kept as properties of an
        // undeclared global or an import.
        let mut kept_object = |expr: Expr| {
            !options.undeclared
                && external_root(ast, expr, &mut |node| external.contains(node), &mut roots)
        };
        // Whether the program defines a method such as `hasOwnProperty`
        // itself, and the calls such as `a.hasOwnProperty("b")`, which may
        // call it and not the method of `Object.prototype`.
        let mut defines_method = false;
        let mut method_calls = Vec::new();
        // Whether the replacer of a `JSON.stringify` call can hold names
        // that are not seen, as `columns` in `JSON.stringify(a, columns)`.
        // A call through an alias, as `stringify` in
        // `const stringify = JSON.stringify`, is not checked.
        let mut hidden = false;
        for index in 0..ast.node_count() {
            let node = NodeId::from_usize(index);
            match ast.kind_data(node) {
                NodeKindData::MemberExpression(member) => {
                    let kept = kept_object(member.object(ast));
                    if kept
                        && matches!(
                            ast.property_key_data(member.property(ast)),
                            PropertyKeyData::Expr(_)
                        )
                    {
                        occurrences.external_reads.insert(node);
                    }
                    occurrences.key(ast, options, member.property(ast), kept, index);
                }
                // A key gives its name to an anonymous function or class,
                // as in `{ a: () => {} }` and `{ a() {} }`, whose `name`
                // reads it.
                NodeKindData::ObjectProperty(property) => {
                    defines_method |= is_method_key(ast, property.key(ast));
                    let named =
                        takes_name(ast, property.value(ast), keep_fn_names, keep_class_names);
                    occurrences.key(ast, options, property.key(ast), named, index);
                }
                NodeKindData::BindingProperty(property) => {
                    occurrences.key(ast, options, property.key(ast), false, index);
                    // The keys of a pattern that destructures an external
                    // stored property, as `a` in `const { ns: { a } } = holder`.
                    if external.contains(node) {
                        occurrences.keep_pattern(ast, options, property.value(ast));
                    }
                }
                NodeKindData::MethodDefinition(method) => {
                    defines_method |= is_method_key(ast, method.key(ast));
                    occurrences.key(ast, options, method.key(ast), keep_fn_names, index);
                }
                NodeKindData::PropertyDefinition(property) => {
                    defines_method |= is_method_key(ast, property.key(ast));
                    let named = property.value(ast).is_some_and(|value| {
                        takes_name(ast, value, keep_fn_names, keep_class_names)
                    });
                    occurrences.key(ast, options, property.key(ast), named, index);
                }
                NodeKindData::BinaryExpression(binary)
                    if binary.operator(ast) == BinaryOperator::In =>
                {
                    let external = kept_object(binary.right(ast));
                    if external {
                        occurrences.external_reads.insert(node);
                    }
                    let kept = options.keep_quoted || external;
                    occurrences.strings(ast, binary.left(ast), kept, index);
                }
                NodeKindData::CallExpression(call) => {
                    // The keys that the callback of `import("a").then`
                    // destructures from the module namespace.
                    if let Some((parameter, import)) = import_callback_parameter(ast, call)
                        && kept_object(import)
                    {
                        occurrences.keep_parameter(ast, options, parameter);
                    }
                    if let ExprData::MemberExpression(member) = ast.expr_data(call.callee(ast))
                        && matches!(
                            static_name(ast, member.property(ast)),
                            Some("push" | "unshift" | "splice" | "fill")
                        )
                    {
                        for id in call.arguments(ast).iter() {
                            match ast.argument_data(ast.get_node_in_sub_range(id)) {
                                ArgumentData::Expr(value) => {
                                    store(member.object(ast), value, false)
                                }
                                ArgumentData::SpreadElement(spread) => {
                                    for_each_spread_source(
                                        ast,
                                        spread.argument(ast),
                                        &mut |source| {
                                            store(member.object(ast), source, true);
                                        },
                                    );
                                }
                            }
                        }
                    }
                    if let Some(prop_call) =
                        property_name_arguments(ast, call, undeclared, functions)
                    {
                        // A callee whose arms take the name second and first,
                        // as `has` in
                        // `const has = c ? Reflect.has : Reflect.has.bind(null, a)`,
                        // may read the first argument as a name too.
                        if let Some(name) = prop_call.first_name {
                            occurrences.strings(ast, name, true, index);
                        }
                        // A method can be defined by name, as in
                        // `Object.defineProperty(a, "hasOwnProperty", b)`.
                        for_each_name(ast, prop_call.name, &constants.reads, &mut |name, _, _| {
                            defines_method |= matches!(ast.expr_data(name),
                                ExprData::StringLiteral(literal)
                                    if ast.get_wtf8(literal.value(ast)).as_str().is_some_and(is_property_name_method));
                        });
                        let external = kept_object(prop_call.object);
                        if prop_call.method {
                            method_calls.push((
                                node,
                                prop_call.name,
                                prop_call.argument,
                                external,
                                index,
                            ));
                            continue;
                        }
                        // The name of an external object's property or a call
                        // through an alias that external or dynamic code may
                        // reassign is never renamed, and the property name is
                        // kept unmangled.
                        let keep = external || prop_call.uncertain;
                        if !keep {
                            self.property_name_calls.insert(node, prop_call.argument);
                        }
                        let kept = options.keep_quoted || keep;
                        // A copy of the names, as `keys.slice()`, keeps them,
                        // because the program may replace the method.
                        let names = &constants.reads;
                        let replacer = matches!(ast.expr_data(call.callee(ast)),
                            ExprData::MemberExpression(member)
                                if static_name(ast, member.property(ast)) == Some("stringify"));
                        for_each_name(ast, prop_call.name, names, &mut |name, reads, copied| {
                            occurrences.strings(ast, name, kept || copied, index);
                            if let Some(&read) = reads.last() {
                                name_reads.insert(read);
                            }
                            hidden |= replacer
                                && constants.hides_names(ast, semantic, name, reads, undeclared);
                        });
                    }
                }
                // The keys of a pattern that destructures a property of an
                // undeclared global, as in `const { a } = window`.
                NodeKindData::VariableDeclarator(declarator) => {
                    if let Some(init) = declarator.init(ast)
                        && kept_object(init)
                    {
                        occurrences.keep_pattern(ast, options, declarator.id(ast));
                    }
                }
                // The keys of a pattern that destructures the elements of an
                // external iterable, as in `for (const { a } of window.b)`.
                NodeKindData::ForOfStatement(statement) => {
                    if kept_object(statement.right(ast)) {
                        match ast.for_statement_left_data(statement.left(ast)) {
                            ForStatementLeftData::VariableDeclaration(declaration) => {
                                for id in declaration.declarators(ast).iter() {
                                    let declarator = ast.get_node_in_sub_range(id);
                                    occurrences.keep_pattern(ast, options, declarator.id(ast));
                                }
                            }
                            ForStatementLeftData::AssignmentTarget(target) => {
                                match ast.assignment_target_data(target) {
                                    AssignmentTargetData::ObjectAssignmentTarget(pattern) => {
                                        occurrences.keep_object_pattern(ast, options, pattern);
                                    }
                                    AssignmentTargetData::ArrayAssignmentTarget(pattern) => {
                                        occurrences.keep_array_pattern(ast, options, pattern);
                                    }
                                    AssignmentTargetData::SimpleAssignmentTarget(_) => {}
                                }
                            }
                        }
                    }
                }
                NodeKindData::AssignmentPattern(pattern) => {
                    if kept_object(pattern.right(ast)) {
                        occurrences.keep_pattern(ast, options, pattern.left(ast));
                    }
                }
                NodeKindData::FormalParameter(parameter) => {
                    if let Some(init) = parameter.initializer(ast)
                        && kept_object(init)
                    {
                        occurrences.keep_parameter(ast, options, parameter);
                    }
                }
                NodeKindData::AssignmentExpression(assignment) => {
                    match ast.assignment_target_data(assignment.left(ast)) {
                        AssignmentTargetData::ObjectAssignmentTarget(pattern) => {
                            if kept_object(assignment.right(ast)) {
                                occurrences.keep_object_pattern(ast, options, pattern);
                            }
                        }
                        AssignmentTargetData::ArrayAssignmentTarget(pattern) => {
                            if kept_object(assignment.right(ast)) {
                                occurrences.keep_array_pattern(ast, options, pattern);
                            }
                        }
                        AssignmentTargetData::SimpleAssignmentTarget(target) => {
                            if let SimpleAssignmentTargetData::MemberExpression(member) =
                                ast.simple_assignment_target_data(target)
                            {
                                defines_method |= is_method_key(ast, member.property(ast));
                                store(member.object(ast), assignment.right(ast), false);
                            }
                        }
                    }
                }
                NodeKindData::StringLiteral(literal) => {
                    if let Some(value) = ast.get_wtf8(literal.value(ast)).as_str() {
                        occurrences.strings.insert(value);
                        occurrences.keep_group_names(value);
                    }
                }
                NodeKindData::TemplateElement(element) => {
                    let text = if element.is_cooked_undefined(ast) {
                        Some(ast.get_utf8(element.raw(ast)))
                    } else {
                        ast.get_wtf8(element.cooked(ast)).as_str()
                    };
                    if let Some(text) = text {
                        occurrences.keep_group_names(text);
                    }
                }
                NodeKindData::RegExpLiteral(regex) => {
                    occurrences.keep_group_names(ast.get_utf8(regex.pattern(ast)));
                }
                // A JSX attribute names a prop of a component, which may be
                // external, or an attribute of a host element, and the
                // attribute is not renamed, so its name is kept, as
                // `longProp` in `<Inner longProp={1} />`, which `Inner` reads
                // as `props.longProp`. A namespaced name becomes the prop
                // `"xml:lang"` for `xml:lang`.
                NodeKindData::JsxAttribute(attribute) => {
                    let name = match ast.jsx_attribute_name_data(attribute.name(ast)) {
                        JsxAttributeNameData::JsxIdentifier(name) => {
                            Cow::Borrowed(ast.get_utf8(name.name(ast)))
                        }
                        JsxAttributeNameData::JsxNamespacedName(name) => Cow::Owned(format!(
                            "{}:{}",
                            ast.get_utf8(name.namespace(ast).name(ast)),
                            ast.get_utf8(name.name(ast).name(ast))
                        )),
                    };
                    occurrences.kept.insert(name);
                }
                // A JSX tag reads a property, as `Widget` in `<o.Widget />`,
                // which is not renamed.
                NodeKindData::JsxMemberExpression(member) => {
                    let name = ast.get_utf8(member.property(ast).name(ast));
                    occurrences.kept.insert(Cow::Borrowed(name));
                }
                _ => {}
            }
        }
        for (node, name, argument, external, index) in method_calls {
            // A method that the program defines can read the name as a
            // string, so the name is kept.
            if !external && !defines_method {
                self.property_name_calls.insert(node, argument);
            }
            let kept = options.keep_quoted || external || defines_method;
            occurrences.strings(ast, name, kept, index);
        }
        constants.add_names(
            ast,
            semantic,
            &name_reads,
            &stored,
            hidden,
            undeclared,
            &mut occurrences,
        );
        occurrences
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Whether `node`, a member expression, an `in` expression, or a pattern
    /// property, reads a computed name from an external object, whose name
    /// is kept even when compression makes it a string.
    #[inline]
    pub(crate) fn is_external_read(&self, node: NodeId) -> bool {
        self.external_reads.contains(node)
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

    /// Renames the property names in the argument of the call `node` that
    /// names properties, as `"b"` in `Object.defineProperty(a, "b", c)` or
    /// in `JSON.stringify(a, ["b"])`.
    pub(crate) fn rename_call(&self, ast: &mut Ast<'_>, call: CallExpression) {
        if self.property_name_calls.is_empty() {
            return;
        }
        let Some(&index) = self.property_name_calls.get(&call.node_id()) else {
            return;
        };
        let Some(id) = call.arguments(ast).iter().nth(index) else {
            return;
        };
        let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
            return;
        };
        let mut names = Vec::new();
        for_each_name(ast, argument, &FxHashMap::default(), &mut |name, _, _| {
            names.push(name);
        });
        for name in names {
            self.rename_string(ast, name);
        }
    }
}

/// A call that receives a property name argument, as `Reflect.get(a, "b")`.
struct PropertyNameCall {
    object: Expr,
    name: Expr,
    argument: usize,
    /// Whether the call may invoke a user-defined method (such as
    /// `a.hasOwnProperty("b")`) rather than a builtin.
    method: bool,
    /// Whether the callee goes through an alias that external code or dynamic
    /// scopes (`eval`/`with`) may reassign.
    uncertain: bool,
    /// The first argument when the callee may also take the name first, as
    /// `c ? Reflect.has : Reflect.has.bind(null, a)` may. It is kept.
    first_name: Option<Expr>,
}

/// The object `a`, the property name `"b"`, and the index of the name
/// argument of a call such as `Object.defineProperty(a, "b", c)` or
/// `Reflect.get(a, "b")`, when `Object` or `Reflect` is the global, also
/// through `globalThis` or a variable in `aliases`, of
/// `JSON.stringify(a, ["b"])`, whose array lists the names, or of
/// `a.hasOwnProperty("b")`, `a.propertyIsEnumerable("b")`,
/// `a.__lookupGetter__("b")` and the other legacy accessor methods, and
/// `Object.prototype.hasOwnProperty.call(a, "b")`. The callee may be written
/// `Object["b"]` too, or be a variable in `aliases` that holds such a
/// function, and the method that `call` calls a variable that holds one, as
/// `hasOwn` in `const hasOwn = {}.hasOwnProperty`. The callee may also be
/// a function that `bind` makes of such a method or function, as
/// `Function.call.bind(hasOwn)`, `Object.prototype.hasOwnProperty.bind(a)`,
/// and `Reflect.get.bind(Reflect)`, with the object bound or not, and
/// `bind` may bind the object and the name, as in
/// `Function.call.bind(hasOwn, a, "b")`.
fn property_name_arguments(
    ast: &Ast<'_>,
    call: CallExpression,
    undeclared: &IdSet<NodeId>,
    aliases: &FunctionAliases,
) -> Option<PropertyNameCall> {
    let argument = |index: usize| match ast
        .argument_data(ast.get_node_in_sub_range(call.arguments(ast).iter().nth(index)?))
    {
        ArgumentData::Expr(expr) => Some(expr),
        ArgumentData::SpreadElement(_) => None,
    };
    // A call of a function that takes an object and then a name, when
    // `function`, or of a function with the object `bound`, which takes the
    // name first. A callee that may be either, as
    // `c ? Reflect.has : Reflect.has.bind(null, a)`, takes the name second
    // when it gets two arguments, and the first argument may be a name too.
    let function_call = |function: bool, bound: Option<Expr>, uncertain: bool| {
        if function && let Some(name) = argument(1) {
            return Some(PropertyNameCall {
                object: argument(0)?,
                name,
                argument: 1,
                method: false,
                uncertain,
                first_name: bound.and(argument(0)),
            });
        }
        Some(PropertyNameCall {
            object: bound?,
            name: argument(0)?,
            argument: 0,
            method: false,
            uncertain,
            first_name: None,
        })
    };
    let member = match ast.expr_data(call.callee(ast)) {
        ExprData::MemberExpression(member) => member,
        // A variable that holds such a function, as `get` in
        // `const get = Reflect.get`, or one with the object bound, as `has`
        // in `const has = Function.call.bind(hasOwn, a)`.
        ExprData::IdentifierReference(callee) => {
            let node = callee.node_id();
            return function_call(
                aliases.functions.contains(node),
                aliases.bound.get(&node).copied(),
                aliases.uncertain.contains(node),
            );
        }
        // Such a function called where `bind` makes it, as in
        // `Function.call.bind(hasOwn)(a, "b")`.
        ExprData::CallExpression(bind) => {
            return match bound_alias(ast, bind, aliases, undeclared)? {
                (Alias::Bound(object), uncertain) => function_call(false, Some(object), uncertain),
                (_, uncertain) => function_call(true, None, uncertain),
            };
        }
        // Such a function with a fallback, as in
        // `(Object.hasOwn || hasOwn)(a, "b")`, which is uncertain. Each arm
        // is classified as the value of a variable is, so an arm that `bind`
        // makes is found too, as in `(c ? Reflect.has.bind(null, a) : f)("b")`.
        ExprData::LogicalExpression(_) | ExprData::ConditionalExpression(_) => {
            let (mut function, mut bound) = (false, None);
            for (alias, _) in arm_kinds(ast, call.callee(ast), aliases, undeclared) {
                match alias {
                    Alias::Function => function = true,
                    Alias::Bound(object) => bound = bound.or(Some(object)),
                    Alias::Method | Alias::Object(_) => {}
                }
            }
            return function_call(function, bound, true);
        }
        _ => return None,
    };
    let function = static_name(ast, member.property(ast))?;
    if is_property_name_method(function) {
        return Some(PropertyNameCall {
            object: member.object(ast),
            name: argument(0)?,
            argument: 0,
            method: true,
            uncertain: false,
            first_name: None,
        });
    }
    // A method or function that `bind` binds the object and the name to, as
    // in `Function.call.bind(hasOwn, a, "b")` and `hasOwn.bind(a, "b")`.
    if function == "bind"
        && let Some((start, uncertain)) = bound_arguments(ast, call, aliases, undeclared)
    {
        return Some(PropertyNameCall {
            object: argument(start)?,
            name: argument(start + 1)?,
            argument: start + 1,
            method: false,
            uncertain,
            first_name: None,
        });
    }
    if function == "call" {
        match ast.expr_data(member.object(ast)) {
            ExprData::MemberExpression(method)
                if static_name(ast, method.property(ast)).is_some_and(is_property_name_method) =>
            {
                let builtin = is_prototype(ast, method.object(ast), "Object", undeclared);
                return Some(PropertyNameCall {
                    object: argument(0)?,
                    name: argument(1)?,
                    argument: 1,
                    method: !builtin,
                    uncertain: false,
                    first_name: None,
                });
            }
            ExprData::IdentifierReference(method) if aliases.methods.contains(method.node_id()) => {
                return Some(PropertyNameCall {
                    object: argument(0)?,
                    name: argument(1)?,
                    argument: 1,
                    method: false,
                    uncertain: aliases.uncertain.contains(method.node_id()),
                    first_name: None,
                });
            }
            _ => {}
        }
    }
    let (objects, uncertain) = global_names(ast, member.object(ast), undeclared, aliases)?;
    let replaced = aliases.function_of(objects, function)?;
    Some(PropertyNameCall {
        object: argument(0)?,
        name: argument(1)?,
        argument: 1,
        method: false,
        uncertain: uncertain || replaced,
        first_name: None,
    })
}

/// Whether `expr` is the prototype of the global `constructor`, as
/// `Object.prototype`, or, for `Object`, an empty object literal, whose
/// methods such as `hasOwnProperty` are those of `Object.prototype`.
fn is_prototype(ast: &Ast<'_>, expr: Expr, constructor: &str, undeclared: &IdSet<NodeId>) -> bool {
    match ast.expr_data(expr) {
        ExprData::ObjectExpression(object) => {
            constructor == "Object" && object.properties(ast).is_empty()
        }
        ExprData::ParenthesizedExpression(parenthesized) => {
            is_prototype(ast, parenthesized.expression(ast), constructor, undeclared)
        }
        ExprData::MemberExpression(member) => {
            static_name(ast, member.property(ast)) == Some("prototype")
                && is_global(ast, member.object(ast), constructor, undeclared)
        }
        _ => false,
    }
}

/// Whether `expr` reads the global `name`.
fn is_global(ast: &Ast<'_>, expr: Expr, name: &str, undeclared: &IdSet<NodeId>) -> bool {
    matches!(ast.expr_data(expr), ExprData::IdentifierReference(object)
        if ast.get_utf8(object.name(ast)) == name && undeclared.contains(object.node_id()))
}

/// Whether the function `function` of the global `object`, such as
/// `Reflect.get`, takes an object and then a property name.
fn names_property(object: &str, function: &str) -> bool {
    match object {
        "Object" => matches!(
            function,
            "defineProperty" | "getOwnPropertyDescriptor" | "hasOwn"
        ),
        "Reflect" => matches!(
            function,
            "defineProperty"
                | "deleteProperty"
                | "get"
                | "getOwnPropertyDescriptor"
                | "has"
                | "set"
        ),
        // The replacer array of `JSON.stringify(a, ["b"])`.
        "JSON" => function == "stringify",
        _ => false,
    }
}

/// The reads of the variables that hold a function that names a property.
#[derive(Default)]
struct FunctionAliases<'a> {
    /// Functions that take an object and then a property name, as `get` in
    /// `const get = Reflect.get` and `has` in
    /// `const has = Function.call.bind(Object.prototype.hasOwnProperty)`.
    functions: IdSet<NodeId>,
    /// Methods of `Object.prototype` that take a property name, as `hasOwn`
    /// in `const hasOwn = Object.prototype.hasOwnProperty`, which
    /// `hasOwn.call(a, "b")` calls.
    methods: IdSet<NodeId>,
    /// Functions that take a property name of an object that `bind` binds,
    /// as `has` in `const has = Function.call.bind(hasOwn, a)`, with the
    /// object.
    bound: FxHashMap<NodeId, Expr>,
    /// Global objects with functions that take a property name, as
    /// `reflect` in `const reflect = Reflect`, with the names of the objects
    /// that each may hold, as both for `api` in
    /// `const api = c ? Object : Reflect`.
    objects: FxHashMap<NodeId, Vec<&'static str>>,
    /// Reads of aliases that external code or dynamic scopes (`eval`/`with`)
    /// may reassign, so property names passed through them must be kept
    /// unmangled rather than renamed or ignored.
    uncertain: IdSet<NodeId>,
    /// Functions of global objects that the program assigns another value
    /// to, as `defineProperty` in `Object.defineProperty = wrapper` and
    /// `Object.assign(Object, { defineProperty: wrapper })`, with the names of
    /// their objects.
    replaced: Vec<(&'static str, &'a str)>,
}

impl FunctionAliases<'_> {
    /// Whether the program assigns another value to the function `function`
    /// of the global `object`, so a call of it may call that value.
    fn replaced(&self, object: &str, function: &str) -> bool {
        self.replaced
            .iter()
            .any(|&(replaced, name)| replaced == object && name == function)
    }

    /// Whether one of the global `objects` has the function `function`,
    /// which takes an object and then a property name, and then whether the
    /// program replaces it on one of them.
    fn function_of(&self, objects: &[&str], function: &str) -> Option<bool> {
        objects
            .iter()
            .any(|object| names_property(object, function))
            .then(|| objects.iter().any(|object| self.replaced(object, function)))
    }

    /// Each kind of value that the alias read `node` may hold, with whether
    /// the read is uncertain, as both kinds for `has` in
    /// `const has = c ? Reflect.has : Reflect.has.bind(null, a)`.
    fn kinds(&self, node: NodeId) -> impl Iterator<Item = (Alias, bool)> + '_ {
        let uncertain = self.uncertain.contains(node);
        [
            self.functions.contains(node).then_some(Alias::Function),
            self.methods.contains(node).then_some(Alias::Method),
            self.bound.get(&node).map(|&object| Alias::Bound(object)),
        ]
        .into_iter()
        .flatten()
        .chain(
            self.objects
                .get(&node)
                .into_iter()
                .flatten()
                .map(|&name| Alias::Object(name)),
        )
        .map(move |alias| (alias, uncertain))
    }
}

/// What a variable in `FunctionAliases` holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Alias {
    Function,
    Method,
    /// A function with the object bound, which is the value.
    Bound(Expr),
    /// A global object, as `Reflect`.
    Object(&'static str),
}

/// The global objects with functions that take a property name.
const GLOBAL_OBJECTS: [&str; 3] = ["Object", "Reflect", "JSON"];

/// The names of the global objects with functions that take a property name,
/// as `Reflect`, that `expr` may read, also as a property of the global
/// object, as in `globalThis.Reflect`, and through a variable in `aliases`,
/// as `reflect` in `const reflect = Reflect`, which may hold one of several
/// objects, as `api` in `const api = c ? Object : Reflect`.
fn global_names<'b>(
    ast: &Ast<'_>,
    expr: Expr,
    undeclared: &IdSet<NodeId>,
    aliases: &'b FunctionAliases,
) -> Option<(&'b [&'static str], bool)> {
    let name = match ast.expr_data(expr) {
        ExprData::IdentifierReference(object) => {
            if let Some(names) = aliases.objects.get(&object.node_id()) {
                return Some((names, aliases.uncertain.contains(object.node_id())));
            }
            if !undeclared.contains(object.node_id()) {
                return None;
            }
            ast.get_utf8(object.name(ast))
        }
        ExprData::MemberExpression(member)
            if ["globalThis", "window", "self", "global"]
                .iter()
                .any(|global| is_global(ast, member.object(ast), global, undeclared)) =>
        {
            static_name(ast, member.property(ast))?
        }
        ExprData::ParenthesizedExpression(parenthesized) => {
            return global_names(ast, parenthesized.expression(ast), undeclared, aliases);
        }
        _ => return None,
    };
    let index = GLOBAL_OBJECTS.iter().position(|&global| global == name)?;
    Some((&GLOBAL_OBJECTS[index..=index], false))
}

/// What `expr` is among the values that `FunctionAliases` tracks, and whether
/// it passes through an uncertain alias. A value with a fallback, as
/// `Object.hasOwn || hasOwn` or `a ? Reflect.get : get`, is uncertain.
fn classify(
    ast: &Ast<'_>,
    expr: Expr,
    aliases: &FunctionAliases,
    undeclared: &IdSet<NodeId>,
) -> Option<(Alias, bool)> {
    if let Some((names, uncertain)) = global_names(ast, expr, undeclared, aliases) {
        return Some((Alias::Object(names[0]), uncertain));
    }
    match ast.expr_data(expr) {
        ExprData::MemberExpression(member) => {
            let name = static_name(ast, member.property(ast))?;
            if let Some((objects, uncertain)) =
                global_names(ast, member.object(ast), undeclared, aliases)
                && let Some(replaced) = aliases.function_of(objects, name)
            {
                Some((Alias::Function, uncertain || replaced))
            } else if is_property_name_method(name)
                && is_prototype(ast, member.object(ast), "Object", undeclared)
            {
                Some((Alias::Method, false))
            } else {
                None
            }
        }
        ExprData::IdentifierReference(source) => aliases.kinds(source.node_id()).next(),
        ExprData::LogicalExpression(logical) => {
            classify(ast, logical.left(ast), aliases, undeclared)
                .or_else(|| classify(ast, logical.right(ast), aliases, undeclared))
                .map(|(alias, _)| (alias, true))
        }
        ExprData::ConditionalExpression(conditional) => {
            classify(ast, conditional.consequent(ast), aliases, undeclared)
                .or_else(|| classify(ast, conditional.alternate(ast), aliases, undeclared))
                .map(|(alias, _)| (alias, true))
        }
        _ => None,
    }
}

/// What `expr` is among the values that `FunctionAliases` tracks, as with
/// `classify`, also when a call to `bind` makes it, as
/// `Object.prototype.hasOwnProperty.bind(a)`.
fn classify_value(
    ast: &Ast<'_>,
    expr: Expr,
    aliases: &FunctionAliases,
    undeclared: &IdSet<NodeId>,
) -> Option<(Alias, bool)> {
    match ast.expr_data(expr) {
        ExprData::CallExpression(call) => bound_alias(ast, call, aliases, undeclared),
        _ => classify(ast, expr, aliases, undeclared),
    }
}

/// The nodes of the arena that have one of `kinds`. The kind of each node is
/// tested with a bit mask, not with a branch for each kind, which is slow
/// because the kinds of consecutive nodes are unpredictable.
fn nodes_of<'a, const N: usize>(
    ast: &'a Ast<'_>,
    kinds: [NodeKind; N],
) -> impl Iterator<Item = NodeId> + 'a {
    let mut mask = [0u64; 4];
    for kind in kinds {
        mask[kind as usize / 64] |= 1 << (kind as usize % 64);
    }
    ast.node_kinds()
        .raw
        .iter()
        .enumerate()
        .filter(move |&(_, &kind)| (mask[kind as usize / 64] >> (kind as usize % 64)) & 1 != 0)
        .map(|(index, _)| NodeId::from_usize(index))
}

/// Whether `classify_value` may find what the arm `arm` of a value is, with
/// some aliases: whether it reads a global object or a variable, a function
/// or a method by such a name, as `Reflect.get` or `a.hasOwnProperty`, or
/// calls `bind`.
fn may_classify(ast: &Ast<'_>, arm: Expr, undeclared: &IdSet<NodeId>) -> bool {
    match ast.expr_data(arm) {
        ExprData::IdentifierReference(reference) => {
            !undeclared.contains(reference.node_id())
                || GLOBAL_OBJECTS.contains(&ast.get_utf8(reference.name(ast)))
        }
        ExprData::MemberExpression(member) => {
            static_name(ast, member.property(ast)).is_some_and(|name| {
                is_property_name_method(name)
                    || GLOBAL_OBJECTS
                        .iter()
                        .any(|&object| object == name || names_property(object, name))
            })
        }
        ExprData::CallExpression(call) => matches!(
            ast.expr_data(call.callee(ast)),
            ExprData::MemberExpression(bind) if static_name(ast, bind.property(ast)) == Some("bind")
        ),
        _ => false,
    }
}

/// Calls `f` with each value that `expr` can evaluate to through a logical or
/// conditional expression, as `a` and `b` in `c ? a : b`, or with `expr`.
fn for_each_arm(ast: &Ast<'_>, expr: Expr, f: &mut impl FnMut(Expr)) {
    match ast.expr_data(expr) {
        ExprData::LogicalExpression(logical) => {
            for_each_arm(ast, logical.left(ast), f);
            for_each_arm(ast, logical.right(ast), f);
        }
        ExprData::ConditionalExpression(conditional) => {
            for_each_arm(ast, conditional.consequent(ast), f);
            for_each_arm(ast, conditional.alternate(ast), f);
        }
        ExprData::ParenthesizedExpression(parenthesized) => {
            for_each_arm(ast, parenthesized.expression(ast), f);
        }
        _ => f(expr),
    }
}

/// Each kind of value that each arm of `value` may hold, as the function and
/// the bound function in `c ? Reflect.has : Reflect.has.bind(null, a)`.
fn arm_kinds(
    ast: &Ast<'_>,
    value: Expr,
    aliases: &FunctionAliases,
    undeclared: &IdSet<NodeId>,
) -> Vec<(Alias, bool)> {
    let mut kinds = Vec::new();
    for_each_arm(ast, value, &mut |arm| {
        let start = kinds.len();
        // A copy of an alias holds each kind of value that the alias may
        // hold, as `copy` in `const copy = has` takes the name second or
        // first when `has` does.
        if let ExprData::IdentifierReference(source) = ast.expr_data(arm) {
            kinds.extend(aliases.kinds(source.node_id()));
        }
        if kinds.len() == start {
            kinds.extend(classify_value(ast, arm, aliases, undeclared));
        }
    });
    kinds
}

/// Finds the variables that hold a function that names a property, as `get`
/// in `const get = Reflect.get` and `const { get } = Reflect`, and
/// `hasOwnProperty` in `const { hasOwnProperty } = Object.prototype`, also
/// through another such variable, as `read` in `const read = get`.
///
/// A variable that may hold another value is an uncertain alias, so calls
/// through it keep the passed property names unmangled rather than breaking
/// either the builtin or the other function. Such a variable is initialized
/// with a fallback, as `Object.hasOwn || hasOwn`, has a default value, as
/// `has` in `const { hasOwn: has = hasOwn } = Object`, is assigned another value,
/// as in `if (!has) has = hasOwn`, or is declared again, as
/// `var get = (a, b) => b` is with `var get = Reflect.get`. Global script
/// `var` bindings and bindings in dynamic scopes (`eval`/`with`) are uncertain
/// too, because external or dynamic code may assign them. So are the
/// functions that the program replaces, as `Object.defineProperty` in
/// `Object.defineProperty = wrapper` and
/// `Object.assign(Object, { defineProperty: wrapper })`, also with the object
/// literal in a variable, as in `Object.assign(Object, override)`, and through
/// a variable that holds the object, as in `O.defineProperty = wrapper`, which
/// replaces the function of each object that `O` may hold, as both for
/// `const O = c ? Object : Reflect`, and the variables that hold them. The
/// program can also replace a function with a property descriptor, as
/// `Object.hasOwn` in `Object.defineProperty(Object, "hasOwn", descriptor)`,
/// also through a variable that is initialized with `Object.defineProperty`
/// or destructures it, as `define` in `const { defineProperty: define } = Object`,
/// or that copies such a variable, as `install` in `const install = define`,
/// and in `Object.defineProperties(Object, { hasOwn: descriptor })`, or set
/// it by name, as in `Reflect.set(Object, "hasOwn", wrapper)`. A variable that
/// is assigned such a function, as `has` in `has = Object.hasOwn`, is an
/// uncertain alias too.
fn function_aliases<'a>(
    ast: &Ast<'a>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    undeclared: &IdSet<NodeId>,
) -> FunctionAliases<'a> {
    /// What a candidate value is assigned to.
    #[derive(Clone, Copy)]
    enum Target {
        /// A variable, by its binding or the reference that assigns it.
        Variable(NodeId),
        /// A pattern that destructures the value, as `{ get }` in
        /// `const { get } = Reflect`.
        Pattern(ObjectPattern),
    }
    let mut aliases = FunctionAliases::default();
    // Adds `alias` to the reads of `variable`, and tells whether a read gains
    // a kind or becomes uncertain.
    let add =
        |aliases: &mut FunctionAliases, variable: NodeId, alias: Alias, mut uncertain: bool| {
            let Some(symbol) = semantic.symbol_of(variable).or_else(|| {
                semantic
                    .reference_of(variable)
                    .and_then(|id| semantic.reference(id).symbol)
            }) else {
                return false;
            };
            let flags = semantic.symbol(symbol).flags;
            let uses = semantic.uses(symbol);
            uncertain |= dynamic.contains(semantic, symbol)
                || (semantic.scope(semantic.scope_of_symbol(symbol)).kind == ScopeKind::Global
                    && flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR))
                || semantic.declarations(symbol).len() != 1
                || uses
                    .iter()
                    .any(|&id| semantic.reference(id).flags.is_write());
            let mut changed = false;
            for &id in uses {
                let node = semantic.reference(id).node;
                changed |= match alias {
                    Alias::Function => aliases.functions.insert(node),
                    Alias::Method => aliases.methods.insert(node),
                    Alias::Bound(object) => aliases.bound.insert(node, object).is_none(),
                    Alias::Object(name) => {
                        let names = aliases.objects.entry(node).or_default();
                        let added = !names.contains(&name);
                        if added {
                            names.push(name);
                        }
                        added
                    }
                };
                if uncertain {
                    changed |= aliases.uncertain.insert(node);
                }
            }
            changed
        };
    // Whether a variable that `value` is assigned to may be an alias. The
    // other variables are not checked in each round of `resolve`.
    let may_alias = |value: Expr| {
        let mut may = false;
        if matches!(
            ast.expr_data(value),
            ExprData::MemberExpression(_)
                | ExprData::IdentifierReference(_)
                | ExprData::CallExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ConditionalExpression(_)
        ) {
            for_each_arm(ast, value, &mut |arm| {
                may |= may_classify(ast, arm, undeclared);
            });
        }
        may
    };
    // Variables and patterns with the values that initialize or are assigned
    // to them, which can depend on other aliases, as `read` in
    // `const read = get` and `get` in `const { get } = reflect`.
    let mut candidates = Vec::new();
    // The properties that the program assigns, which may replace a function
    // of a global object, as in `Object.defineProperty = wrapper`.
    let mut writes = Vec::new();
    // The calls that may copy the properties of objects to a global object,
    // as `Object.assign(Object, { defineProperty: wrapper })`, or define
    // the properties that the keys of an object name, as
    // `Object.defineProperties(Object, { hasOwn: { value: wrapper } })`.
    let mut assigns = Vec::new();
    // The calls that may define or set a property of a global object by
    // name, as `Object.defineProperty(Object, "hasOwn", { value: wrapper })`
    // and `Reflect.set(Object, "hasOwn", wrapper)`, also through a variable
    // that holds the function, as `define` in
    // `define(Object, "hasOwn", descriptor)`.
    let mut defines = Vec::new();
    // The variables that an object literal initializes, which such a call
    // may copy, as `override` in `const override = { defineProperty: f }`.
    let mut objects = Vec::new();
    for index in 0..ast.node_count() {
        match ast.kind_data(NodeId::from_usize(index)) {
            NodeKindData::VariableDeclarator(declarator) => {
                let Some(init) = declarator.init(ast) else {
                    continue;
                };
                match ast.binding_pattern_data(declarator.id(ast)) {
                    BindingPatternData::BindingIdentifier(binding) if may_alias(init) => {
                        candidates.push((Target::Variable(binding.node_id()), init));
                    }
                    BindingPatternData::BindingIdentifier(binding) => {
                        if let ExprData::ObjectExpression(object) = ast.expr_data(init) {
                            objects.push((binding.node_id(), object));
                        }
                    }
                    BindingPatternData::ObjectPattern(pattern) => {
                        candidates.push((Target::Pattern(pattern), init));
                    }
                    _ => {}
                }
            }
            NodeKindData::AssignmentExpression(assignment) => {
                let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(assignment.left(ast))
                else {
                    continue;
                };
                match ast.simple_assignment_target_data(target) {
                    SimpleAssignmentTargetData::MemberExpression(member) => writes.push(member),
                    SimpleAssignmentTargetData::IdentifierReference(reference)
                        if matches!(
                            assignment.operator(ast),
                            AssignmentOperator::Assign
                                | AssignmentOperator::LogicalOrAssign
                                | AssignmentOperator::LogicalAndAssign
                                | AssignmentOperator::NullishAssign
                        ) && may_alias(assignment.right(ast)) =>
                    {
                        candidates
                            .push((Target::Variable(reference.node_id()), assignment.right(ast)));
                    }
                    _ => {}
                }
            }
            NodeKindData::CallExpression(call) => match ast.expr_data(call.callee(ast)) {
                ExprData::MemberExpression(callee) => {
                    match static_name(ast, callee.property(ast)) {
                        Some("assign" | "defineProperties") => assigns.push((callee, call)),
                        Some("defineProperty" | "set") => defines.push(call),
                        _ => {}
                    }
                }
                ExprData::IdentifierReference(_) if defined_name(ast, call).is_some() => {
                    defines.push(call);
                }
                _ => {}
            },
            _ => {}
        }
    }
    // A copy of a copy is an alias too, and an alias that is declared later
    // can give a variable another kind, as `fallback` does for `call` in
    // `const call = c ? Reflect.has : fallback` before
    // `const fallback = Reflect.has.bind(null, a)`. So the variables are
    // checked again until no read gains a kind. Kinds are only added, so this
    // ends. With `objects`, only the variables that hold a global object are
    // found.
    let resolve = |aliases: &mut FunctionAliases<'a>,
                   candidates: &mut Vec<(Target, Expr)>,
                   objects: bool| loop {
        let mut changed = false;
        candidates.retain(|&(target, init)| match target {
            Target::Pattern(_) if objects => true,
            Target::Pattern(pattern) => {
                let objects = global_names(ast, init, undeclared, aliases)
                    .map(|(objects, uncertain)| (objects.to_vec(), uncertain));
                let prototype = is_prototype(ast, init, "Object", undeclared);
                if objects.is_none() && !prototype {
                    return true;
                }
                for id in pattern.properties(ast).iter() {
                    let property = ast.get_node_in_sub_range(id);
                    let Some(name) = static_name(ast, property.key(ast)) else {
                        continue;
                    };
                    // A binding with a default value, as `has` in
                    // `const { hasOwn: has = fallback } = Object`, holds the
                    // default when the property is `undefined`, so it is an
                    // uncertain alias of both, as with `Object.hasOwn || fallback`.
                    let Some((binding, default)) = property_binding(ast, property.value(ast))
                    else {
                        continue;
                    };
                    let variable = binding.node_id();
                    if let Some((objects, uncertain)) = &objects
                        && let Some(replaced) = aliases.function_of(objects, name)
                    {
                        let uncertain = *uncertain || replaced || default.is_some();
                        changed |= add(aliases, variable, Alias::Function, uncertain);
                    } else if prototype && is_property_name_method(name) {
                        changed |= add(aliases, variable, Alias::Method, default.is_some());
                    }
                    if let Some(default) = default {
                        for (alias, _) in arm_kinds(ast, default, aliases, undeclared) {
                            changed |= add(aliases, variable, alias, true);
                        }
                    }
                }
                false
            }
            // Each arm of a value with a fallback, as `Object.hasOwn` and
            // `hasOwn` in `Object.hasOwn || hasOwn`, gives an uncertain alias,
            // so the names passed where either arm takes them are kept, as
            // for `c ? Reflect.has : Reflect.has.bind(null, a)`.
            Target::Variable(variable) => {
                let fallback = matches!(
                    ast.expr_data(init),
                    ExprData::LogicalExpression(_) | ExprData::ConditionalExpression(_)
                );
                let mut kinds = arm_kinds(ast, init, aliases, undeclared);
                if objects {
                    kinds.retain(|&(alias, _)| matches!(alias, Alias::Object(_)));
                }
                for &(alias, uncertain) in &kinds {
                    changed |= add(aliases, variable, alias, uncertain || fallback);
                }
                true
            }
        });
        if !changed {
            break;
        }
    };
    // The objects are found first, so that the functions that the program
    // replaces through them are known before the variables that hold the
    // functions, as with `O.defineProperty = wrapper` and
    // `const define = O.defineProperty`.
    resolve(&mut aliases, &mut candidates, true);
    // A variable that may hold one of several objects, as `api` in
    // `const api = c ? Object : Reflect`, may replace the function of each.
    let mut replaced = Vec::new();
    for member in writes {
        if let Some(function) = static_name(ast, member.property(ast))
            && let Some((objects, _)) = global_names(ast, member.object(ast), undeclared, &aliases)
        {
            for &object in objects {
                if names_property(object, function) {
                    replaced.push((object, function));
                }
            }
        }
    }
    for call in defines {
        let Some(ArgumentData::Expr(target)) = call
            .arguments(ast)
            .iter()
            .next()
            .map(|id| ast.argument_data(ast.get_node_in_sub_range(id)))
        else {
            continue;
        };
        let Some((targets, _)) = global_names(ast, target, undeclared, &aliases) else {
            continue;
        };
        let Some(function) = defined_name(ast, call)
            .filter(|&name| targets.iter().any(|object| names_property(object, name)))
        else {
            continue;
        };
        // The object and the name of the function that the callee reads.
        let (holder, helper) = match ast.expr_data(call.callee(ast)) {
            ExprData::MemberExpression(helper) => {
                (helper.object(ast), static_name(ast, helper.property(ast)))
            }
            // A variable that is initialized with the function, as `define`
            // in `const define = Object.defineProperty`, or that destructures
            // it, as in `const { defineProperty: define } = Object`, also
            // through a copy of such a variable, as `install` in
            // `const install = define`. The walk stops at a cycle, as in
            // `var a = b, b = a`.
            ExprData::IdentifierReference(reference) => {
                let binding_of = |reference: NodeId| {
                    let symbol = semantic
                        .reference(semantic.reference_of(reference)?)
                        .symbol?;
                    Some(
                        semantic
                            .declaration(semantic.symbol(symbol).declaration)
                            .node,
                    )
                };
                let Some(mut binding) = binding_of(reference.node_id()) else {
                    continue;
                };
                let mut seen = Vec::new();
                while let Some(source) =
                    candidates.iter().find_map(|&(target, init)| match target {
                        Target::Variable(node) if node == binding => {
                            match ast.expr_data(skip_parentheses(ast, init)) {
                                ExprData::IdentifierReference(source) => {
                                    binding_of(source.node_id())
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    })
                    && !seen.contains(&source)
                {
                    seen.push(binding);
                    binding = source;
                }
                let Some(helper) = candidates.iter().find_map(|&(target, init)| match target {
                    Target::Variable(node) if node == binding => {
                        match ast.expr_data(skip_parentheses(ast, init)) {
                            ExprData::MemberExpression(helper) => {
                                Some((helper.object(ast), static_name(ast, helper.property(ast))))
                            }
                            _ => None,
                        }
                    }
                    Target::Variable(_) => None,
                    Target::Pattern(pattern) => pattern
                        .properties(ast)
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id))
                        .find(|property| {
                            property_binding(ast, property.value(ast))
                                .is_some_and(|(variable, _)| variable.node_id() == binding)
                        })
                        .map(|property| (init, static_name(ast, property.key(ast)))),
                }) else {
                    continue;
                };
                helper
            }
            _ => continue,
        };
        if let Some(helper @ ("defineProperty" | "set")) = helper
            && let Some((holders, _)) = global_names(ast, holder, undeclared, &aliases)
            && holders.iter().any(|holder| names_property(holder, helper))
        {
            for &object in targets {
                if names_property(object, function) {
                    replaced.push((object, function));
                }
            }
        }
    }
    // The object literal that `source` is or that a variable holds, as in
    // `Object.assign(Object, override)`.
    let object_of = |source: Expr| match ast.expr_data(skip_parentheses(ast, source)) {
        ExprData::ObjectExpression(source) => Some(source),
        ExprData::IdentifierReference(reference) => {
            let symbol = semantic
                .reference_of(reference.node_id())
                .and_then(|id| semantic.reference(id).symbol)?;
            let binding = semantic
                .declaration(semantic.symbol(symbol).declaration)
                .node;
            objects
                .iter()
                .find(|&&(node, _)| node == binding)
                .map(|&(_, source)| source)
        }
        _ => None,
    };
    for (callee, call) in assigns {
        if !global_names(ast, callee.object(ast), undeclared, &aliases)
            .is_some_and(|(names, _)| names.contains(&"Object"))
        {
            continue;
        }
        let mut arguments = call
            .arguments(ast)
            .iter()
            .map(|id| ast.argument_data(ast.get_node_in_sub_range(id)));
        let Some(ArgumentData::Expr(target)) = arguments.next() else {
            continue;
        };
        let Some((targets, _)) = global_names(ast, target, undeclared, &aliases) else {
            continue;
        };
        let mut sources: Vec<_> = arguments
            .filter_map(|argument| match argument {
                ArgumentData::Expr(source) => object_of(source),
                ArgumentData::SpreadElement(_) => None,
            })
            .collect();
        // The objects whose properties are seen, so that an object that
        // spreads itself, as `override` in `var override = { ...override }`,
        // ends the walk.
        let mut seen = Vec::new();
        while let Some(source) = sources.pop() {
            if seen.contains(&source.node_id()) {
                continue;
            }
            seen.push(source.node_id());
            for id in source.properties(ast).iter() {
                match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                    ObjectPropertyKindData::ObjectProperty(property) => {
                        if let Some(function) = static_name(ast, property.key(ast)) {
                            for &object in targets {
                                if names_property(object, function) {
                                    replaced.push((object, function));
                                }
                            }
                        }
                    }
                    // The properties that a source spreads are copied too,
                    // as those of `override` in
                    // `Object.assign(Object, { ...override })`.
                    ObjectPropertyKindData::SpreadElement(spread) => {
                        sources.extend(object_of(spread.argument(ast)));
                    }
                }
            }
        }
    }
    aliases.replaced = replaced;
    resolve(&mut aliases, &mut candidates, false);
    aliases
}

/// The variable that the value `value` of a property of an object pattern
/// binds, with its default value, as `has` and `fallback` in
/// `const { hasOwn: has = fallback } = Object`.
fn property_binding(
    ast: &Ast<'_>,
    value: BindingPattern,
) -> Option<(BindingIdentifier, Option<Expr>)> {
    match ast.binding_pattern_data(value) {
        BindingPatternData::BindingIdentifier(binding) => Some((binding, None)),
        BindingPatternData::AssignmentPattern(pattern) => {
            match ast.binding_pattern_data(pattern.left(ast)) {
                BindingPatternData::BindingIdentifier(binding) => {
                    Some((binding, Some(pattern.right(ast))))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The name that the second argument of `call` gives as a string literal, as
/// `"b"` in `Object.defineProperty(a, "b", c)`.
fn defined_name<'a>(ast: &Ast<'a>, call: CallExpression) -> Option<&'a str> {
    match ast.argument_data(ast.get_node_in_sub_range(call.arguments(ast).iter().nth(1)?)) {
        ArgumentData::Expr(name) => match ast.expr_data(name) {
            ExprData::StringLiteral(literal) => ast.get_wtf8(literal.value(ast)).as_str(),
            _ => None,
        },
        ArgumentData::SpreadElement(_) => None,
    }
}

/// What a call to `bind` makes of a method `a` that takes a property name,
/// as `Function.call.bind(a)` and `a.bind(b)` do, or of a function such as
/// `Reflect.get`, as `Reflect.get.bind(Reflect)` does: a function of the
/// object and the name, or, when `bind` binds the object too, as in
/// `Function.call.bind(a, b)` and `a.bind(b)`, a function of the name.
/// When `bind` binds the name too, the function takes no name.
fn bound_alias(
    ast: &Ast<'_>,
    call: CallExpression,
    aliases: &FunctionAliases,
    undeclared: &IdSet<NodeId>,
) -> Option<(Alias, bool)> {
    let (start, uncertain) = bound_arguments(ast, call, aliases, undeclared)?;
    let mut arguments = call.arguments(ast).iter().skip(start);
    let Some(object) = arguments.next() else {
        return Some((Alias::Function, uncertain));
    };
    match ast.argument_data(ast.get_node_in_sub_range(object)) {
        ArgumentData::Expr(object) if arguments.next().is_none() => {
            Some((Alias::Bound(object), uncertain))
        }
        _ => None,
    }
}

/// The index of the first argument of the call `call` to `bind` that the
/// function it makes passes on as the object and then the name, when `bind`
/// makes such a function: 1 for `Function.call.bind(a, ...)` of a method `a`
/// such as `Object.prototype.hasOwnProperty`, 0 for `a.bind(...)`, whose
/// first argument is the object, and 1 for `Reflect.get.bind(c, ...)` of a
/// function that takes an object and then a name, whose first argument is
/// `this`. A spread argument hides the positions, so it gives `None`.
fn bound_arguments(
    ast: &Ast<'_>,
    call: CallExpression,
    aliases: &FunctionAliases,
    undeclared: &IdSet<NodeId>,
) -> Option<(usize, bool)> {
    let arguments = call.arguments(ast);
    if arguments.iter().any(|id| {
        matches!(
            ast.argument_data(ast.get_node_in_sub_range(id)),
            ArgumentData::SpreadElement(_)
        )
    }) {
        return None;
    }
    if let Some(method) = is_bound_call(ast, call, undeclared) {
        return match classify(ast, method, aliases, undeclared) {
            Some((Alias::Method, uncertain)) => Some((1, uncertain)),
            _ => None,
        };
    }
    let ExprData::MemberExpression(bind) = ast.expr_data(call.callee(ast)) else {
        return None;
    };
    if static_name(ast, bind.property(ast)) != Some("bind") {
        return None;
    }
    match classify(ast, bind.object(ast), aliases, undeclared)? {
        (Alias::Method, uncertain) if !arguments.is_empty() => Some((0, uncertain)),
        (Alias::Function, uncertain) => Some((1, uncertain)),
        _ => None,
    }
}

/// The method `a` of `Function.call.bind(a)` or
/// `Function.prototype.call.bind(a)`, which calls `a` with its first argument
/// as `this`.
fn is_bound_call(ast: &Ast<'_>, call: CallExpression, undeclared: &IdSet<NodeId>) -> Option<Expr> {
    let ExprData::MemberExpression(bind) = ast.expr_data(call.callee(ast)) else {
        return None;
    };
    let ExprData::MemberExpression(function) = ast.expr_data(bind.object(ast)) else {
        return None;
    };
    if static_name(ast, bind.property(ast)) != Some("bind")
        || static_name(ast, function.property(ast)) != Some("call")
        || !(is_global(ast, function.object(ast), "Function", undeclared)
            || is_prototype(ast, function.object(ast), "Function", undeclared))
    {
        return None;
    }
    match ast.argument_data(ast.get_node_in_sub_range(call.arguments(ast).iter().next()?)) {
        ArgumentData::Expr(method) => Some(method),
        ArgumentData::SpreadElement(_) => None,
    }
}

/// Calls `f` with `argument`, the name argument of a call such as
/// `Reflect.get(a, "b")`, or with each element of it when it is an array, as
/// the replacer of `JSON.stringify(a, ["b", "c"])` is, also of each array
/// that a conditional or logical expression can evaluate to, as in
/// `JSON.stringify(a, c ? ["b"] : ["d"])`, of the array that a read in
/// `constants` reads, as `b` in `const keys = ["b"]` for
/// `JSON.stringify(a, keys)`, and of the arrays that an array spreads, as in
/// `JSON.stringify(a, [...keys])`, also through a conditional expression, as
/// in `JSON.stringify(a, [...(c ? ["b"] : [])])`, and of the arrays that a
/// method copies, as in `JSON.stringify(a, keys.concat(["b"]))`, or that
/// another call is given, as in `JSON.stringify(a, keys.filter(Boolean))`,
/// for which the third argument of `f` is `true`. The second argument of `f`
/// holds the reads of such constants that lead to the name, outermost first,
/// as the reads of `keys` and `base` for `"b"` in `const base = ["b"]` and
/// `const keys = [...base]`. Such a read is given itself first, so it is
/// seen even when its array holds no name that `f` is given, as for
/// `const keys = [...load()]` that `keys.push("b")` fills.
fn for_each_name(
    ast: &Ast<'_>,
    argument: Expr,
    constants: &FxHashMap<NodeId, Expr>,
    f: &mut impl FnMut(Expr, &[NodeId], bool),
) {
    visit_names(ast, argument, constants, true, f);
}

/// Like [`for_each_name`], but when `follow_constants` is false, a read of a
/// constant array is given to `f` without visiting the array's elements. A
/// worklist that visits each array by itself uses this to see only the
/// arrays that an array reads directly.
fn visit_names(
    ast: &Ast<'_>,
    argument: Expr,
    constants: &FxHashMap<NodeId, Expr>,
    follow_constants: bool,
    f: &mut impl FnMut(Expr, &[NodeId], bool),
) {
    /// `arrays` holds the constant arrays whose elements are visited, with
    /// whether a method copies them. Each read of such an array is given to
    /// `f`, but the elements are visited only once, so arrays that reuse
    /// other arrays, as in `const b = a.concat(a)`, are visited in linear
    /// time, and an array that spreads itself, as in `var a = [...a]`, ends
    /// the walk. `reads` holds the reads that lead to the array, and `copied`
    /// tells whether a method copies the elements.
    #[expect(clippy::too_many_arguments)]
    fn visit(
        ast: &Ast<'_>,
        argument: Expr,
        constants: &FxHashMap<NodeId, Expr>,
        arrays: &mut FxHashSet<(NodeId, bool)>,
        reads: &mut Vec<NodeId>,
        copied: bool,
        follow_constants: bool,
        f: &mut impl FnMut(Expr, &[NodeId], bool),
    ) {
        match ast.expr_data(argument) {
            ExprData::ArrayExpression(array) => {
                for id in array.elements(ast).iter() {
                    let Some(element) = ast.get_node_in_sub_range(id) else {
                        continue;
                    };
                    match ast.argument_data(element) {
                        ArgumentData::Expr(element) => f(element, reads, copied),
                        ArgumentData::SpreadElement(spread) => {
                            for_each_spread_source(ast, spread.argument(ast), &mut |source| {
                                visit(
                                    ast,
                                    source,
                                    constants,
                                    arrays,
                                    reads,
                                    copied,
                                    follow_constants,
                                    f,
                                );
                            });
                        }
                    }
                }
            }
            ExprData::CallExpression(call) => {
                let mut sources = false;
                for_each_copied_source(ast, call, constants, &mut |source| {
                    sources = true;
                    visit(
                        ast,
                        source,
                        constants,
                        arrays,
                        reads,
                        true,
                        follow_constants,
                        f,
                    );
                });
                if !sources {
                    f(argument, reads, copied);
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                visit(
                    ast,
                    conditional.consequent(ast),
                    constants,
                    arrays,
                    reads,
                    copied,
                    follow_constants,
                    f,
                );
                visit(
                    ast,
                    conditional.alternate(ast),
                    constants,
                    arrays,
                    reads,
                    copied,
                    follow_constants,
                    f,
                );
            }
            ExprData::LogicalExpression(logical) => {
                visit(
                    ast,
                    logical.left(ast),
                    constants,
                    arrays,
                    reads,
                    copied,
                    follow_constants,
                    f,
                );
                visit(
                    ast,
                    logical.right(ast),
                    constants,
                    arrays,
                    reads,
                    copied,
                    follow_constants,
                    f,
                );
            }
            ExprData::SequenceExpression(sequence) => {
                if let Some(last) = sequence.expressions(ast).iter().next_back() {
                    let last = ast.get_node_in_sub_range(last);
                    visit(
                        ast,
                        last,
                        constants,
                        arrays,
                        reads,
                        copied,
                        follow_constants,
                        f,
                    );
                }
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                visit(
                    ast,
                    parenthesized.expression(ast),
                    constants,
                    arrays,
                    reads,
                    copied,
                    follow_constants,
                    f,
                );
            }
            ExprData::IdentifierReference(reference) => match constants.get(&reference.node_id()) {
                Some(&array) => {
                    reads.push(reference.node_id());
                    f(argument, reads, copied);
                    if follow_constants && arrays.insert((array.node_id(), copied)) {
                        visit(
                            ast,
                            array,
                            constants,
                            arrays,
                            reads,
                            copied,
                            follow_constants,
                            f,
                        );
                    }
                    reads.pop();
                }
                _ => f(argument, reads, copied),
            },
            _ => f(argument, reads, copied),
        }
    }
    visit(
        ast,
        argument,
        constants,
        &mut FxHashSet::default(),
        &mut Vec::new(),
        false,
        follow_constants,
        f,
    );
}

/// Calls `f` with each value whose elements the call `call` can return. A
/// method that copies elements gives those of its receiver, as `keys` in
/// `keys.slice(1)`, of its arguments, as in `Array.of("b")`, or of both, as
/// in `keys.concat(["b"])`. Another call that is given an array, a constant
/// array, or the value of a call, as `keys` in `keys.filter(Boolean)`,
/// `Array.from(keys)`, and `pick(keys)`, can return the elements of each.
/// Its other arguments, as `Boolean`, are taken for callbacks and options.
/// The program may replace such a method, which then reads the elements as
/// strings.
fn for_each_copied_source(
    ast: &Ast<'_>,
    call: CallExpression,
    constants: &FxHashMap<NodeId, Expr>,
    f: &mut impl FnMut(Expr),
) {
    let member = match ast.expr_data(call.callee(ast)) {
        ExprData::MemberExpression(member) => Some(member),
        _ => None,
    };
    let method = member.and_then(|member| static_name(ast, member.property(ast)));
    let copy = copied_receiver(ast, call).is_some();
    let gives = |value: Expr| {
        copy || match ast.expr_data(skip_parentheses(ast, value)) {
            ExprData::ArrayExpression(_) | ExprData::CallExpression(_) => true,
            ExprData::IdentifierReference(reference) => {
                constants.contains_key(&reference.node_id())
            }
            _ => false,
        }
    };
    if let Some(member) = member
        && method != Some("of")
        && gives(member.object(ast))
    {
        f(member.object(ast));
    }
    if copy && method == Some("slice") {
        return;
    }
    // The index that `with` is given is not an element, as `0` in
    // `keys.with(0, "b")`.
    let index = usize::from(copy && method == Some("with"));
    for id in call.arguments(ast).iter().skip(index) {
        match ast.argument_data(ast.get_node_in_sub_range(id)) {
            ArgumentData::Expr(value) => {
                if gives(value) {
                    f(value);
                }
            }
            ArgumentData::SpreadElement(spread) => {
                for_each_spread_source(ast, spread.argument(ast), &mut |source| {
                    if gives(source) {
                        f(source);
                    }
                });
            }
        }
    }
}

/// The receiver of `call` when the call makes a new array of the elements of
/// its receiver and of its arguments, as `keys.slice(1)`,
/// `keys.concat(["b"])`, `keys.with(0, "b")`, and `Array.of("b")` do.
fn copied_receiver(ast: &Ast<'_>, call: CallExpression) -> Option<Expr> {
    match ast.expr_data(call.callee(ast)) {
        ExprData::MemberExpression(member)
            if matches!(
                static_name(ast, member.property(ast)),
                Some("slice" | "concat" | "with" | "of")
            ) =>
        {
            Some(member.object(ast))
        }
        _ => None,
    }
}

/// Calls `f` with each array literal, variable, or copy of an array, as
/// `keys.slice()`, that the spread argument `expr` can spread, also through a
/// conditional, logical, sequence, or parenthesized expression, as `["a"]` in
/// `...(b ? ["a"] : [])`. A spread string gives its characters, not a name,
/// so other values are skipped.
fn for_each_spread_source(ast: &Ast<'_>, expr: Expr, f: &mut impl FnMut(Expr)) {
    match ast.expr_data(expr) {
        ExprData::ArrayExpression(_) | ExprData::IdentifierReference(_) => f(expr),
        ExprData::CallExpression(call) if copied_receiver(ast, call).is_some() => f(expr),
        ExprData::ConditionalExpression(conditional) => {
            for_each_spread_source(ast, conditional.consequent(ast), f);
            for_each_spread_source(ast, conditional.alternate(ast), f);
        }
        ExprData::LogicalExpression(logical) => {
            for_each_spread_source(ast, logical.left(ast), f);
            for_each_spread_source(ast, logical.right(ast), f);
        }
        ExprData::SequenceExpression(sequence) => {
            if let Some(last) = sequence.expressions(ast).iter().next_back() {
                for_each_spread_source(ast, ast.get_node_in_sub_range(last), f);
            }
        }
        ExprData::ParenthesizedExpression(parenthesized) => {
            for_each_spread_source(ast, parenthesized.expression(ast), f);
        }
        _ => {}
    }
}

/// The arrays that variables hold, as `["a"]` in `const keys = ["a"]`.
#[derive(Default)]
struct ConstantArrays {
    /// The array that each read of such a variable reads.
    reads: FxHashMap<NodeId, Expr>,
    /// Each array, the reads of its variable, and whether external or dynamic
    /// code can also observe the binding.
    arrays: Vec<(Expr, Vec<NodeId>, bool)>,
    /// The variables that are declared once with a function or a class, as
    /// `replacer` in `const replacer = (key, value) => value`. They hold no
    /// names when no code assigns them.
    functions: FxHashSet<SymbolId>,
    /// Whether each variable that a replacer reads holds only a function, as
    /// `holds_function` tells. Many calls can read one variable, as
    /// generated serializers that share one replacer do, and each check
    /// reads every use of it.
    holds_function: RefCell<FxHashMap<SymbolId, bool>>,
}

impl ConstantArrays {
    /// Adds the names of the arrays that calls read names from, through
    /// the reads in `name_reads`. The traversal does not reach an array
    /// from the call, so it is renamed before. Other code, as
    /// `keys.includes("b")`, reads the elements as strings, so their names
    /// are kept then, and so are the names of the arrays that such an array
    /// spreads and the names that such code stores in them, as `"b"` in
    /// `keys.push("b")` and the elements of `defaults` in
    /// `keys.push(...defaults)`, which `stored` holds with the reads of the
    /// arrays. An array that no call reads names from holds only strings,
    /// unless a replacer can hold names that are not seen, as `hidden`
    /// tells, or a value that such code stores can, as `key` in
    /// `keys.push(key)`. Any array can then reach the replacer, as `keys`
    /// does through `const [a, b] = keys` for `JSON.stringify(c, [a, b])`,
    /// so the names of every array and of every call argument are kept.
    #[expect(clippy::too_many_arguments)]
    fn add_names<'a>(
        &self,
        ast: &Ast<'a>,
        semantic: &Semantic<'_>,
        name_reads: &IdSet<NodeId>,
        stored: &[(NodeId, Expr, bool)],
        mut hidden: bool,
        undeclared: &IdSet<NodeId>,
        occurrences: &mut Occurrences<'a>,
    ) {
        let name_read_counts: Vec<_> = self
            .arrays
            .iter()
            .map(|(_, reads, _)| {
                reads
                    .iter()
                    .filter(|&&read| name_reads.contains(read))
                    .count()
            })
            .collect();
        let indices: FxHashMap<_, _> = self
            .arrays
            .iter()
            .enumerate()
            .map(|(index, (array, _, _))| (array.node_id(), index))
            .collect();
        for &(read, value, spread) in stored {
            if hidden || name_read_counts[indices[&self.reads[&read].node_id()]] == 0 {
                continue;
            }
            if spread {
                for_each_name(ast, value, &self.reads, &mut |name, reads, _| {
                    hidden |= self.hides_names(ast, semantic, name, reads, undeclared);
                });
            } else {
                hidden |= self.hides_names(ast, semantic, value, &[], undeclared);
            }
        }
        // An array whose reads all read names is renamed with them, unless
        // code stores names in it, which it can do through such a read, as
        // `"b"` in `JSON.stringify(a, keys.fill("b"))`. The names are kept
        // then, as for other stores.
        let mut renamed: Vec<_> = self
            .arrays
            .iter()
            .zip(&name_read_counts)
            .map(|((_, reads, external), &count)| !external && count == reads.len())
            .collect();
        for &(read, _, _) in stored {
            renamed[indices[&self.reads[&read].node_id()]] = false;
        }
        let mut kept: Vec<_> = name_read_counts
            .iter()
            .zip(&renamed)
            .map(|(&count, &renamed)| !renamed && (count > 0 || hidden))
            .collect();
        // The values whose elements code stores in each array, as
        // `defaults` in `keys.push(...defaults)`.
        let mut spreads: FxHashMap<usize, Vec<Expr>> = FxHashMap::default();
        for &(read, value, spread) in stored {
            if spread {
                let index = indices[&self.reads[&read].node_id()];
                spreads.entry(index).or_default().push(value);
            }
        }
        let mut pending: Vec<_> = (0..kept.len()).filter(|&index| kept[index]).collect();
        // The arrays that a kept array spreads or copies, as `keys` in
        // `[...keys]` and in `[...keys.slice()]`, are kept too, and so are
        // those that code stores in it.
        while let Some(index) = pending.pop() {
            let mut keep = |source: Expr| {
                visit_names(ast, source, &self.reads, false, &mut |_, reads, _| {
                    if let Some(read) = reads.last() {
                        let spread = indices[&self.reads[read].node_id()];
                        if !kept[spread] {
                            kept[spread] = true;
                            pending.push(spread);
                        }
                    }
                });
            };
            keep(self.arrays[index].0);
            for &source in spreads.get(&index).into_iter().flatten() {
                keep(source);
            }
        }
        let empty = FxHashMap::default();
        for &(read, value, spread) in stored {
            if !kept[indices[&self.reads[&read].node_id()]] {
                continue;
            }
            if spread {
                for_each_name(ast, value, &empty, &mut |element, _, _| {
                    occurrences.strings(ast, element, true, 0);
                });
            } else {
                occurrences.strings(ast, value, true, 0);
            }
        }
        for (index, (array, _, _)) in self.arrays.iter().enumerate() {
            if !kept[index] && !renamed[index] {
                continue;
            }
            for_each_name(ast, *array, &empty, &mut |element, _, _| {
                if kept[index] {
                    occurrences.strings(ast, element, true, 0);
                } else {
                    occurrences.constant_names.push(element);
                }
            });
        }
        // The arguments of a call can reach a replacer as elements too, as
        // `"b"` does through the rest parameter `keys` of
        // `function pick(a, ...keys) { return JSON.stringify(a, keys); }`
        // in `pick(c, "b")`.
        if hidden {
            for index in 0..ast.node_count() {
                match ast.kind_data(NodeId::from_usize(index)) {
                    NodeKindData::ArrayExpression(array) => {
                        for id in array.elements(ast).iter() {
                            if let Some(element) = ast.get_node_in_sub_range(id)
                                && let ArgumentData::Expr(element) = ast.argument_data(element)
                            {
                                occurrences.strings(ast, element, true, 0);
                            }
                        }
                    }
                    NodeKindData::CallExpression(call) => {
                        for id in call.arguments(ast).iter() {
                            if let ArgumentData::Expr(argument) =
                                ast.argument_data(ast.get_node_in_sub_range(id))
                            {
                                occurrences.strings(ast, argument, true, 0);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Whether `value`, which `for_each_name` gives for a replacer or that
    /// code stores in one, can hold names that are not seen, as a variable
    /// that holds no constant array, as `columns` in
    /// `JSON.stringify(a, columns)` and `b` in `JSON.stringify(a, [b])`, a
    /// property, as in `[a.key]`, and the value of a call that is given no
    /// array, as `load()`. A variable that holds only a function or a class,
    /// as `replacer` in `function replacer(key, value) {}`, holds no names.
    /// `reads` holds the reads of constant arrays that lead to `value`, which
    /// ends with `value` when it is one.
    fn hides_names(
        &self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        value: Expr,
        reads: &[NodeId],
        undeclared: &IdSet<NodeId>,
    ) -> bool {
        match ast.expr_data(value) {
            ExprData::IdentifierReference(reference) => {
                reads.last() != Some(&reference.node_id())
                    && !(undeclared.contains(reference.node_id())
                        && ast.get_utf8(reference.name(ast)) == "undefined")
                    && !self.holds_function(semantic, reference.node_id())
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::UnaryExpression(_)
            | ExprData::BinaryExpression(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ObjectExpression(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::Function(_)
            | ExprData::Class(_) => false,
            _ => true,
        }
    }

    /// Whether `reference` reads a function or a class that is declared once
    /// and never assigned, as `replacer` in `function replacer() {}` and in
    /// `const replacer = () => {}`.
    fn holds_function(&self, semantic: &Semantic<'_>, reference: NodeId) -> bool {
        let Some(symbol) = semantic
            .reference_of(reference)
            .and_then(|id| semantic.reference(id).symbol)
        else {
            return false;
        };
        *self
            .holds_function
            .borrow_mut()
            .entry(symbol)
            .or_insert_with(|| {
                let flags =
                    SymbolFlags::FUNCTION | SymbolFlags::CLASS | SymbolFlags::EXPRESSION_NAME;
                (semantic.symbol(symbol).flags.intersects(flags)
                    || self.functions.contains(&symbol))
                    && semantic.declarations(symbol).len() == 1
                    && !semantic
                        .uses(symbol)
                        .iter()
                        .any(|&id| semantic.reference(id).flags.is_write())
            })
    }
}

/// The variables that only an array literal is assigned to, as `keys` in
/// `const keys = ["a"]`, also through another such variable, as `alias` in
/// `const alias = keys` and in `let alias; alias = keys`, whose reads read
/// the same array. A copy of the elements, as `keys.slice()`, holds the same
/// names, but the receiver of `slice` stays a read of `keys`, because a
/// replaced `Array.prototype.slice` can read the elements as strings. Another
/// copy, as `keys.concat(["b"])` and `Array.of("b")`, is an array of its own.
/// `write_counts` holds the number of writes of each variable, by symbol
/// index.
fn constant_arrays(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    write_counts: &[u32],
) -> ConstantArrays {
    // The reads of a variable, and whether external or dynamic code can also
    // observe it.
    let reads_of = |symbol: SymbolId| {
        let flags = semantic.symbol(symbol).flags;
        let external = flags.contains(SymbolFlags::EXPORTED)
            || semantic.scope(semantic.scope_of_symbol(symbol)).kind == ScopeKind::Global
            || dynamic.contains(semantic, symbol);
        let reads: Vec<_> = semantic
            .uses(symbol)
            .iter()
            .filter(|&&id| !semantic.reference(id).flags.is_write())
            .map(|&id| semantic.reference(id).node)
            .collect();
        (reads, external)
    };
    let writes = |symbol: SymbolId| write_counts[symbol.index()] as usize;
    let is_value = |value: Expr| match ast.expr_data(value) {
        ExprData::ArrayExpression(_) => true,
        ExprData::CallExpression(call) => copied_receiver(ast, call).is_some(),
        _ => copied_array(ast, value).is_some(),
    };
    let mut constants = ConstantArrays::default();
    // Variables that only the value of another variable is assigned to, as
    // `alias` in `const alias = keys`, with the read of that variable and
    // whether `slice` copies it.
    let mut copies = Vec::new();
    // Adds the variable `symbol`, whose only value is `value`.
    let mut add = |constants: &mut ConstantArrays, symbol: SymbolId, value: Expr| {
        if let Some((source, sliced)) = copied_array(ast, value) {
            copies.push((source, symbol, sliced));
            return;
        }
        let (reads, external) = reads_of(symbol);
        for &read in &reads {
            constants.reads.insert(read, value);
        }
        constants.arrays.push((value, reads, external));
    };
    // Variables declared without a value, those that a `for`-`in` or
    // `for`-`of` loop assigns, and the values that assignments whose value is
    // unused give them, as `keys` in `alias = keys;`.
    let mut uninitialized = FxHashSet::default();
    let mut loop_bindings = FxHashSet::default();
    let mut assigned = Vec::new();
    let kinds = [
        NodeKind::ExpressionStatement,
        NodeKind::VariableDeclarator,
        NodeKind::ForInStatement,
        NodeKind::ForOfStatement,
    ];
    for node in nodes_of(ast, kinds) {
        match ast.kind_data(node) {
            NodeKindData::ExpressionStatement(statement) => {
                if let ExprData::AssignmentExpression(assignment) =
                    ast.expr_data(skip_parentheses(ast, statement.expression(ast)))
                    && assignment.operator(ast) == AssignmentOperator::Assign
                    && is_value(assignment.right(ast))
                    && let AssignmentTargetData::SimpleAssignmentTarget(target) =
                        ast.assignment_target_data(assignment.left(ast))
                    && let SimpleAssignmentTargetData::IdentifierReference(reference) =
                        ast.simple_assignment_target_data(target)
                    && let Some(symbol) = semantic
                        .reference_of(reference.node_id())
                        .and_then(|id| semantic.reference(id).symbol)
                {
                    assigned.push((symbol, assignment.right(ast)));
                }
            }
            NodeKindData::VariableDeclarator(declarator) => {
                let BindingPatternData::BindingIdentifier(binding) =
                    ast.binding_pattern_data(declarator.id(ast))
                else {
                    continue;
                };
                let Some(symbol) = semantic.symbol_of(binding.node_id()) else {
                    continue;
                };
                if semantic.declarations(symbol).len() != 1 {
                    continue;
                }
                match declarator.init(ast) {
                    Some(init)
                        if is_value(init)
                            && writes(symbol) == 0
                            && !semantic.uses(symbol).is_empty() =>
                    {
                        add(&mut constants, symbol, init);
                    }
                    Some(init)
                        if matches!(
                            ast.expr_data(skip_parentheses(ast, init)),
                            ExprData::ArrowFunctionExpression(_)
                                | ExprData::Function(_)
                                | ExprData::Class(_)
                        ) =>
                    {
                        constants.functions.insert(symbol);
                    }
                    Some(_) => {}
                    None => {
                        uninitialized.insert(symbol);
                    }
                }
            }
            NodeKindData::ForInStatement(statement) => {
                loop_bindings.extend(loop_symbols(ast, semantic, statement.left(ast)));
            }
            NodeKindData::ForOfStatement(statement) => {
                loop_bindings.extend(loop_symbols(ast, semantic, statement.left(ast)));
            }
            _ => {}
        }
    }
    // A variable that is declared without a value and assigned once holds
    // only the assigned value, as `alias` in `let alias; alias = keys`.
    for (symbol, value) in assigned {
        if uninitialized.contains(&symbol)
            && !loop_bindings.contains(&symbol)
            && writes(symbol) == 1
        {
            add(&mut constants, symbol, value);
        }
    }
    if copies.is_empty() {
        return constants;
    }
    let indices: FxHashMap<_, _> = constants
        .arrays
        .iter()
        .enumerate()
        .map(|(index, (array, _, _))| (array.node_id(), index))
        .collect();
    // A copy of a copy reads the array too, so the copies are checked again
    // until no new one is found. The read that an alias copies does not read
    // the elements, so it is replaced with the reads of the alias, and the
    // reads that aliases copy are removed from the arrays after the loop. The
    // program may replace `Array.prototype.slice`, which then reads the
    // elements as strings, so the receiver of `slice` stays a read.
    loop {
        let count = copies.len();
        copies.retain(|&(source, symbol, sliced)| {
            let array = if sliced {
                constants.reads.get(&source).copied()
            } else {
                constants.reads.remove(&source)
            };
            let Some(array) = array else {
                return true;
            };
            let (mut reads, external) = reads_of(symbol);
            for &read in &reads {
                constants.reads.insert(read, array);
            }
            let (_, array_reads, array_external) = &mut constants.arrays[indices[&array.node_id()]];
            array_reads.append(&mut reads);
            *array_external |= external;
            false
        });
        if copies.len() == count {
            break;
        }
    }
    for (_, reads, _) in &mut constants.arrays {
        reads.retain(|read| constants.reads.contains_key(read));
    }
    constants
}

/// The read of the variable whose elements `value` holds, as `keys` in
/// `keys`, in `keys.slice()`, and in `keys.slice(1)`, whose elements are some
/// of those of `keys`, and whether `slice` copies them.
fn copied_array(ast: &Ast<'_>, value: Expr) -> Option<(NodeId, bool)> {
    let (value, sliced) = match ast.expr_data(value) {
        ExprData::CallExpression(call) => {
            let ExprData::MemberExpression(member) = ast.expr_data(call.callee(ast)) else {
                return None;
            };
            if static_name(ast, member.property(ast)) != Some("slice") {
                return None;
            }
            (member.object(ast), true)
        }
        _ => (value, false),
    };
    match ast.expr_data(value) {
        ExprData::IdentifierReference(reference) => Some((reference.node_id(), sliced)),
        _ => None,
    }
}

/// The variables that the head `left` of a `for`-`in` or `for`-`of` loop
/// declares, as `a` in `for (let a of b)`.
fn loop_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    left: ForStatementLeft,
) -> impl Iterator<Item = SymbolId> {
    let declarators = match ast.for_statement_left_data(left) {
        ForStatementLeftData::VariableDeclaration(declaration) => {
            Some(declaration.declarators(ast))
        }
        ForStatementLeftData::AssignmentTarget(_) => None,
    };
    declarators
        .into_iter()
        .flat_map(|declarators| declarators.iter())
        .filter_map(|id| {
            let BindingPatternData::BindingIdentifier(binding) =
                ast.binding_pattern_data(ast.get_node_in_sub_range(id).id(ast))
            else {
                return None;
            };
            semantic.symbol_of(binding.node_id())
        })
}

/// Whether `key` names a method such as `hasOwnProperty`, which a call such
/// as `a.hasOwnProperty("b")` can call in place of the method of
/// `Object.prototype`.
fn is_method_key(ast: &Ast<'_>, key: PropertyKey) -> bool {
    static_name(ast, key).is_some_and(is_property_name_method)
}

/// Whether `name` is a method of `Object.prototype` whose first argument
/// names a property of the receiver, as `hasOwnProperty` and
/// `__lookupGetter__` do.
fn is_property_name_method(name: &str) -> bool {
    matches!(
        name,
        "hasOwnProperty"
            | "propertyIsEnumerable"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
    )
}

/// The name of a property key written as a name or a string.
fn static_name<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<&'a str> {
    match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(property) => Some(ast.get_utf8(property.name(ast))),
        PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
            ExprData::StringLiteral(literal) => ast.get_wtf8(literal.value(ast)).as_str(),
            _ => None,
        },
    }
}

/// Keeps the names that a `with` statement can look up as properties of its
/// object, which are the names of the references and declarations in its
/// body, as `longProperty` in `with (obj) longProperty` and in
/// `with (obj) var longProperty = 1`.
fn keep_with_names<'a>(ast: &Ast<'a>, semantic: &Semantic<'_>, occurrences: &mut Occurrences<'a>) {
    let mut in_with = Vec::new();
    let mut with_bodies = Vec::new();
    // Scopes are created before their descendants, in id order.
    for entry in semantic.iter_scopes() {
        if entry.scope.kind == ScopeKind::With
            && let NodeKindData::WithStatement(with) = ast.kind_data(entry.scope.node)
        {
            with_bodies.push(with.body(ast));
        }
        let inside = entry.scope.kind == ScopeKind::With
            || entry
                .scope
                .parent
                .is_some_and(|parent| in_with.get(parent.index()).copied().unwrap_or(false));
        if inside {
            in_with.resize(entry.id.index() + 1, false);
            in_with[entry.id.index()] = true;
        }
    }
    if in_with.is_empty() {
        return;
    }
    let inside = |scope: ScopeId| in_with.get(scope.index()).copied().unwrap_or(false);
    for entry in semantic.iter_references() {
        if inside(entry.reference.scope) {
            occurrences.kept.insert(Cow::Borrowed(
                ast.get_utf8(semantic.reference_names()[entry.id]),
            ));
        }
    }
    // A `var` declaration binds its name in the enclosing function, but its
    // initializer assigns the name that the `with` looks up.
    struct WithBindings<'a, 'b> {
        ast: &'b Ast<'a>,
        kept: &'b mut FxHashSet<Cow<'a, str>>,
    }
    impl<'a> Visit<'a> for WithBindings<'a, '_> {
        const VISIT_TS_TYPES: bool = false;

        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        fn visit_binding_identifier(&mut self, binding: BindingIdentifier) {
            self.kept
                .insert(Cow::Borrowed(self.ast.get_utf8(binding.name(self.ast))));
        }
    }
    let mut collector = WithBindings {
        ast,
        kept: &mut occurrences.kept,
    };
    for body in with_bodies {
        body.visit_with(&mut collector);
    }
}

/// Adds to `external` the reads of the variables that a declarator, an
/// assignment, or a default value initializes or destructures from an
/// external chain, as `ns` in `const ns = await import("a")`, `app` in
/// `const { app } = require("electron")`, and `fs` in `fs = require("fs")` and
/// in `function f(fs = require("fs")) {}`, the parameter of the callback of
/// `import("a").then`, as `ns` in `import("a").then(ns => ns.b)`, the
/// variables that a `for-of`
/// statement assigns the elements of an external iterable to, the classes
/// that extend an external value, as `A` in `class A extends Base {}`, and
/// the `this` and `super` expressions of such a class and of the top level
/// of a script. An alias of an alias is external too, as
/// `io` in `const fs = require("fs"), io = fs.promises`, so the aliases are
/// found again until no new one is found. A property of a variable that
/// holds an external value is external too, as `holder.ns` in
/// `holder.ns = await import("a")`, in `const holder = { ns: await import("a") }`,
/// and in `holder = { ns: await import("a") }`. So is a property of the
/// instances of a class, as `this.ns` in a method that runs
/// `this.ns = await import("a")` and in a class with the field
/// `ns = require("a")`, a private field, as `this.#ns`, and a static field
/// that the name of the class reads, as `App.ns` in
/// `class App { static ns = require("a") }`. The instances that `new` makes
/// have such properties too, as `new App().ns`, `ns` in
/// `const { ns } = new App()`, and `app.ns` after `const app = new App()`,
/// and so do the classes that extend the class
/// through a class binding and their instances, as `this.ns` in a method of
/// `class Derived extends App {}`. So is a property that the methods of an
/// object literal store on `this`, as `this.ns` in
/// `{ load() { this.ns = require("a") }, read() { return this.ns.a } }`,
/// and a property that a constructor function or its prototype holds, as
/// `this.ns` in `function F() { this.ns = require("a") }`, which `new F().ns`
/// and `this.ns` in a function on `F.prototype` read. A copy of a variable
/// that holds such a property holds the same property, as `alias.ns` in
/// `const alias = holder` and after `alias = holder`, and a variable that is
/// assigned several values holds the properties of each value that is a
/// holder, as `active.ns` in `let active = holder; if (c) active = other`.
/// So do a copy of a property value, as `state.ns` in
/// `const state = holder.state` and in `const { state } = holder`, a property
/// value that copies a holder, as `wrapper.holder.ns` in
/// `const wrapper = { holder }`, and an object that spreads a holder, as
/// `copy.ns` in `const copy = { ...holder }`. A holder that a function gets
/// as an argument is not found, as `o.ns` in
/// `function f(o) { return o.ns.a } f(holder)`.
fn add_aliases(ast: &Ast<'_>, semantic: &Semantic<'_>, external: &mut IdSet<NodeId>) {
    let mut candidates = Vec::new();
    let mut add = |symbols: Vec<SymbolId>, init: Expr| {
        candidates.extend(symbols.into_iter().map(|symbol| (init, symbol)));
    };
    let ClassReceivers {
        classes,
        top_level,
        this_holders,
    } = class_receivers(ast, semantic);
    // The values stored as properties of variables and of classes, with the
    // holder and the property name, and the holders that hold the same
    // properties.
    let mut stores = Stores {
        ast,
        semantic,
        this_holders: &this_holders,
        stored: Vec::new(),
        paths: Paths::default(),
        copies: Vec::new(),
    };
    // The class that each class binding names, as `App` in `class App {}` and
    // in `const App = class {}`, whose static fields `App.ns` reads.
    let mut class_bindings = FxHashMap::default();
    // The variable that the `extends` expression of each class reads, as
    // `Base` in `class App extends Base {}`.
    let mut base_classes = FxHashMap::default();
    for index in 0..ast.node_count() {
        match ast.kind_data(NodeId::from_usize(index)) {
            NodeKindData::VariableDeclarator(declarator) => {
                if let Some(init) = declarator.init(ast) {
                    add(pattern_symbols(ast, semantic, declarator.id(ast)), init);
                    match ast.binding_pattern_data(declarator.id(ast)) {
                        BindingPatternData::BindingIdentifier(binding) => {
                            if let Some(symbol) = semantic.symbol_of(binding.node_id()) {
                                let holder = Holder::Variable(symbol);
                                stores.add_object_fields(init, holder);
                                if let Some(source) = stores.source(init) {
                                    stores.copies.push((holder, source));
                                }
                                if let ExprData::Class(class) =
                                    ast.expr_data(skip_parentheses(ast, init))
                                {
                                    class_bindings.insert(symbol, class.node_id());
                                }
                            }
                        }
                        BindingPatternData::ObjectPattern(pattern) => {
                            let init = skip_parentheses(ast, init);
                            let holder = Holder::Object(init.node_id());
                            stores.add_object_fields(init, holder);
                            let holder = match ast.expr_data(init) {
                                ExprData::ObjectExpression(_) => Some(holder),
                                _ => stores.source(init),
                            };
                            if let Some(holder) = holder {
                                stores.add_pattern_copies(pattern, holder);
                            }
                        }
                        _ => {}
                    }
                }
            }
            // A default value, as in `const [a = b] = c`.
            NodeKindData::AssignmentPattern(pattern) => {
                add(
                    pattern_symbols(ast, semantic, pattern.left(ast)),
                    pattern.right(ast),
                );
            }
            // The default value of a parameter, as in `function f(a = b) {}`.
            NodeKindData::FormalParameter(parameter) => {
                if let Some(init) = parameter.initializer(ast) {
                    add(parameter_symbols(ast, semantic, parameter), init);
                }
            }
            // The module namespace that the callback of `import("a").then`
            // gets, as `ns` in `import("a").then(ns => ns.b)`.
            NodeKindData::CallExpression(call) => {
                if let Some((parameter, import)) = import_callback_parameter(ast, call) {
                    add(parameter_symbols(ast, semantic, parameter), import);
                }
            }
            NodeKindData::AssignmentExpression(assignment) => {
                if matches!(
                    assignment.operator(ast),
                    AssignmentOperator::Assign
                        | AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::NullishAssign
                ) {
                    add(
                        target_symbols(ast, semantic, assignment.left(ast)),
                        assignment.right(ast),
                    );
                    if let AssignmentTargetData::SimpleAssignmentTarget(target) =
                        ast.assignment_target_data(assignment.left(ast))
                    {
                        match ast.simple_assignment_target_data(target) {
                            SimpleAssignmentTargetData::IdentifierReference(reference) => {
                                if let Some(id) = semantic.reference_of(reference.node_id())
                                    && let Some(symbol) = semantic.reference(id).symbol
                                {
                                    let holder = Holder::Variable(symbol);
                                    stores.add_object_fields(assignment.right(ast), holder);
                                    if assignment.operator(ast) == AssignmentOperator::Assign
                                        && let Some(source) = stores.source(assignment.right(ast))
                                    {
                                        stores.copies.push((holder, source));
                                    }
                                }
                            }
                            SimpleAssignmentTargetData::MemberExpression(member) => {
                                let property =
                                    held_property(ast, semantic, &this_holders, member, &mut |p| {
                                        Some(stores.paths.add(p))
                                    });
                                if let Some(property) = property {
                                    stores.add_property(assignment.right(ast), property);
                                }
                            }
                            _ => {}
                        }
                    }
                    if let AssignmentTargetData::ObjectAssignmentTarget(pattern) =
                        ast.assignment_target_data(assignment.left(ast))
                        && assignment.operator(ast) == AssignmentOperator::Assign
                        && let Some(holder) = stores.source(assignment.right(ast))
                    {
                        stores.add_pattern_copies(pattern, holder);
                    }
                }
            }
            // A class that extends an external value, whose instances and
            // subclasses have the properties of that value too, as `A` in
            // `class A extends Base {}`.
            NodeKindData::Class(class) => {
                let symbol = class
                    .id(ast)
                    .and_then(|id| semantic.symbol_of(id.node_id()));
                if let Some(symbol) = symbol {
                    class_bindings.insert(symbol, class.node_id());
                    if let Some(super_class) = class.super_class(ast) {
                        add(vec![symbol], super_class);
                    }
                }
                if let Some(super_class) = class.super_class(ast)
                    && let ExprData::IdentifierReference(base) =
                        ast.expr_data(skip_parentheses(ast, super_class))
                    && let Some(id) = semantic.reference_of(base.node_id())
                    && let Some(base) = semantic.reference(id).symbol
                {
                    base_classes.insert(class.node_id(), base);
                }
                for id in class.body(ast).body(ast).iter() {
                    if let ClassElementData::PropertyDefinition(property) =
                        ast.class_element_data(ast.get_node_in_sub_range(id))
                        && let Some(value) = property.value(ast)
                        && let Some(property) = class_field(ast, class.node_id(), property.key(ast))
                    {
                        stores.add_property(value, property);
                    }
                }
            }
            // An element of an external iterable, as `a` in
            // `for (const a of window.b)` and `for (a of window.b)`.
            NodeKindData::ForOfStatement(statement) => {
                match ast.for_statement_left_data(statement.left(ast)) {
                    ForStatementLeftData::VariableDeclaration(declaration) => {
                        for id in declaration.declarators(ast).iter() {
                            let pattern = ast.get_node_in_sub_range(id).id(ast);
                            add(
                                pattern_symbols(ast, semantic, pattern),
                                statement.right(ast),
                            );
                        }
                    }
                    ForStatementLeftData::AssignmentTarget(target) => {
                        add(target_symbols(ast, semantic, target), statement.right(ast));
                    }
                }
            }
            _ => {}
        }
    }
    // A copy of a holder holds the properties of the holder, as `alias` in
    // `const alias = holder` and `state` in `const state = holder.state`, and
    // a class binding holds the static fields of its class. A class inherits
    // the public properties of its base class, and its instances those of the
    // instances of the base class, as `this.ns` in a method of
    // `class App extends Base {}` reads `ns` that the constructor of `Base`
    // stores, so a class shares the holder of a base class that a class
    // binding names. The holders that hold the same properties form a group.
    let mut groups = Groups::default();
    for (holder, source) in stores.copies.drain(..) {
        groups.union(holder, source);
    }
    for (&symbol, &class) in &class_bindings {
        groups.union(Holder::Variable(symbol), Holder::Class(class));
    }
    // The prototype of a constructor holds the properties of its instances,
    // as `read` in `F.prototype = { read() {} }`, which `new F().read` reads.
    for (id, &(holder, name)) in stores.paths.list.iter().enumerate() {
        if name == "prototype" {
            groups.union(Holder::Property(id), holder);
        }
    }
    let class_groups: FxHashSet<_> = class_bindings
        .values()
        .map(|&class| groups.find(Holder::Class(class)))
        .collect();
    for (&class, &base) in &base_classes {
        if class_groups.contains(&groups.find(Holder::Variable(base))) {
            groups.union(Holder::Class(class), Holder::Variable(base));
        }
    }
    // A property of holders in one group is the same property, as
    // `alias.state` and `holder.state` for `const alias = holder`, so their
    // values form one group too, which can join the groups of other
    // properties. `properties` gives the property of each group and name.
    let properties = loop {
        let mut properties = FxHashMap::<(Holder, &str), Holder>::default();
        let mut joined = false;
        for (id, &(holder, name)) in stores.paths.list.iter().enumerate() {
            let property = Holder::Property(id);
            match properties.entry((groups.find(holder), name)) {
                Entry::Occupied(entry) => joined |= groups.union(property, *entry.get()),
                Entry::Vacant(entry) => {
                    entry.insert(property);
                }
            }
        }
        if !joined {
            break properties;
        }
    };
    groups.flatten();
    let holder_of = |holder: Holder| groups.find_flat(holder);
    // What becomes external when the value of an item is: the reads of a
    // variable, the `this` and `super` expressions of a class, or the reads
    // of a stored property.
    enum Effect<'a> {
        Alias(SymbolId),
        Receivers(Vec<NodeId>),
        Property((Holder, &'a str)),
    }
    // The reads of each stored property, as `holder.ns` and `ns` in
    // `const { ns } = holder`, which one scan finds when a stored property
    // first becomes external.
    let mut property_reads = FxHashMap::<_, Vec<NodeId>>::default();
    let mut indexed = false;
    let stored = stores.stored.into_iter().map(|(value, (holder, name))| {
        let property = (holder_of(holder), name);
        property_reads.insert(property, Vec::new());
        (value, Effect::Property(property))
    });
    let mut items: Vec<_> = candidates
        .into_iter()
        .map(|(init, symbol)| (init, Effect::Alias(symbol)))
        .chain(
            classes
                .into_iter()
                .map(|(super_class, nodes)| (super_class, Effect::Receivers(nodes))),
        )
        .chain(stored)
        .map(|(value, effect)| (value, Some(effect)))
        .collect();
    // Outside a module, the top-level `this` is the global object or, in
    // CommonJS, `module.exports`.
    if ast.source_type() != SourceType::Module {
        for node in top_level {
            external.insert(node);
        }
    }
    // The items that wait for each read to become external, as the store in
    // `const b = { ns: a.ns }` waits for `a.ns`. An item is checked again only
    // when a read that its value depends on becomes external, so a chain of
    // stores, as in `const c = { ns: b.ns }`, takes one check per store.
    let mut waiting = FxHashMap::<NodeId, Vec<usize>>::default();
    let mut queue: Vec<usize> = (0..items.len()).rev().collect();
    let mut reads = Vec::new();
    let mut added = Vec::new();
    while let Some(index) = queue.pop() {
        let (value, effect) = &mut items[index];
        reads.clear();
        // A new alias can make a chain external that was not, so the answers
        // are not memoized.
        let Some(effect) = effect.take_if(|_| {
            let mut external = |node| {
                reads.push(node);
                external.contains(node)
            };
            external_root(ast, *value, &mut external, &mut [])
        }) else {
            for &node in &reads {
                waiting.entry(node).or_default().push(index);
            }
            continue;
        };
        match effect {
            Effect::Alias(symbol) => added.extend(
                semantic
                    .uses(symbol)
                    .iter()
                    .map(|&id| semantic.reference(id).node),
            ),
            Effect::Receivers(nodes) => added.extend(nodes),
            Effect::Property(property) => {
                if !indexed {
                    indexed = true;
                    for index in 0..ast.node_count() {
                        // A pattern reads the properties of its value, as
                        // `ns` in `const { ns: { a } } = holder` and in
                        // `({ ns } = holder)`. Its key and the reads of the
                        // variables that it binds or assigns read the stored
                        // property.
                        let (pattern, init) = match ast.kind_data(NodeId::from_usize(index)) {
                            NodeKindData::MemberExpression(member) => {
                                let property = held_property(
                                    ast,
                                    semantic,
                                    &this_holders,
                                    member,
                                    &mut |(holder, name)| {
                                        properties.get(&(holder_of(holder), name)).copied()
                                    },
                                );
                                if let Some((holder, name)) = property
                                    && let Some(reads) =
                                        property_reads.get_mut(&(holder_of(holder), name))
                                {
                                    reads.push(member.node_id());
                                }
                                continue;
                            }
                            NodeKindData::VariableDeclarator(declarator) => {
                                let (BindingPatternData::ObjectPattern(pattern), Some(init)) = (
                                    ast.binding_pattern_data(declarator.id(ast)),
                                    declarator.init(ast),
                                ) else {
                                    continue;
                                };
                                (pattern, init)
                            }
                            NodeKindData::AssignmentExpression(assignment)
                                if assignment.operator(ast) == AssignmentOperator::Assign =>
                            {
                                let AssignmentTargetData::ObjectAssignmentTarget(pattern) =
                                    ast.assignment_target_data(assignment.left(ast))
                                else {
                                    continue;
                                };
                                (pattern, assignment.right(ast))
                            }
                            _ => continue,
                        };
                        let holder = destructured_holder(
                            ast,
                            semantic,
                            &this_holders,
                            init,
                            &mut |(holder, name)| {
                                properties.get(&(holder_of(holder), name)).copied()
                            },
                        );
                        let Some(holder) = holder else {
                            continue;
                        };
                        // A nested pattern reads the properties of a property
                        // value, as `ns` in `const { state: { ns } } = holder`.
                        let mut patterns = vec![(pattern, holder)];
                        while let Some((pattern, holder)) = patterns.pop() {
                            let holder = holder_of(holder);
                            for id in pattern.properties(ast).iter() {
                                let property = ast.get_node_in_sub_range(id);
                                let Some(name) = static_name(ast, property.key(ast)) else {
                                    continue;
                                };
                                if let BindingPatternData::ObjectPattern(nested) =
                                    ast.binding_pattern_data(property.value(ast))
                                    && let Some(&holder) = properties.get(&(holder, name))
                                {
                                    patterns.push((nested, holder));
                                }
                                if let Some(reads) = property_reads.get_mut(&(holder, name)) {
                                    reads.push(property.node_id());
                                    for symbol in
                                        pattern_symbols(ast, semantic, property.value(ast))
                                    {
                                        reads.extend(
                                            semantic
                                                .uses(symbol)
                                                .iter()
                                                .map(|&id| semantic.reference(id).node),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                added.extend(property_reads.remove(&property).into_iter().flatten());
            }
        }
        for node in added.drain(..) {
            if external.insert(node)
                && let Some(indices) = waiting.remove(&node)
            {
                queue.extend(indices);
            }
        }
    }
}

/// What holds a stored property: a variable, or a class and its instances.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Holder {
    Variable(SymbolId),
    /// The class node, which `this` reads in the class body and which the
    /// name of the class reads.
    Class(NodeId),
    /// The class node for the private names of the class and its instances,
    /// as `#ns` in `this.#ns`, which are apart from the public names.
    Private(NodeId),
    /// An object literal that a pattern destructures, as in
    /// `const { ns } = { ns: await import("a") }`, or that its methods read
    /// as `this`.
    Object(NodeId),
    /// The value of a property, as `holder.state` in `holder.state.ns`, by
    /// its index in [`Paths`].
    Property(usize),
}

/// The properties whose values hold stored properties, as `state` in
/// `const holder = { state: { ns: await import("a") } }` and in
/// `holder.state.ns = await import("a")`.
#[derive(Default)]
struct Paths<'a> {
    list: Vec<(Holder, &'a str)>,
    ids: FxHashMap<(Holder, &'a str), usize>,
}

impl<'a> Paths<'a> {
    /// The index of `property`, which is added when it is new.
    fn id(&mut self, property: (Holder, &'a str)) -> usize {
        *self.ids.entry(property).or_insert_with(|| {
            self.list.push(property);
            self.list.len() - 1
        })
    }

    /// The holder that the value of `property` is, which is added when it is
    /// new.
    fn add(&mut self, property: (Holder, &'a str)) -> Holder {
        Holder::Property(self.id(property))
    }
}

/// The holder whose properties a pattern that destructures `init` reads, as
/// `holder` in `const { ns } = holder`, the constructor in
/// `const { ns } = new App()`, whose instance has the properties of `App`,
/// and the value of a property, as `holder.state` in
/// `const { ns } = holder.state`, which `nested` gives for the holder and the
/// name of the property.
fn destructured_holder<'a>(
    ast: &Ast<'a>,
    semantic: &Semantic<'_>,
    this_holders: &FxHashMap<NodeId, Holder>,
    init: Expr,
    nested: &mut impl FnMut((Holder, &'a str)) -> Option<Holder>,
) -> Option<Holder> {
    let init = skip_parentheses(ast, init);
    if let ExprData::MemberExpression(member) = ast.expr_data(init) {
        let property = held_property(ast, semantic, this_holders, member, nested)?;
        return nested(property);
    }
    let object = match ast.expr_data(init) {
        ExprData::NewExpression(new) => new.callee(ast),
        _ => init,
    };
    match ast.expr_data(object) {
        ExprData::IdentifierReference(reference) => Some(Holder::Variable(
            semantic
                .reference(semantic.reference_of(reference.node_id())?)
                .symbol?,
        )),
        ExprData::ObjectExpression(_) => Some(Holder::Object(init.node_id())),
        _ => None,
    }
}

/// The values that are stored as properties, and the holders that hold the
/// same properties, which [`add_aliases`] finds.
struct Stores<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'b>,
    this_holders: &'b FxHashMap<NodeId, Holder>,
    /// The values stored as properties, with the holder and the property
    /// name.
    stored: Vec<(Expr, (Holder, &'a str))>,
    paths: Paths<'a>,
    /// The holders that hold the same properties, as `alias` and `holder` in
    /// `const alias = holder`.
    copies: Vec<(Holder, Holder)>,
}

impl<'a> Stores<'a, '_> {
    /// Adds the fields of `init` when it is an object literal, as `ns` in
    /// `{ ns: await import("a") }`, as properties of `holder`, and those of
    /// each object literal that a conditional or logical expression can
    /// evaluate to, as in `c ? { ns: null } : { ns: require("a") }` and
    /// `c || { ns: require("a") }`. An object that spreads a holder holds its
    /// properties, as `{ ...holder }` does.
    fn add_object_fields(&mut self, init: Expr, holder: Holder) {
        let ast = self.ast;
        for_each_arm(ast, init, &mut |arm| {
            let ExprData::ObjectExpression(object) = ast.expr_data(arm) else {
                return;
            };
            let mut methods = false;
            for id in object.properties(ast).iter() {
                match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                    ObjectPropertyKindData::ObjectProperty(property) => {
                        methods |=
                            matches!(ast.expr_data(property.value(ast)), ExprData::Function(_));
                        if let Some(name) = static_name(ast, property.key(ast)) {
                            self.add_property(property.value(ast), (holder, name));
                        }
                    }
                    ObjectPropertyKindData::SpreadElement(spread) => {
                        if let Some(source) = self.source(spread.argument(ast)) {
                            self.copies.push((holder, source));
                        }
                    }
                }
            }
            // The methods read `holder` as `this`, as in
            // `const service = { load() { this.ns = await import("a") } }`.
            if methods {
                self.copies.push((Holder::Object(object.node_id()), holder));
            }
        });
    }

    /// Adds `value` as the value of `property`, and the fields of `value`
    /// when it is an object literal or may be one, as `ns` in
    /// `{ state: { ns: await import("a") } }` for `state`, as properties of
    /// that value. A value that copies a holder holds its properties, as
    /// `holder` in `{ holder }`.
    fn add_property(&mut self, value: Expr, property: (Holder, &'a str)) {
        self.stored.push((value, property));
        let ast = self.ast;
        let mut object = false;
        for_each_arm(ast, value, &mut |arm| {
            object |= matches!(ast.expr_data(arm), ExprData::ObjectExpression(_));
        });
        if object {
            let holder = self.paths.add(property);
            self.add_object_fields(value, holder);
        } else if let Some(source) = self.source(value) {
            let holder = self.paths.add(property);
            self.copies.push((holder, source));
        }
    }

    /// Adds the variables that `pattern` binds or assigns to properties of
    /// `holder` as copies of the property values, as `state` in
    /// `const { state } = holder` and in `const { a: { state } } = holder`.
    fn add_pattern_copies(&mut self, pattern: ObjectPattern, holder: Holder) {
        let (ast, semantic) = (self.ast, self.semantic);
        for id in pattern.properties(ast).iter() {
            let property = ast.get_node_in_sub_range(id);
            let Some(name) = static_name(ast, property.key(ast)) else {
                continue;
            };
            let symbol = match ast.binding_pattern_data(property.value(ast)) {
                BindingPatternData::BindingIdentifier(binding) => {
                    semantic.symbol_of(binding.node_id())
                }
                BindingPatternData::SimpleAssignmentTarget(target) => {
                    match ast.simple_assignment_target_data(target) {
                        SimpleAssignmentTargetData::IdentifierReference(reference) => semantic
                            .reference_of(reference.node_id())
                            .and_then(|id| semantic.reference(id).symbol),
                        _ => None,
                    }
                }
                BindingPatternData::ObjectPattern(nested) => {
                    let value = self.paths.add((holder, name));
                    self.add_pattern_copies(nested, value);
                    continue;
                }
                _ => None,
            };
            if let Some(symbol) = symbol {
                let value = self.paths.add((holder, name));
                self.copies.push((Holder::Variable(symbol), value));
            }
        }
    }

    /// The holder whose properties `value` has when it copies a holder: a
    /// variable, as `holder` in `const alias = holder`, the constructor that
    /// makes an instance, as `App` in `new App()`, or a property value, as
    /// `holder.state` in `const state = holder.state`.
    fn source(&mut self, value: Expr) -> Option<Holder> {
        let (ast, semantic) = (self.ast, self.semantic);
        let value = match ast.expr_data(skip_parentheses(ast, value)) {
            ExprData::NewExpression(new) => new.callee(ast),
            ExprData::MemberExpression(member) => {
                let property =
                    held_property(ast, semantic, self.this_holders, member, &mut |property| {
                        Some(self.paths.add(property))
                    })?;
                return Some(self.paths.add(property));
            }
            _ => value,
        };
        let ExprData::IdentifierReference(source) = ast.expr_data(skip_parentheses(ast, value))
        else {
            return None;
        };
        Some(Holder::Variable(
            semantic
                .reference(semantic.reference_of(source.node_id())?)
                .symbol?,
        ))
    }
}

/// The groups of holders that hold the same properties, as a union-find
/// forest.
#[derive(Default)]
struct Groups {
    parents: FxHashMap<Holder, Holder>,
}

impl Groups {
    /// The holder that stands for the group of `holder`.
    fn find(&mut self, holder: Holder) -> Holder {
        let mut root = holder;
        while let Some(&parent) = self.parents.get(&root) {
            root = parent;
        }
        let mut node = holder;
        while node != root {
            node = self.parents.insert(node, root).unwrap_or(root);
        }
        root
    }

    /// Joins the groups of `a` and `b`, and returns whether they were apart.
    fn union(&mut self, a: Holder, b: Holder) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        a != b && self.parents.insert(a, b).is_none()
    }

    /// Links each holder to the holder that stands for its group, so that
    /// [`Self::find_flat`] finds it.
    fn flatten(&mut self) {
        let holders: Vec<_> = self.parents.keys().copied().collect();
        for holder in holders {
            self.find(holder);
        }
    }

    /// The holder that stands for the group of `holder` after
    /// [`Self::flatten`].
    fn find_flat(&self, holder: Holder) -> Holder {
        self.parents.get(&holder).copied().unwrap_or(holder)
    }
}

/// The holder and the property name of `member`, as `holder` and `ns` in
/// `holder.ns`, the constructor and `ns` in `new App().ns`, whose instance has
/// the properties of `App`, the class and `ns` in `this.ns` and `this.#ns`
/// in a class body, and the object literal and `ns` in `this.ns` in its
/// methods. `this_holders` maps each such `this` to the class or the object
/// literal. A private name is a field of the class that declares it, whatever
/// the object is, as `#ns` in `App.#ns` and `other.#ns`, and `this_holders`
/// maps it to that class. The holder of a property of a property value, as
/// `holder.state` in `holder.state.ns`, is what `nested` gives for the holder
/// and the name of the outer property.
fn held_property<'a>(
    ast: &Ast<'a>,
    semantic: &Semantic<'_>,
    this_holders: &FxHashMap<NodeId, Holder>,
    member: MemberExpression,
    nested: &mut impl FnMut((Holder, &'a str)) -> Option<Holder>,
) -> Option<(Holder, &'a str)> {
    if let Some((node, name)) = private_name(ast, member.property(ast)) {
        return Some((*this_holders.get(&node)?, name));
    }
    if let ExprData::MemberExpression(object) = ast.expr_data(member.object(ast)) {
        let property = held_property(ast, semantic, this_holders, object, nested)?;
        let holder = nested(property)?;
        return Some((holder, static_name(ast, member.property(ast))?));
    }
    let object = match ast.expr_data(member.object(ast)) {
        ExprData::NewExpression(new) => new.callee(ast),
        _ => member.object(ast),
    };
    let holder = match ast.expr_data(object) {
        ExprData::IdentifierReference(reference) => Holder::Variable(
            semantic
                .reference(semantic.reference_of(reference.node_id())?)
                .symbol?,
        ),
        ExprData::ThisExpression(this) => match *this_holders.get(&this.node_id())? {
            Holder::Class(class) => return class_field(ast, class, member.property(ast)),
            holder => holder,
        },
        _ => return None,
    };
    Some((holder, static_name(ast, member.property(ast))?))
}

/// The holder and the name of the field `key` of `class` and its instances,
/// with a private name, as `#ns`, apart from a public name, as `ns`.
fn class_field<'a>(ast: &Ast<'a>, class: NodeId, key: PropertyKey) -> Option<(Holder, &'a str)> {
    if let Some((_, name)) = private_name(ast, key) {
        return Some((Holder::Private(class), name));
    }
    Some((Holder::Class(class), static_name(ast, key)?))
}

/// The node and the name of `key` when it is a private name, as `#ns`.
fn private_name<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<(NodeId, &'a str)> {
    match ast.property_key_data(key) {
        PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
            ExprData::PrivateIdentifier(identifier) => {
                Some((expr.node_id(), ast.get_utf8(identifier.name(ast))))
            }
            _ => None,
        },
        PropertyKeyData::IdentifierName(_) => None,
    }
}

/// The receivers that [`class_receivers`] finds.
struct ClassReceivers {
    /// The `extends` expression of each class with the `this` and `super`
    /// expressions that read the class or its instances.
    classes: Vec<(Expr, Vec<NodeId>)>,
    /// The `this` expressions at the top level.
    top_level: Vec<NodeId>,
    /// What each `this` reads that reads a class or its instances, in a
    /// class with or without a base class, an object literal, in its
    /// methods, or the instances of a constructor function, and the private
    /// fields of the class that each private name in a member expression
    /// reads, as `#ns` in `other.#ns`.
    this_holders: FxHashMap<NodeId, Holder>,
}

/// The `this` and `super` expressions that read a class or its instances,
/// as in a method, a field initializer, or a static block of the class,
/// grouped with the `extends` expression of their class, and the `this`
/// expressions at the top level. An external base class gives the instances
/// and the class its own properties, as `super.a()` and `this.a()` call
/// `a` of `Base` in `class extends Base`. The `extends` expression and the
/// computed keys of a class read the `this` around the class. A private name
/// reads the innermost class around it that declares the name. The `this` of
/// a function declaration and of a function that is stored on its prototype
/// reads the instances that `new` makes of the function, as in
/// `function F() { this.ns = require("a") }` and
/// `F.prototype.read = function () { return this.ns.a }`, which the holder of
/// the binding of the function stands for, as for `new F().ns`.
fn class_receivers(ast: &Ast<'_>, semantic: &Semantic<'_>) -> ClassReceivers {
    /// What `this` reads in a context.
    #[derive(Clone, Copy)]
    enum Receiver {
        TopLevel,
        /// The class with this node or its instances, with the index of the
        /// class in `classes` when it has a base class.
        Class(NodeId, Option<usize>),
        /// The object literal with this node, in its methods.
        Object(NodeId),
        /// The instances of the constructor function with this binding.
        Function(SymbolId),
        Other,
    }
    struct Collector<'a, 'b> {
        ast: &'b Ast<'a>,
        semantic: &'b Semantic<'b>,
        stack: Vec<Receiver>,
        /// The classes around the visited node, innermost last, with the
        /// private names that each declares.
        private_scopes: Vec<(NodeId, Vec<&'a str>)>,
        classes: Vec<(Expr, Vec<NodeId>)>,
        top_level: Vec<NodeId>,
        this_holders: FxHashMap<NodeId, Holder>,
    }
    impl Collector<'_, '_> {
        fn record(&mut self, node: NodeId, this: bool) {
            match self.stack.last().copied().unwrap_or(Receiver::TopLevel) {
                Receiver::Class(class, derived) => {
                    if this {
                        self.this_holders.insert(node, Holder::Class(class));
                    }
                    if let Some(index) = derived {
                        self.classes[index].1.push(node);
                    }
                }
                Receiver::Object(object) => {
                    if this {
                        self.this_holders.insert(node, Holder::Object(object));
                    }
                }
                Receiver::Function(symbol) => {
                    if this {
                        self.this_holders.insert(node, Holder::Variable(symbol));
                    }
                }
                Receiver::Other => {}
                Receiver::TopLevel => self.top_level.push(node),
            }
        }
    }
    impl<'a> Visit<'a> for Collector<'a, '_> {
        const VISIT_TS_TYPES: bool = false;

        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        fn visit_this_expression(&mut self, node: ThisExpression) {
            self.record(node.node_id(), true);
        }

        fn visit_super(&mut self, node: Super) {
            self.record(node.node_id(), false);
        }

        fn visit_member_expression(&mut self, node: MemberExpression) {
            if let Some((key, name)) = private_name(self.ast, node.property(self.ast))
                && let Some(&(class, _)) = self
                    .private_scopes
                    .iter()
                    .rev()
                    .find(|(_, names)| names.contains(&name))
            {
                self.this_holders.insert(key, Holder::Private(class));
            }
            node.visit_children_with(self);
        }

        fn visit_function(&mut self, node: Function) {
            let ast = self.ast;
            let receiver = match node.id(ast) {
                Some(id) if node.function_type(ast) == FunctionType::FunctionDeclaration => self
                    .semantic
                    .symbol_of(id.node_id())
                    .map_or(Receiver::Other, Receiver::Function),
                _ => Receiver::Other,
            };
            self.stack.push(receiver);
            node.visit_children_with(self);
            self.stack.pop();
        }

        // A function that is stored on the prototype of a constructor, as in
        // `F.prototype.read = function () {}`.
        fn visit_assignment_expression(&mut self, node: AssignmentExpression) {
            let ast = self.ast;
            let semantic = self.semantic;
            if let ExprData::Function(function) =
                ast.expr_data(skip_parentheses(ast, node.right(ast)))
                && let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(node.left(ast))
                && let SimpleAssignmentTargetData::MemberExpression(member) =
                    ast.simple_assignment_target_data(target)
                && let ExprData::MemberExpression(prototype) = ast.expr_data(member.object(ast))
                && static_name(ast, prototype.property(ast)) == Some("prototype")
                && let ExprData::IdentifierReference(constructor) =
                    ast.expr_data(prototype.object(ast))
                && let Some(symbol) = semantic
                    .reference_of(constructor.node_id())
                    .and_then(|id| semantic.reference(id).symbol)
            {
                node.left(ast).visit_with(self);
                self.stack.push(Receiver::Function(symbol));
                function.visit_children_with(self);
                self.stack.pop();
            } else {
                node.visit_children_with(self);
            }
        }

        fn visit_object_expression(&mut self, node: ObjectExpression) {
            let ast = self.ast;
            for id in node.properties(ast).iter() {
                let ObjectPropertyKindData::ObjectProperty(property) =
                    ast.object_property_kind_data(ast.get_node_in_sub_range(id))
                else {
                    ast.get_node_in_sub_range(id).visit_with(self);
                    continue;
                };
                if property.computed(ast) {
                    property.key(ast).visit_with(self);
                }
                if let ExprData::Function(function) = ast.expr_data(property.value(ast)) {
                    self.stack.push(Receiver::Object(node.node_id()));
                    function.visit_children_with(self);
                    self.stack.pop();
                } else {
                    property.value(ast).visit_with(self);
                }
            }
        }

        fn visit_class(&mut self, node: Class) {
            let ast = self.ast;
            for id in node.decorators(ast).iter() {
                ast.get_node_in_sub_range(id).visit_with(self);
            }
            let derived = node.super_class(ast).map(|super_class| {
                super_class.visit_with(self);
                self.classes.push((super_class, Vec::new()));
                self.classes.len() - 1
            });
            let receiver = Receiver::Class(node.node_id(), derived);
            let private_names = node
                .body(ast)
                .body(ast)
                .iter()
                .filter_map(|id| {
                    let key = match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                        ClassElementData::MethodDefinition(method) => method.key(ast),
                        ClassElementData::PropertyDefinition(property) => property.key(ast),
                        _ => return None,
                    };
                    Some(private_name(ast, key)?.1)
                })
                .collect();
            self.private_scopes.push((node.node_id(), private_names));
            for id in node.body(ast).body(ast).iter() {
                match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                    ClassElementData::MethodDefinition(method) => {
                        for decorator in method.decorators(ast).iter() {
                            ast.get_node_in_sub_range(decorator).visit_with(self);
                        }
                        if method.computed(ast) {
                            method.key(ast).visit_with(self);
                        }
                        self.stack.push(receiver);
                        method.value(ast).visit_children_with(self);
                        self.stack.pop();
                    }
                    ClassElementData::PropertyDefinition(property) => {
                        for decorator in property.decorators(ast).iter() {
                            ast.get_node_in_sub_range(decorator).visit_with(self);
                        }
                        if property.computed(ast) {
                            property.key(ast).visit_with(self);
                        }
                        if let Some(value) = property.value(ast) {
                            self.stack.push(receiver);
                            value.visit_with(self);
                            self.stack.pop();
                        }
                    }
                    ClassElementData::StaticBlock(block) => {
                        self.stack.push(receiver);
                        block.visit_children_with(self);
                        self.stack.pop();
                    }
                    ClassElementData::TsMethodDefinition(_)
                    | ClassElementData::TsIndexSignature(_) => {}
                }
            }
            self.private_scopes.pop();
        }
    }
    let mut collector = Collector {
        ast,
        semantic,
        stack: Vec::new(),
        private_scopes: Vec::new(),
        classes: Vec::new(),
        top_level: Vec::new(),
        this_holders: FxHashMap::default(),
    };
    ast.root_program().visit_with(&mut collector);
    collector.classes.retain(|(_, nodes)| !nodes.is_empty());
    ClassReceivers {
        classes: collector.classes,
        top_level: collector.top_level,
        this_holders: collector.this_holders,
    }
}

/// The first parameter of the callback of `import("a").then(callback)`, which
/// gets the module namespace, as `ns` in `import("a").then(ns => ns.b)`, with
/// the `import()` expression.
fn import_callback_parameter(
    ast: &Ast<'_>,
    call: CallExpression,
) -> Option<(FormalParameter, Expr)> {
    let ExprData::MemberExpression(member) = ast.expr_data(call.callee(ast)) else {
        return None;
    };
    let import = skip_parentheses(ast, member.object(ast));
    if static_name(ast, member.property(ast)) != Some("then")
        || !matches!(ast.expr_data(import), ExprData::ImportExpression(_))
    {
        return None;
    }
    let ArgumentData::Expr(callback) =
        ast.argument_data(ast.get_node_in_sub_range(call.arguments(ast).iter().next()?))
    else {
        return None;
    };
    let parameters = match ast.expr_data(callback) {
        ExprData::ArrowFunctionExpression(arrow) => arrow.params(ast),
        ExprData::Function(function) => function.params(ast),
        _ => return None,
    };
    match ast
        .formal_parameter_item_data(ast.get_node_in_sub_range(parameters.items(ast).iter().next()?))
    {
        FormalParameterItemData::FormalParameter(parameter) => Some((parameter, import)),
        FormalParameterItemData::TsParameterProperty(_) => None,
    }
}

/// The variables that the parameter `parameter` binds.
fn parameter_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    parameter: FormalParameter,
) -> Vec<SymbolId> {
    let mut symbols = Vec::new();
    match ast.formal_parameter_pattern_data(parameter.pattern(ast)) {
        FormalParameterPatternData::BindingIdentifier(binding) => {
            symbols.extend(semantic.symbol_of(binding.node_id()));
        }
        FormalParameterPatternData::ArrayPattern(pattern) => {
            add_array_pattern_symbols(ast, semantic, pattern, &mut symbols);
        }
        FormalParameterPatternData::ObjectPattern(pattern) => {
            add_object_pattern_symbols(ast, semantic, pattern, &mut symbols);
        }
    }
    symbols
}

/// The variables that `pattern` binds or assigns.
fn pattern_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    pattern: BindingPattern,
) -> Vec<SymbolId> {
    let mut symbols = Vec::new();
    add_pattern_symbols(ast, semantic, pattern, &mut symbols);
    symbols
}

/// The variables that the assignment target `target` assigns, as `a` in
/// `a = b` and in `[a] = b`.
fn target_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    target: AssignmentTarget,
) -> Vec<SymbolId> {
    let mut symbols = Vec::new();
    match ast.assignment_target_data(target) {
        AssignmentTargetData::SimpleAssignmentTarget(target) => {
            add_target_symbol(ast, semantic, target, &mut symbols);
        }
        AssignmentTargetData::ObjectAssignmentTarget(pattern) => {
            add_object_pattern_symbols(ast, semantic, pattern, &mut symbols);
        }
        AssignmentTargetData::ArrayAssignmentTarget(pattern) => {
            add_array_pattern_symbols(ast, semantic, pattern, &mut symbols);
        }
    }
    symbols
}

fn add_pattern_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    pattern: BindingPattern,
    symbols: &mut Vec<SymbolId>,
) {
    match ast.binding_pattern_data(pattern) {
        BindingPatternData::BindingIdentifier(binding) => {
            symbols.extend(semantic.symbol_of(binding.node_id()));
        }
        BindingPatternData::SimpleAssignmentTarget(target) => {
            add_target_symbol(ast, semantic, target, symbols);
        }
        BindingPatternData::AssignmentPattern(pattern) => {
            add_pattern_symbols(ast, semantic, pattern.left(ast), symbols);
        }
        BindingPatternData::BindingRestElement(rest) => {
            add_pattern_symbols(ast, semantic, rest.argument(ast), symbols);
        }
        BindingPatternData::ArrayPattern(pattern) => {
            add_array_pattern_symbols(ast, semantic, pattern, symbols);
        }
        BindingPatternData::ObjectPattern(pattern) => {
            add_object_pattern_symbols(ast, semantic, pattern, symbols);
        }
    }
}

fn add_array_pattern_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    pattern: ArrayPattern,
    symbols: &mut Vec<SymbolId>,
) {
    for id in pattern.elements(ast).iter() {
        if let Some(element) = ast.get_node_in_sub_range(id) {
            add_pattern_symbols(ast, semantic, element, symbols);
        }
    }
    if let Some(rest) = pattern.rest(ast) {
        add_pattern_symbols(ast, semantic, rest.argument(ast), symbols);
    }
}

fn add_object_pattern_symbols(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    pattern: ObjectPattern,
    symbols: &mut Vec<SymbolId>,
) {
    for id in pattern.properties(ast).iter() {
        let property = ast.get_node_in_sub_range(id);
        add_pattern_symbols(ast, semantic, property.value(ast), symbols);
    }
    if let Some(rest) = pattern.rest(ast) {
        add_pattern_symbols(ast, semantic, rest.argument(ast), symbols);
    }
}

/// Adds the variable that `target` assigns, when it is a variable.
fn add_target_symbol(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    target: SimpleAssignmentTarget,
    symbols: &mut Vec<SymbolId>,
) {
    if let SimpleAssignmentTargetData::IdentifierReference(reference) =
        ast.simple_assignment_target_data(target)
        && let Some(id) = semantic.reference_of(reference.node_id())
        && let Some(symbol) = semantic.reference(id).symbol
    {
        symbols.push(symbol);
    }
}

/// Whether the chain of property reads and calls that `expr` starts from an
/// `external` read, as `window` in `window.a.b()`, from `import.meta`, or
/// from `import()`. A logical or conditional expression is external when an
/// operand that can be its value is, an assignment when its value can be
/// external, an object literal when it spreads an external value, and a
/// class when its base class is. `external` tells whether a read is
/// external. `roots` memoizes the answer for each node of a chain, and an
/// empty `roots` memoizes nothing.
fn external_root(
    ast: &Ast<'_>,
    expr: Expr,
    external: &mut impl FnMut(NodeId) -> bool,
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
            // A property that holds an external value, as `holder.ns` after
            // `holder.ns = await import("a")`.
            ExprData::MemberExpression(member) => {
                if external(expr.node_id()) {
                    break true;
                }
                member.object(ast)
            }
            ExprData::CallExpression(call) => call.callee(ast),
            ExprData::NewExpression(new) => new.callee(ast),
            ExprData::TaggedTemplateExpression(tagged) => tagged.tag(ast),
            ExprData::ChainExpression(chain) => chain.expression(ast),
            ExprData::ParenthesizedExpression(parenthesized) => parenthesized.expression(ast),
            ExprData::AwaitExpression(await_expression) => await_expression.argument(ast),
            // The value is one of the operands, as in `(window.a ?? {}).b`.
            // The left operand of a chain such as `a || b || c` is the
            // nested one, so the loop follows it.
            ExprData::LogicalExpression(logical) => {
                if external_root(ast, logical.right(ast), external, roots) {
                    break true;
                }
                logical.left(ast)
            }
            ExprData::ConditionalExpression(conditional) => {
                if external_root(ast, conditional.consequent(ast), external, roots) {
                    break true;
                }
                conditional.alternate(ast)
            }
            ExprData::SequenceExpression(sequence) => {
                let Some(last) = sequence.expressions(ast).iter().next_back() else {
                    break false;
                };
                ast.get_node_in_sub_range(last)
            }
            // The value of `a = b` is `b`, and that of `a ??= b` is `a` or
            // `b`.
            ExprData::AssignmentExpression(assignment) => match assignment.operator(ast) {
                AssignmentOperator::Assign => assignment.right(ast),
                AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::NullishAssign => {
                    if external_root(ast, assignment.right(ast), external, roots) {
                        break true;
                    }
                    let AssignmentTargetData::SimpleAssignmentTarget(target) =
                        ast.assignment_target_data(assignment.left(ast))
                    else {
                        break false;
                    };
                    match ast.simple_assignment_target_data(target) {
                        SimpleAssignmentTargetData::IdentifierReference(reference) => {
                            break external(reference.node_id());
                        }
                        SimpleAssignmentTargetData::MemberExpression(member) => member.object(ast),
                        _ => break false,
                    }
                }
                _ => break false,
            },
            // An object that spreads an external value has its properties,
            // as `{ ...window.a }` does.
            ExprData::ObjectExpression(object) => {
                break object.properties(ast).iter().any(|id| {
                    matches!(ast.object_property_kind_data(ast.get_node_in_sub_range(id)),
                        ObjectPropertyKindData::SpreadElement(spread)
                            if external_root(ast, spread.argument(ast), external, roots))
                });
            }
            ExprData::IdentifierReference(_) | ExprData::ThisExpression(_) | ExprData::Super(_) => {
                break external(expr.node_id());
            }
            // A class has the static properties of its base class, and its
            // instances have the properties of the instances of the base.
            ExprData::Class(class) => match class.super_class(ast) {
                Some(super_class) => super_class,
                None => break false,
            },
            // The module namespace of another module.
            ExprData::ImportExpression(_) => break true,
            // The host creates `import.meta` and its properties.
            ExprData::MetaProperty(meta) => {
                break ast.get_utf8(meta.meta(ast).name(ast)) == "import";
            }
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

/// Decodes the `\uXXXX` and `\u{X}` escapes of a regex group name, as
/// `\u0061b` to `ab`. A pair of escaped surrogates is one code point. Other
/// text is kept as written.
fn unescape_group_name(name: &str) -> String {
    let mut units = Vec::new();
    let mut rest = name;
    while let Some(start) = rest.find("\\u") {
        units.extend(rest[..start].encode_utf16());
        let escape = &rest[start + 2..];
        let (hex, length) = match escape.strip_prefix('{') {
            Some(braced) => match braced.find('}') {
                Some(end) => (&braced[..end], end + 2),
                None => ("", 0),
            },
            None => (escape.get(..4).unwrap_or(""), 4),
        };
        match u32::from_str_radix(hex, 16) {
            Ok(code) if !hex.is_empty() => {
                match char::from_u32(code) {
                    Some(code) => units.extend(code.encode_utf16(&mut [0; 2]).iter()),
                    // A surrogate, which pairs with the next escape.
                    None => units.extend(u16::try_from(code).ok()),
                }
                rest = &escape[length..];
            }
            _ => {
                units.extend("\\u".encode_utf16());
                rest = escape;
            }
        }
    }
    units.extend(rest.encode_utf16());
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{Ast, DUMMY_SP, NodeId, NodeKindData, SetSpan, SourceType};
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

    use super::{builtins, is_numeric};
    use crate::{MangleOptions, Minifier, MinifierOptions, PropertyMangleOptions};

    fn mangle_props(source: &str, source_type: SourceType, clear_spans: bool) -> String {
        let allocator = Allocator::new();
        let parsed = Parser::init(
            &allocator,
            source,
            Options {
                source_type,
                ..Options::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        let mut ast = parsed.ast;
        if clear_spans {
            // SAFETY: Node handles come from this AST.
            let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
            for index in 0..tree.node_count() {
                let node = NodeId::from_usize(index);
                match tree.kind_data(node) {
                    NodeKindData::Class(class) => class.set_span(tree, DUMMY_SP),
                    NodeKindData::ClassBody(body) => body.set_span(tree, DUMMY_SP),
                    NodeKindData::Function(function) => function.set_span(tree, DUMMY_SP),
                    NodeKindData::ThisExpression(expr) => expr.set_span(tree, DUMMY_SP),
                    NodeKindData::WithStatement(with) => with.set_span(tree, DUMMY_SP),
                    NodeKindData::BindingIdentifier(binding) => binding.set_span(tree, DUMMY_SP),
                    _ => {}
                }
            }
        }
        Minifier::minify(
            &mut ast,
            MinifierOptions {
                compress: None,
                mangle: Some(MangleOptions {
                    props: Some(PropertyMangleOptions::default()),
                    ..MangleOptions::default()
                }),
            },
        );
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    #[test]
    fn names() {
        assert!(is_numeric("0"));

        assert!(is_numeric("-1.5e3"));

        assert!(!is_numeric("a1"));

        assert!(!is_numeric("Infinity"));

        assert!(builtins().contains("prototype"));

        assert!(builtins().contains("enumerable"));
    }

    #[test]
    fn constant_arrays_and_aliases() {
        let spread = mangle_props(
            "const keys = [...(cond ? ['myProp'] : ['other'])]; const obj = { myProp: 1, other: 2 }; console.log(JSON.stringify(obj, keys));",
            SourceType::Module,
            false,
        );
        assert!(!spread.contains("myProp") && !spread.contains("other"));

        let shared_spread = mangle_props(
            "const keys = [...['myProp']]; console.log(keys); const obj = { myProp: 1 }; console.log(JSON.stringify(obj, keys));",
            SourceType::Module,
            false,
        );
        assert!(shared_spread.contains("myProp:1"));

        let exported = mangle_props(
            "export const keys = ['myProp']; const obj = { myProp: 1 }; console.log(JSON.stringify(obj, keys));",
            SourceType::Module,
            false,
        );
        assert!(
            exported.contains("export const keys=[\"myProp\"]") && exported.contains("myProp:1")
        );

        let dynamic_alias = mangle_props(
            "function f(obj) { var get = Reflect.get; eval('get = (o, k) => k'); return get(obj, 'myProp'); } const x = { myProp: 1 }; console.log(f(x), x.myProp);",
            SourceType::Script,
            false,
        );
        assert!(dynamic_alias.contains("\"myProp\"") && dynamic_alias.contains("myProp:1"));

        let global_var_alias = mangle_props(
            "var get = Reflect.get; var obj = { myProp: 1 }; console.log(get(obj, 'myProp'));",
            SourceType::Script,
            false,
        );
        assert!(global_var_alias.contains("\"myProp\"") && global_var_alias.contains("myProp:1"));

        let chained_global_alias = mangle_props(
            "var reflect = Reflect; const get = reflect.get; const obj = { myProp: 1 }; console.log(get(obj, 'myProp'));",
            SourceType::Script,
            false,
        );
        assert!(
            chained_global_alias.contains("\"myProp\"")
                && chained_global_alias.contains("myProp:1")
        );
    }

    #[test]
    fn hidden_replacers() {
        let copied = mangle_props(
            "const keys = ['myProp']; const copy = keys.map((key) => key); console.log(JSON.stringify({ myProp: 1 }, copy));",
            SourceType::Module,
            false,
        );
        assert!(copied.contains("myProp:1"));

        let destructured = mangle_props(
            "const keys = ['myProp']; const [key] = keys; console.log(JSON.stringify({ myProp: 1 }, [key]));",
            SourceType::Module,
            false,
        );
        assert!(destructured.contains("myProp:1"));

        let returned = mangle_props(
            "function load() { return ['myProp']; } console.log(JSON.stringify({ myProp: 1 }, load()));",
            SourceType::Module,
            false,
        );
        assert!(returned.contains("myProp:1"));

        let pushed = mangle_props(
            "const keys = ['myProp']; const out = []; for (const key of keys) out.push(key); console.log(JSON.stringify({ myProp: 1 }, out));",
            SourceType::Module,
            false,
        );
        assert!(pushed.contains("myProp:1"));

        let rest = mangle_props(
            "function pick(value, ...keys) { return JSON.stringify(value, keys); } console.log(pick({ myProp: 1 }, 'myProp'));",
            SourceType::Module,
            false,
        );
        assert!(rest.contains("myProp:1"));

        let function = mangle_props(
            "const keys = ['myProp']; console.log(keys.length, JSON.stringify({ myProp: 1 }, (key, value) => value));",
            SourceType::Module,
            false,
        );
        assert!(!function.contains("myProp:1"));

        let declared_function = mangle_props(
            "function replacer(key, value) { return value; } const keys = ['myProp']; console.log(keys.length, JSON.stringify({ myProp: 1 }, replacer));",
            SourceType::Module,
            false,
        );
        assert!(!declared_function.contains("myProp:1"));

        let function_variable = mangle_props(
            "const replacer = (key, value) => value; const keys = ['myProp']; console.log(keys.length, JSON.stringify({ myProp: 1 }, replacer, 2));",
            SourceType::Module,
            false,
        );
        assert!(!function_variable.contains("myProp:1"));

        let reassigned_function = mangle_props(
            "let replacer = (key, value) => value; replacer = ['myProp']; console.log(JSON.stringify({ myProp: 1 }, replacer));",
            SourceType::Module,
            false,
        );
        assert!(reassigned_function.contains("myProp:1"));
    }

    #[test]
    fn spanless_receivers_and_with() {
        let derived = mangle_props(
            "class C extends ExternalBase { m() { return this.extProp; } } console.log(new C().extProp);",
            SourceType::Module,
            true,
        );
        assert!(derived.contains("this.extProp") && derived.contains(".extProp"));

        let with_var = mangle_props(
            "function f(obj) { with (obj) { var withProp = 1; } return { withProp: 2 }; }",
            SourceType::Script,
            true,
        );
        assert!(with_var.contains("withProp:2"));
    }
}
