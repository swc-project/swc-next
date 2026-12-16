//! Random program generator.
//!
//! Each seed produces one program that terminates, does not depend on time
//! or randomness, and prints its state with `console.log`. The program
//! observes the order of side effects as well as the final values: getters,
//! `valueOf` methods, and functions print when they run. A global `fuel`
//! counter stops recursion, and every loop has a fixed bound.
//!
//! The generator tracks the kind of each binding so that most operations are
//! valid at run time: it reads properties only from objects, calls only
//! functions, and assigns only to mutable bindings. Thrown errors are still
//! common and are part of the observed behavior.

use swc_next_ecma_ast::SourceType;

use crate::rng::Rng;

/// A generated program.
pub struct Program {
    pub code: String,
    pub source_type: SourceType,
}

/// Generates the program for `seed`.
pub fn generate(seed: u64) -> Program {
    let mut rng = Rng::new(seed);
    let module = rng.chance(15);
    let strict = module || rng.chance(20);
    let budget = 25 + rng.below(70);
    let mut generator = Generator {
        rng,
        out: String::new(),
        indent: 0,
        next_id: 0,
        scopes: vec![Scope::default()],
        functions: vec![FnCtx::new(FnKind::TopLevel)],
        budget,
        depth: 0,
        strict,
        module,
    };
    generator.program();
    Program {
        code: generator.out,
        source_type: if module {
            SourceType::Module
        } else {
            SourceType::Script
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A `var` or `let` binding that holds a primitive value.
    Mutable,
    /// A `const` binding or loop counter.
    Fixed,
    /// A binding to an object literal. `true` when the object has method `m`.
    Object(bool),
    /// A binding to an array.
    Array,
    /// A function with the number of declared parameters.
    Function(usize),
    /// A generator function without parameters.
    Generator,
    /// A class. `true` when its instances have method `m`.
    Class(bool),
}

impl Kind {
    fn is_value(self) -> bool {
        matches!(
            self,
            Self::Mutable | Self::Fixed | Self::Object(_) | Self::Array
        )
    }
}

struct Binding {
    name: String,
    kind: Kind,
}

#[derive(Default)]
struct Scope {
    bindings: Vec<Binding>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FnKind {
    TopLevel,
    Normal,
    Arrow,
    Method,
    Async,
    Generator,
}

struct FnCtx {
    kind: FnKind,
    loops: usize,
    switches: usize,
    /// Labels in scope, with `true` for a label on a loop.
    labels: Vec<(String, bool)>,
}

impl FnCtx {
    fn new(kind: FnKind) -> Self {
        Self {
            kind,
            loops: 0,
            switches: 0,
            labels: Vec::new(),
        }
    }
}

const BINARY_OPS: &[&str] = &[
    "+", "+", "+", "-", "*", "/", "%", "**", "==", "!=", "===", "!==", "<", ">", "<=", ">=", "&",
    "|", "^", "<<", ">>", ">>>",
];
const LOGICAL_OPS: &[&str] = &["&&", "||", "??"];
const UNARY_OPS: &[&str] = &["!", "-", "+", "~", "typeof ", "void "];
const ASSIGN_OPS: &[&str] = &[
    "=", "=", "=", "+=", "-=", "*=", "|=", ">>=", "&&=", "||=", "??=",
];
/// Property names. A detached method call reads them from the global object
/// in sloppy mode, so they must not collide with mangled top-level names.
const PROPS: &[&str] = &["foo", "bar", "baz"];
const LITERALS: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "-1",
    "10",
    "255",
    "0.5",
    "-0",
    "NaN",
    "Infinity",
    "1e21",
    "4294967296",
    "\"\"",
    "\"a\"",
    "\"0\"",
    "\"1\"",
    "\"ab\"",
    "\" \"",
    "\"true\"",
    "\"-0\"",
    "true",
    "false",
    "null",
    "undefined",
    "void 0",
    "[]",
    "{}",
    "[1, 2]",
];

struct Generator {
    rng: Rng,
    out: String,
    indent: usize,
    next_id: u32,
    scopes: Vec<Scope>,
    functions: Vec<FnCtx>,
    /// Statements that remain to generate.
    budget: usize,
    /// Statement nesting depth.
    depth: usize,
    strict: bool,
    module: bool,
}

impl Generator {
    // ----- output -----

    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn open(&mut self, text: &str) {
        self.line(text);
        self.indent += 1;
    }

    fn close(&mut self, text: &str) {
        self.indent -= 1;
        self.line(text);
    }

    // ----- names and scopes -----

    fn fresh(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}{}", self.next_id)
    }

    /// A new name for a lexical binding or parameter in the current scope.
    /// Sometimes reuses a visible name to shadow it.
    fn binding_name(&mut self) -> String {
        if self.rng.chance(15) {
            let scope = self.scopes.last().unwrap();
            let candidates: Vec<String> = self
                .visible(|kind| matches!(kind, Kind::Mutable | Kind::Fixed))
                .into_iter()
                .filter(|name| scope.bindings.iter().all(|binding| &binding.name != name))
                .collect();
            if !candidates.is_empty() {
                return self.rng.pick(&candidates).clone();
            }
        }
        self.fresh("v")
    }

    fn declare(&mut self, name: &str, kind: Kind) {
        self.scopes.last_mut().unwrap().bindings.push(Binding {
            name: name.to_owned(),
            kind,
        });
    }

    /// Visible names whose innermost binding matches `filter`.
    fn visible(&self, filter: impl Fn(Kind) -> bool) -> Vec<String> {
        let mut seen: Vec<&str> = Vec::new();
        let mut names = Vec::new();
        for scope in self.scopes.iter().rev() {
            for binding in scope.bindings.iter().rev() {
                if seen.contains(&binding.name.as_str()) {
                    continue;
                }
                seen.push(&binding.name);
                if filter(binding.kind) {
                    names.push(binding.name.clone());
                }
            }
        }
        names
    }

    fn pick_visible(&mut self, filter: impl Fn(Kind) -> bool) -> Option<String> {
        let names = self.visible(filter);
        (!names.is_empty()).then(|| self.rng.pick(&names).clone())
    }

    /// Picks a visible binding together with its kind.
    fn pick_binding(&mut self, filter: impl Fn(Kind) -> bool) -> Option<(String, Kind)> {
        let name = self.pick_visible(&filter)?;
        let kind = self
            .scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.bindings.iter().rev())
            .find(|binding| binding.name == name)
            .map(|binding| binding.kind)?;
        Some((name, kind))
    }

    fn ctx(&mut self) -> &mut FnCtx {
        self.functions.last_mut().unwrap()
    }

    fn fn_kind(&self) -> FnKind {
        self.functions.last().unwrap().kind
    }

    /// Whether `arguments` refers to the arguments of a generated function.
    fn has_arguments(&self) -> bool {
        for ctx in self.functions.iter().rev() {
            match ctx.kind {
                FnKind::Arrow => continue,
                // `arguments` is an early error in class field initializers.
                FnKind::TopLevel | FnKind::Method => return false,
                _ => return true,
            }
        }
        false
    }

    // ----- program -----

    fn program(&mut self) {
        if self.strict && !self.module {
            self.line("\"use strict\";");
        }
        self.line("var fuel = 40;");
        while self.budget > 0 {
            self.top_level_stmt();
        }
        let printable = self.visible(Kind::is_value);
        let mut args = String::from("\"end\"");
        for name in printable.iter().rev() {
            args.push_str(", ");
            args.push_str(name);
        }
        self.line(&format!("console.log({args});"));
    }

    fn top_level_stmt(&mut self) {
        // Statements at the top level often throw, so a `try` statement keeps
        // later statements reachable.
        if self.rng.chance(40) {
            self.try_stmt();
        } else {
            self.stmt();
        }
    }

    // ----- statements -----

    fn block_body(&mut self) {
        self.scopes.push(Scope::default());
        self.statements_in_scope();
        self.scopes.pop();
    }

    /// Statements in the current scope, for a block whose bindings must not
    /// redeclare names in that scope (such as a catch parameter).
    fn statements_in_scope(&mut self) {
        self.depth += 1;
        let count = 1 + self.rng.below(4);
        for _ in 0..count {
            if self.budget == 0 {
                break;
            }
            self.stmt();
        }
        self.depth -= 1;
    }

    fn stmt(&mut self) {
        self.budget = self.budget.saturating_sub(1);
        if self.depth >= 4 {
            self.simple_stmt();
            return;
        }
        match self.rng.below(30) {
            0..=4 => self.decl_stmt(),
            5..=6 => self.log_stmt(),
            7 => self.simple_stmt(),
            8..=9 => self.if_stmt(),
            10..=11 => self.for_stmt(),
            12 => self.while_stmt(),
            13 => self.for_in_of_stmt(),
            14 => self.switch_stmt(),
            15 => self.try_stmt(),
            16..=17 => self.function_decl(),
            18 => self.arrow_decl(),
            19 => self.generator_decl(),
            20 => self.class_decl(),
            21 => self.labeled_block(),
            22 => self.async_stmt(),
            23 => self.closure_array(),
            24 => {
                self.open("{");
                self.block_body();
                self.close("}");
            }
            _ => self.simple_stmt(),
        }
    }

    /// A statement that is valid as the body of `if` without braces.
    fn simple_stmt(&mut self) {
        let ctx = self.functions.last().unwrap();
        let can_return = ctx.kind != FnKind::TopLevel;
        let can_break = ctx.loops + ctx.switches > 0 || !ctx.labels.is_empty();
        let can_continue = ctx.loops > 0;
        match self.rng.below(12) {
            0 if can_return => {
                let value = self.expr();
                self.line(&format!("return {value};"));
            }
            1 if can_break => self.break_stmt(),
            2 if can_continue => self.continue_stmt(),
            3 if self.rng.chance(40) => {
                let value = self.expr();
                self.line(&format!("throw {value};"));
            }
            4..=5 => self.log_stmt(),
            6..=7 => {
                if let Some(target) = self.pick_visible(|kind| kind == Kind::Mutable) {
                    let op = *self.rng.pick(ASSIGN_OPS);
                    let value = self.expr();
                    self.line(&format!("{target} {op} {value};"));
                } else {
                    self.expr_stmt();
                }
            }
            _ => self.expr_stmt(),
        }
    }

    fn expr_stmt(&mut self) {
        let expr = self.expr();
        if expr.starts_with('{')
            || expr.starts_with("function")
            || expr.starts_with("class")
            || expr.starts_with("async")
            || expr.starts_with("let")
        {
            self.line(&format!("({expr});"));
        } else {
            self.line(&format!("{expr};"));
        }
    }

    fn break_stmt(&mut self) {
        let ctx = self.functions.last().unwrap();
        let labels = ctx.labels.clone();
        let unlabeled = ctx.loops + ctx.switches > 0;
        if !labels.is_empty() && (!unlabeled || self.rng.chance(30)) {
            let (label, _) = self.rng.pick(&labels).clone();
            self.line(&format!("break {label};"));
        } else {
            self.line("break;");
        }
    }

    fn continue_stmt(&mut self) {
        let labels: Vec<String> = self
            .functions
            .last()
            .unwrap()
            .labels
            .iter()
            .filter(|(_, is_loop)| *is_loop)
            .map(|(label, _)| label.clone())
            .collect();
        if !labels.is_empty() && self.rng.chance(30) {
            let label = self.rng.pick(&labels).clone();
            self.line(&format!("continue {label};"));
        } else {
            self.line("continue;");
        }
    }

    fn log_stmt(&mut self) {
        let tag = self.fresh("L");
        let mut args = format!("\"{tag}\"");
        for _ in 0..1 + self.rng.below(3) {
            args.push_str(", ");
            args.push_str(&self.expr());
        }
        self.line(&format!("console.log({args});"));
    }

    fn decl_stmt(&mut self) {
        let keyword = *self.rng.pick(&["var", "var", "let", "const"]);
        let name = if keyword == "var" {
            self.fresh("v")
        } else {
            self.binding_name()
        };
        let (init, kind) = match self.rng.below(10) {
            0..=1 => {
                let (init, has_method) = self.object_literal_with_method(0);
                (init, Kind::Object(has_method))
            }
            2 => (self.array_literal(0), Kind::Array),
            _ => {
                let kind = if keyword == "const" {
                    Kind::Fixed
                } else {
                    Kind::Mutable
                };
                (self.expr(), kind)
            }
        };
        if keyword != "const" && self.rng.chance(20) {
            let second = self.fresh("v");
            let value = self.expr();
            self.line(&format!("{keyword} {name} = {init}, {second} = {value};"));
            self.declare(&name, kind);
            self.declare(&second, Kind::Mutable);
        } else {
            self.line(&format!("{keyword} {name} = {init};"));
            self.declare(&name, kind);
        }
    }

    fn if_stmt(&mut self) {
        let test = self.expr();
        if self.rng.chance(35) {
            self.line(&format!("if ({test})"));
            self.indent += 1;
            self.simple_stmt();
            self.indent -= 1;
            if self.rng.chance(40) {
                self.line("else");
                self.indent += 1;
                self.simple_stmt();
                self.indent -= 1;
            }
            return;
        }
        self.open(&format!("if ({test}) {{"));
        self.block_body();
        while self.rng.chance(40) {
            let test = self.expr();
            self.indent -= 1;
            self.open(&format!("}} else if ({test}) {{"));
            self.block_body();
            if self.rng.chance(50) {
                break;
            }
        }
        if self.rng.chance(50) {
            self.indent -= 1;
            self.open("} else {");
            self.block_body();
        }
        self.close("}");
    }

    fn label(&mut self, is_loop: bool) -> Option<String> {
        if !self.rng.chance(20) {
            return None;
        }
        let label = self.fresh("L");
        self.ctx().labels.push((label.clone(), is_loop));
        Some(label)
    }

    fn loop_body(&mut self, label: Option<String>) {
        self.ctx().loops += 1;
        self.block_body();
        self.ctx().loops -= 1;
        if label.is_some() {
            self.ctx().labels.pop();
        }
    }

    fn label_prefix(label: &Option<String>) -> String {
        label
            .as_ref()
            .map(|label| format!("{label}: "))
            .unwrap_or_default()
    }

    fn for_stmt(&mut self) {
        let counter = self.fresh("i");
        let bound = 1 + self.rng.below(3);
        let keyword = *self.rng.pick(&["let", "let", "var"]);
        let label = self.label(true);
        let prefix = Self::label_prefix(&label);
        self.scopes.push(Scope::default());
        self.declare(&counter, Kind::Fixed);
        self.open(&format!(
            "{prefix}for ({keyword} {counter} = 0; {counter} < {bound}; {counter}++) {{"
        ));
        self.loop_body(label);
        self.close("}");
        self.scopes.pop();
    }

    fn while_stmt(&mut self) {
        let counter = self.fresh("w");
        let bound = 1 + self.rng.below(3);
        self.line(&format!("var {counter} = {bound};"));
        self.declare(&counter, Kind::Fixed);
        let label = self.label(true);
        let prefix = Self::label_prefix(&label);
        if self.rng.chance(30) {
            self.open(&format!("{prefix}do {{"));
            self.loop_body(label);
            self.close(&format!("}} while ({counter}-- > 0);"));
        } else {
            let extra = if self.rng.chance(30) {
                format!(" && {}", self.expr())
            } else {
                String::new()
            };
            self.open(&format!("{prefix}while ({counter}-- > 0{extra}) {{"));
            self.loop_body(label);
            self.close("}");
        }
    }

    fn for_in_of_stmt(&mut self) {
        let name = self.fresh("k");
        let keyword = *self.rng.pick(&["const", "let", "var"]);
        let label = self.label(true);
        let prefix = Self::label_prefix(&label);
        let head = if self.rng.chance(40) {
            let object = match self.pick_visible(|kind| matches!(kind, Kind::Object(_))) {
                Some(object) => object,
                None => self.object_literal(1),
            };
            format!("{keyword} {name} in {object}")
        } else {
            let iterable = match self.rng.below(3) {
                // Iterate over a copy because the body can push to the array.
                0 => match self.pick_visible(|kind| kind == Kind::Array) {
                    Some(array) => format!("[...{array}]"),
                    None => self.array_literal(1),
                },
                1 => match self.pick_visible(|kind| kind == Kind::Generator) {
                    Some(generator) => format!("{generator}()"),
                    None => "\"ab\"".to_owned(),
                },
                _ => self.array_literal(1),
            };
            format!("{keyword} {name} of {iterable}")
        };
        self.scopes.push(Scope::default());
        self.declare(
            &name,
            if keyword == "const" {
                Kind::Fixed
            } else {
                Kind::Mutable
            },
        );
        self.open(&format!("{prefix}for ({head}) {{"));
        self.loop_body(label);
        self.close("}");
        self.scopes.pop();
    }

    fn switch_stmt(&mut self) {
        let discriminant = self.expr();
        self.open(&format!("switch ({discriminant}) {{"));
        self.ctx().switches += 1;
        self.scopes.push(Scope::default());
        let cases = 1 + self.rng.below(4);
        let default_at = self.rng.below(cases + 2);
        for index in 0..cases {
            if index == default_at {
                self.line("default:");
            } else {
                let test = if self.rng.chance(70) {
                    self.rng.pick(LITERALS).to_string()
                } else {
                    self.expr()
                };
                self.line(&format!("case {test}:"));
            }
            self.indent += 1;
            for _ in 0..self.rng.below(3) {
                if self.budget == 0 {
                    break;
                }
                self.budget -= 1;
                self.depth += 1;
                // Lexical declarations in a case share one scope; plain
                // statements avoid redeclaration problems.
                self.simple_stmt();
                self.depth -= 1;
            }
            if self.rng.chance(60) {
                self.line("break;");
            }
            self.indent -= 1;
        }
        self.scopes.pop();
        self.ctx().switches -= 1;
        self.close("}");
    }

    fn try_stmt(&mut self) {
        self.open("try {");
        self.block_body();
        let has_catch = self.rng.chance(85);
        if has_catch {
            self.indent -= 1;
            self.scopes.push(Scope::default());
            if self.rng.chance(15) {
                self.open("} catch {");
                self.line("console.log(\"E\");");
            } else {
                // The parameter is not a value binding: the error message
                // contains binding names that mangling changes, and reading
                // it (for example `String(e).length`) would be a false
                // positive.
                let name = self.fresh("e");
                self.open(&format!("}} catch ({name}) {{"));
                self.line(&format!(
                    "console.log(\"E\", {name} instanceof Error ? {name}.name : {name});"
                ));
            }
            if self.rng.chance(30) {
                self.statements_in_scope();
            }
            self.scopes.pop();
        }
        if !has_catch || self.rng.chance(20) {
            self.indent -= 1;
            self.open("} finally {");
            self.block_body();
        }
        self.close("}");
    }

    fn labeled_block(&mut self) {
        let label = self.fresh("B");
        self.ctx().labels.push((label.clone(), false));
        self.open(&format!("{label}: {{"));
        self.block_body();
        self.close("}");
        self.ctx().labels.pop();
    }

    /// Generates the parameters, the fuel check, and the body of a function.
    fn function_body(&mut self, kind: FnKind, params: &[String], simple: bool, closing: &str) {
        self.scopes.push(Scope::default());
        for param in params {
            self.declare(param, Kind::Mutable);
        }
        self.functions.push(FnCtx::new(kind));
        self.depth += 1;
        // A directive is an early error in a function with non-simple
        // parameters.
        if simple && kind != FnKind::Arrow && self.rng.chance(5) {
            self.line("\"use strict\";");
        }
        let fallback = *self.rng.pick(LITERALS);
        self.line(&format!("if (fuel-- <= 0) return {fallback};"));
        let count = 1 + self.rng.below(4);
        for _ in 0..count {
            if self.budget == 0 {
                break;
            }
            self.stmt();
        }
        if self.rng.chance(70) {
            let value = self.expr();
            self.line(&format!("return {value};"));
        }
        self.depth -= 1;
        self.functions.pop();
        self.scopes.pop();
        self.close(closing);
    }

    fn params(&mut self) -> (Vec<String>, String) {
        let count = self.rng.below(4);
        let mut names = Vec::new();
        let mut parts = Vec::new();
        for index in 0..count {
            let mut name = self.binding_name();
            if names.contains(&name) {
                name = self.fresh("v");
            }
            let part = if index + 1 == count && self.rng.chance(10) {
                format!("...{name}")
            } else if self.rng.chance(15) {
                let value = self.leaf();
                format!("{name} = {value}")
            } else {
                name.clone()
            };
            names.push(name);
            parts.push(part);
        }
        (names, parts.join(", "))
    }

    fn function_decl(&mut self) {
        let name = self.fresh("f");
        let (names, params) = self.params();
        let prefix = if self.rng.chance(10) { "async " } else { "" };
        self.open(&format!("{prefix}function {name}({params}) {{"));
        let kind = if prefix.is_empty() {
            FnKind::Normal
        } else {
            FnKind::Async
        };
        let simple = !params.contains('=') && !params.contains("...");
        self.function_body(kind, &names, simple, "}");
        // The function can call itself; `fuel` stops the recursion.
        self.declare(&name, Kind::Function(names.len()));
        self.call_after_declaration(&name, names.len());
    }

    /// Most declared functions run at least once.
    fn call_after_declaration(&mut self, name: &str, params: usize) {
        if !self.rng.chance(70) {
            return;
        }
        let args = self.args(1, params);
        let tag = self.fresh("C");
        self.line(&format!("console.log(\"{tag}\", {name}({args}));"));
    }

    fn arrow_decl(&mut self) {
        let name = self.fresh("f");
        let (names, params) = self.params();
        let keyword = *self.rng.pick(&["const", "let", "var"]);
        if self.rng.chance(50) {
            self.scopes.push(Scope::default());
            for param in &names {
                self.declare(param, Kind::Mutable);
            }
            self.functions.push(FnCtx::new(FnKind::Arrow));
            let body = self.expr();
            self.functions.pop();
            self.scopes.pop();
            let body = if body.starts_with('{') {
                format!("({body})")
            } else {
                body
            };
            self.line(&format!("{keyword} {name} = ({params}) => {body};"));
        } else {
            self.open(&format!("{keyword} {name} = ({params}) => {{"));
            self.function_body(FnKind::Arrow, &names, false, "};");
        }
        self.declare(&name, Kind::Function(names.len()));
        self.call_after_declaration(&name, names.len());
    }

    fn generator_decl(&mut self) {
        let name = self.fresh("g");
        self.open(&format!("function* {name}() {{"));
        self.scopes.push(Scope::default());
        self.functions.push(FnCtx::new(FnKind::Generator));
        self.depth += 1;
        for _ in 0..1 + self.rng.below(3) {
            let value = self.expr();
            self.line(&format!("yield {value};"));
            if self.budget > 0 && self.rng.chance(50) {
                self.stmt();
            }
        }
        self.depth -= 1;
        self.functions.pop();
        self.scopes.pop();
        self.close("}");
        self.declare(&name, Kind::Generator);
        if self.rng.chance(60) {
            let tag = self.fresh("C");
            self.line(&format!("console.log(\"{tag}\", [...{name}()]);"));
        }
    }

    fn class_decl(&mut self) {
        let name = self.fresh("C");
        let parent = self.pick_binding(|kind| matches!(kind, Kind::Class(_)));
        let heading = match &parent {
            Some((parent, _)) if self.rng.chance(50) => {
                format!("class {name} extends {parent} {{")
            }
            _ => format!("class {name} {{"),
        };
        let extends = heading.contains(" extends ");
        let parent_has_method = matches!(parent, Some((_, Kind::Class(true)))) && extends;
        self.open(&heading);
        self.scopes.push(Scope::default());
        self.functions.push(FnCtx::new(FnKind::Method));
        let private = self.rng.chance(40);
        if private {
            let value = self.expr();
            self.line(&format!("#p = {value};"));
        }
        if self.rng.chance(40) {
            let value = self.expr();
            self.line(&format!("b = {value};"));
        }
        if self.rng.chance(30) {
            let value = self.expr();
            self.line(&format!("static s = {value};"));
        }
        if self.rng.chance(20) {
            let tag = self.fresh("S");
            self.line(&format!("static {{ console.log(\"{tag}\"); }}"));
        }
        if self.rng.chance(60) {
            self.open("constructor(x) {");
            if extends {
                self.line("super(x);");
            }
            self.line("this.foo = x;");
            if self.rng.chance(40) {
                self.log_stmt();
            }
            self.close("}");
        }
        let has_method = parent_has_method || self.rng.chance(70);
        if has_method {
            self.open("m(y) {");
            self.functions.push(FnCtx::new(FnKind::Method));
            self.scopes.push(Scope::default());
            self.declare("y", Kind::Mutable);
            self.line("if (fuel-- <= 0) return 0;");
            if self.rng.chance(50) && self.budget > 0 {
                self.depth += 1;
                self.stmt();
                self.depth -= 1;
            }
            let mut value = self.expr();
            if private {
                value = format!("this.#p + {value}");
            }
            if parent_has_method && self.rng.chance(50) {
                value = format!("super.m(y) + {value}");
            }
            self.line(&format!("return {value};"));
            self.scopes.pop();
            self.functions.pop();
            self.close("}");
        }
        if self.rng.chance(30) {
            let tag = self.fresh("G");
            let value = self.expr();
            self.line(&format!(
                "get g() {{ if (fuel-- <= 0) return 0; console.log(\"{tag}\"); return {value}; }}"
            ));
        }
        self.functions.pop();
        self.scopes.pop();
        self.close("}");
        self.declare(&name, Kind::Class(has_method));
        if self.rng.chance(70) {
            let arg = self.expr_at(1);
            let tag = self.fresh("C");
            if has_method {
                let value = self.expr_at(1);
                self.line(&format!(
                    "console.log(\"{tag}\", new {name}({arg}).m({value}));"
                ));
            } else {
                self.line(&format!("console.log(\"{tag}\", new {name}({arg}));"));
            }
        }
    }

    fn async_stmt(&mut self) {
        if self.rng.chance(40) {
            let value = self.expr();
            let tag = self.fresh("P");
            self.line(&format!(
                "Promise.resolve({value}).then((x) => console.log(\"{tag}\", x));"
            ));
            return;
        }
        self.open("(async () => {");
        self.scopes.push(Scope::default());
        self.functions.push(FnCtx::new(FnKind::Async));
        self.depth += 1;
        for _ in 0..1 + self.rng.below(3) {
            let value = self.expr();
            let tag = self.fresh("A");
            self.line(&format!("console.log(\"{tag}\", await {value});"));
            if self.budget > 0 {
                self.stmt();
            }
        }
        self.depth -= 1;
        self.functions.pop();
        self.scopes.pop();
        self.close("})();");
    }

    /// Closures that capture a loop variable, called after the loop.
    fn closure_array(&mut self) {
        let array = self.fresh("v");
        let counter = self.fresh("i");
        let keyword = *self.rng.pick(&["let", "var"]);
        let bound = 2 + self.rng.below(2);
        self.line(&format!("const {array} = [];"));
        self.open(&format!(
            "for ({keyword} {counter} = 0; {counter} < {bound}; {counter}++) {{"
        ));
        self.scopes.push(Scope::default());
        self.declare(&counter, Kind::Fixed);
        self.functions.push(FnCtx::new(FnKind::Arrow));
        let value = self.expr();
        self.functions.pop();
        self.line(&format!("{array}.push(() => {counter} + {value});"));
        self.scopes.pop();
        self.close("}");
        let tag = self.fresh("L");
        self.line(&format!(
            "console.log(\"{tag}\", {array}.map((f) => f()).join());"
        ));
    }

    // ----- expressions -----

    fn expr(&mut self) -> String {
        self.expr_at(0)
    }

    fn expr_at(&mut self, depth: usize) -> String {
        if depth >= 3 || self.rng.chance(25) {
            return self.leaf();
        }
        let d = depth + 1;
        match self.rng.below(40) {
            0..=1 => {
                let op = *self.rng.pick(UNARY_OPS);
                let operand = self.expr_at(d);
                // `- -0` must not become the decrement `--0`.
                if operand.starts_with(['-', '+']) {
                    format!("({op} {operand})")
                } else {
                    format!("({op}{operand})")
                }
            }
            2..=6 => {
                let op = *self.rng.pick(BINARY_OPS);
                let mut left = self.expr_at(d);
                // A unary expression on the left of `**` is an early error.
                if op == "**" {
                    left = format!("({left})");
                }
                let right = self.expr_at(d);
                format!("({left} {op} {right})")
            }
            7..=8 => {
                let op = *self.rng.pick(LOGICAL_OPS);
                let left = self.expr_at(d);
                let right = self.expr_at(d);
                format!("({left} {op} {right})")
            }
            9..=10 => {
                let test = self.expr_at(d);
                let consequent = self.expr_at(d);
                let alternate = self.expr_at(d);
                format!("({test} ? {consequent} : {alternate})")
            }
            11..=13 => self.assignment(d),
            14 => self.update(),
            15 => {
                let first = self.expr_at(d);
                let second = self.expr_at(d);
                format!("({first}, {second})")
            }
            16..=18 => self.call(d),
            19..=20 => self.member(d),
            21 => self.iife(d),
            22 => self.object_literal(d),
            23 => self.array_literal(d),
            24 => {
                let first = self.expr_at(d);
                let second = self.expr_at(d);
                format!("`${{{first}}}x${{{second}}}`")
            }
            25..=26 => self.builtin(d),
            27 => {
                if self.rng.chance(50) {
                    "typeof undeclared".to_owned()
                } else {
                    let operand = self.leaf();
                    format!("(typeof {operand})")
                }
            }
            28 => self.new_expr(d),
            29 => self.value_of_object(d),
            30 => match self.pick_visible(|kind| matches!(kind, Kind::Object(_))) {
                Some(object) => {
                    let prop = *self.rng.pick(PROPS);
                    if self.rng.chance(50) {
                        format!("(\"{prop}\" in {object})")
                    } else {
                        format!("(delete {object}.{prop})")
                    }
                }
                None => self.leaf(),
            },
            31 => self.context_expr(d),
            32 => self.destructuring(d),
            33 => match self.pick_visible(|kind| kind == Kind::Generator) {
                Some(generator) => format!("[...{generator}()].join()"),
                None => self.leaf(),
            },
            34 => {
                let operand = self.expr_at(d);
                let cls = self.pick_visible(|kind| matches!(kind, Kind::Class(_)));
                let cls = cls.unwrap_or_else(|| "Object".to_owned());
                format!("({operand} instanceof {cls})")
            }
            _ => self.leaf(),
        }
    }

    fn leaf(&mut self) -> String {
        if self.rng.chance(45)
            && let Some(name) = self.pick_visible(Kind::is_value)
        {
            return name;
        }
        if self.rng.chance(3) {
            return (*self.rng.pick(&["1n", "0n", "-1n"])).to_owned();
        }
        (*self.rng.pick(LITERALS)).to_owned()
    }

    fn assignment(&mut self, d: usize) -> String {
        let op = *self.rng.pick(ASSIGN_OPS);
        let value = self.expr_at(d);
        if self.rng.chance(30)
            && let Some(object) = self.pick_visible(|kind| matches!(kind, Kind::Object(_)))
        {
            let prop = *self.rng.pick(PROPS);
            return format!("({object}.{prop} {op} {value})");
        }
        match self.pick_visible(|kind| kind == Kind::Mutable) {
            Some(target) => format!("({target} {op} {value})"),
            None => value,
        }
    }

    fn update(&mut self) -> String {
        let op = *self.rng.pick(&["++", "--"]);
        let target = if self.rng.chance(30)
            && let Some(object) = self.pick_visible(|kind| matches!(kind, Kind::Object(_)))
        {
            format!("{object}.{}", self.rng.pick(PROPS))
        } else if let Some(name) = self.pick_visible(|kind| kind == Kind::Mutable) {
            name
        } else {
            return self.leaf();
        };
        if self.rng.chance(50) {
            format!("({op}{target})")
        } else {
            format!("({target}{op})")
        }
    }

    fn args(&mut self, d: usize, count: usize) -> String {
        let mut args: Vec<String> = (0..count).map(|_| self.expr_at(d)).collect();
        if self.rng.chance(10) {
            let spread = self.array_literal(d);
            args.push(format!("...{spread}"));
        }
        args.join(", ")
    }

    fn call(&mut self, d: usize) -> String {
        let Some((callee, kind)) = self.pick_binding(|kind| matches!(kind, Kind::Function(_)))
        else {
            return self.member(d);
        };
        let Kind::Function(params) = kind else {
            unreachable!()
        };
        let count = match self.rng.below(4) {
            0 => params.saturating_sub(1),
            1 => params + 1,
            _ => params,
        };
        let args = self.args(d, count);
        format!("{callee}({args})")
    }

    fn member(&mut self, d: usize) -> String {
        if self.rng.chance(30)
            && let Some(array) = self.pick_visible(|kind| kind == Kind::Array)
        {
            return match self.rng.below(5) {
                0 => format!("{array}.length"),
                1 => format!("{array}[{}]", self.rng.below(3)),
                2 => {
                    let value = self.expr_at(d);
                    format!("{array}.push({value})")
                }
                3 => format!("{array}.join()"),
                _ => {
                    let value = self.expr_at(d);
                    format!("{array}.indexOf({value})")
                }
            };
        }
        let Some((object, kind)) = self.pick_binding(|kind| matches!(kind, Kind::Object(_))) else {
            return self.leaf();
        };
        let prop = *self.rng.pick(PROPS);
        match self.rng.below(7) {
            0 => format!("{object}[\"{prop}\"]"),
            1 => format!("{object}?.{prop}"),
            2 => format!("{object}.g"),
            3 | 4 if kind == Kind::Object(true) => {
                let arg = self.expr_at(d);
                if self.rng.chance(20) {
                    format!("(0, {object}.m)({arg})")
                } else {
                    format!("{object}.m({arg})")
                }
            }
            5 => format!("{object}.{prop}?.x"),
            _ => format!("{object}.{prop}"),
        }
    }

    fn iife(&mut self, d: usize) -> String {
        let param = self.fresh("p");
        let arg = self.expr_at(d);
        self.scopes.push(Scope::default());
        self.declare(&param, Kind::Mutable);
        let arrow = self.rng.chance(50);
        let kind = if arrow { FnKind::Arrow } else { FnKind::Normal };
        self.functions.push(FnCtx::new(kind));
        let body = self.expr_at(d);
        let extra = self.expr_at(d);
        self.functions.pop();
        self.scopes.pop();
        let tag = self.fresh("I");
        if arrow {
            format!("(({param}) => (console.log(\"{tag}\", {extra}), {body}))({arg})")
        } else {
            format!(
                "(function ({param}) {{ console.log(\"{tag}\", {extra}); return {body}; }})({arg})"
            )
        }
    }

    fn object_literal(&mut self, d: usize) -> String {
        self.object_literal_with_method(d).0
    }

    /// Returns an object literal and whether it has method `m`.
    fn object_literal_with_method(&mut self, d: usize) -> (String, bool) {
        let mut parts = Vec::new();
        let mut has_method = false;
        for prop in PROPS {
            if self.rng.chance(60) {
                let value = self.expr_at(d + 1);
                if self.rng.chance(15) {
                    parts.push(format!("[\"{prop}\"]: {value}"));
                } else {
                    parts.push(format!("{prop}: {value}"));
                }
            }
        }
        if self.rng.chance(40) {
            let tag = self.fresh("G");
            self.functions.push(FnCtx::new(FnKind::Method));
            let value = self.expr_at(d + 1);
            self.functions.pop();
            parts.push(format!(
                "get g() {{ if (fuel-- <= 0) return 0; console.log(\"{tag}\"); return {value}; }}"
            ));
        }
        if self.rng.chance(50) {
            self.scopes.push(Scope::default());
            self.declare("y", Kind::Mutable);
            self.functions.push(FnCtx::new(FnKind::Method));
            let value = self.expr_at(d + 1);
            let this_value = if self.rng.chance(50) {
                format!("this.{} + ", self.rng.pick(PROPS))
            } else {
                String::new()
            };
            self.functions.pop();
            self.scopes.pop();
            parts.push(format!(
                "m(y) {{ if (fuel-- <= 0) return 0; return {this_value}{value}; }}"
            ));
            has_method = true;
        }
        if self.rng.chance(10)
            && let Some((other, kind)) = self.pick_binding(|kind| matches!(kind, Kind::Object(_)))
        {
            // V8 orders accessors after the data properties in an object
            // literal that starts with a spread, so keep the spread last.
            parts.push(format!("...{other}"));
            has_method |= kind == Kind::Object(true);
        }
        (format!("{{ {} }}", parts.join(", ")), has_method)
    }

    fn array_literal(&mut self, d: usize) -> String {
        let count = self.rng.below(4);
        let mut items: Vec<String> = (0..count).map(|_| self.expr_at(d + 1)).collect();
        if self.rng.chance(10) {
            items.push(String::new());
        }
        format!("[{}]", items.join(", "))
    }

    fn value_of_object(&mut self, d: usize) -> String {
        let tag = self.fresh("V");
        self.functions.push(FnCtx::new(FnKind::Method));
        let value = self.expr_at(d);
        self.functions.pop();
        let method = if self.rng.chance(70) {
            "valueOf"
        } else {
            "toString"
        };
        format!(
            "{{ {method}() {{ if (fuel-- <= 0) return 0; console.log(\"{tag}\"); return {value}; }} }}"
        )
    }

    fn builtin(&mut self, d: usize) -> String {
        let a = self.expr_at(d);
        match self.rng.below(16) {
            0 => {
                let b = self.expr_at(d);
                format!("Math.max({a}, {b})")
            }
            1 => {
                let b = self.expr_at(d);
                format!("Math.min({a}, {b})")
            }
            2 => format!("Math.floor({a})"),
            3 => format!("Math.abs({a})"),
            4 => format!("String({a})"),
            5 => format!("Number({a})"),
            6 => format!("Boolean({a})"),
            7 => format!("parseInt({a})"),
            8 => format!("isNaN({a})"),
            9 => {
                let b = self.expr_at(d);
                format!("[{a}, {b}].join(\"\")")
            }
            10 => format!("\"abc\".indexOf({a})"),
            11 => format!("String({a}).length"),
            12 => format!("JSON.stringify({a})"),
            13 => format!("Object.keys({{ ...{a} }}).length"),
            14 => format!("\"abc\".charAt({a})"),
            _ => format!("[{a}].concat([1]).length"),
        }
    }

    fn new_expr(&mut self, d: usize) -> String {
        let Some((cls, kind)) = self.pick_binding(|kind| matches!(kind, Kind::Class(_))) else {
            return self.object_literal(d);
        };
        let arg = self.expr_at(d);
        match self.rng.below(4) {
            0 if kind == Kind::Class(true) => {
                let value = self.expr_at(d);
                format!("new {cls}({arg}).m({value})")
            }
            1 => format!("new {cls}({arg}).foo"),
            2 => format!("{cls}.s"),
            _ => format!("new {cls}({arg})"),
        }
    }

    /// Expressions that depend on the enclosing function.
    fn context_expr(&mut self, d: usize) -> String {
        match self.fn_kind() {
            FnKind::Async => {
                let value = self.expr_at(d);
                format!("(await {value})")
            }
            FnKind::Generator => {
                let value = self.expr_at(d);
                format!("(yield {value})")
            }
            FnKind::Method => format!("this.{}", self.rng.pick(PROPS)),
            _ if self.has_arguments() => {
                if self.rng.chance(50) {
                    "arguments.length".to_owned()
                } else {
                    format!("arguments[{}]", self.rng.below(3))
                }
            }
            _ => self.leaf(),
        }
    }

    fn destructuring(&mut self, d: usize) -> String {
        let targets = self.visible(|kind| kind == Kind::Mutable);
        if targets.is_empty() {
            return self.leaf();
        }
        let first = self.rng.pick(&targets).clone();
        let second = self.rng.pick(&targets).clone();
        if self.rng.chance(50) || first == second {
            let value = self.expr_at(d);
            let default = self.leaf();
            format!("({{ a: {first} = {default} }} = {{ a: {value} }})")
        } else {
            let a = self.expr_at(d);
            let b = self.expr_at(d);
            format!("([{first}, {second}] = [{a}, {b}])")
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use super::generate;
    use crate::oracle::parse;

    #[test]
    fn deterministic() {
        assert_eq!(generate(7).code, generate(7).code);
        assert_ne!(generate(7).code, generate(8).code);
    }

    #[test]
    fn valid_programs() {
        for seed in 0..300 {
            let program = generate(seed);
            let allocator = Allocator::new();
            if let Err(error) = parse(&allocator, &program.code, program.source_type) {
                panic!("seed {seed}: {error}");
            }
        }
    }
}
