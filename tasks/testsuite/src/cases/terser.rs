use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};
use swc_core::ecma::minifier::option::terser::TerserCompressorOptions;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, Expr, GetSpan, Lang, NodeKind, PropertyKey, SourceType, Stmt, UnaryOperator,
};
use swc_next_ecma_minifier::MinifierOptions;
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};

use crate::cases::{
    Case, ExecMode, MinifierExecCase, fixtures,
    terser_options::{
        has_purity_annotation, minifier_options, parse_config_value, parse_mangle_value,
        with_mangle,
    },
};

/// Upstream Terser compress fixtures (`fixtures/terser/test/compress/*.js`).
#[derive(Debug)]
pub struct TerserMinifierCase {
    path: PathBuf,
    name: String,
    input: String,
    prelude: Option<String>,
    options: MinifierOptions,
    source_type: SourceType,
    exec_mode: Option<ExecMode>,
}

impl TerserMinifierCase {
    fn try_read() -> io::Result<Vec<Self>> {
        let dir = fixtures().join("terser/test/compress");
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)?
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                (path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("js"))
                    .then_some(path)
            })
            .collect();
        files.sort();

        let mut cases = Vec::new();
        for file in files {
            let source = fs::read_to_string(&file)?;
            let stem = file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            parse_compress_file(&file, stem, &source, &mut cases);
        }
        Ok(cases)
    }
}

fn parse_compress_file(file: &Path, stem: &str, source: &str, out: &mut Vec<TerserMinifierCase>) {
    // Split into individual top-level `<name>: { ... }` blocks so a syntax error
    // in one test (such as `bad_input` or `import`/`export` inside a block)
    // does not prevent the rest of the file from being parsed.
    for block_src in split_top_level_blocks(source) {
        parse_compress_block(file, stem, block_src, out);
    }
}

fn split_top_level_blocks(source: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut current_start: Option<usize> = None;
    let mut in_block_comment = false;
    let mut offset = 0;

    for line in source.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();

        if current_start.is_none() {
            let mut rest = line.trim();
            if in_block_comment {
                let Some(end) = rest.find("*/") else {
                    continue;
                };
                in_block_comment = false;
                rest = rest[end + 2..].trim_start();
            }
            while let Some(after_open) = rest.strip_prefix("/*") {
                let Some(end) = after_open.find("*/") else {
                    in_block_comment = true;
                    rest = "";
                    break;
                };
                rest = after_open[end + 2..].trim_start();
            }
            if !in_block_comment && is_block_header(rest) {
                current_start = Some(line_start);
            }
        } else if line.starts_with('}')
            && let Some(start) = current_start.take()
        {
            blocks.push(&source[start..offset]);
        }
    }

    if let Some(start) = current_start {
        blocks.push(&source[start..]);
    }
    blocks
}

fn is_block_header(line: &str) -> bool {
    let Some(rest) = line.strip_suffix('{') else {
        return false;
    };
    let Some(ident) = rest.trim_end().strip_suffix(':') else {
        return false;
    };
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn parse_compress_block(file: &Path, stem: &str, source: &str, out: &mut Vec<TerserMinifierCase>) {
    let allocator = Allocator::new();
    let parsed = Parser::init(
        &allocator,
        source,
        ParserOptions {
            source_type: SourceType::Script,
            lang: Lang::Js,
            ..ParserOptions::default()
        },
        NoTokenParserConfig,
    )
    .parse();

    // SAFETY: `parsed.ast` is owned locally and not mutated while reading.
    let ast = unsafe { parsed.ast.ast() };
    let program = ast.root_program();

    for stmt_id in program.body(ast).iter() {
        let stmt = ast.get_node_in_sub_range(stmt_id);
        let Some(labeled) = stmt.as_labeled_statement(ast) else {
            continue;
        };
        let test_name = ast.get_utf8(labeled.label(ast).name(ast)).to_owned();
        let Some(block) = labeled.body(ast).as_block_statement(ast) else {
            continue;
        };

        let mut config = TerserCompressorOptions {
            defaults: false,
            ..TerserCompressorOptions::default()
        };
        let mut mangle = None;
        let mut input: Option<String> = None;
        let mut prelude: Option<String> = None;
        let mut has_expect_stdout = false;
        let mut has_bad_input = false;
        let mut has_global_defs = false;

        for inner_id in block.body(ast).iter() {
            let inner = ast.get_node_in_sub_range(inner_id);
            if let Some(expr_stmt) = inner.as_expression_statement(ast)
                && let Some(assign) = expr_stmt.expression(ast).as_assignment_expression(ast)
                && let Some(ident) = assign
                    .left(ast)
                    .as_simple_assignment_target(ast)
                    .and_then(|s| s.as_identifier_reference(ast))
            {
                let key = ast.get_utf8(ident.name(ast));
                if let Some(value) = expr_to_json(ast, assign.right(ast)) {
                    match key {
                        "options" => {
                            has_global_defs = value
                                .as_object()
                                .is_some_and(|obj| obj.contains_key("global_defs"));
                            config = parse_config_value(value);
                        }
                        "mangle" => {
                            mangle = parse_mangle_value(value);
                        }
                        _ => {}
                    }
                }
                continue;
            }

            let Some(section) = inner.as_labeled_statement(ast) else {
                continue;
            };
            let label = ast.get_utf8(section.label(ast).name(ast));
            let body = section.body(ast);
            match label {
                "input" => {
                    input = extract_code_section(ast, source, body);
                }
                "bad_input" => {
                    has_bad_input = true;
                }
                "prepend_code" => {
                    prelude = extract_string_stmt(ast, body);
                }
                "expect_stdout" => {
                    has_expect_stdout = is_stdout_expectation(ast, body);
                }
                _ => {}
            }
        }

        if has_bad_input {
            continue;
        }
        let Some(input) = input else {
            continue;
        };

        let source_type = if config.module {
            SourceType::Module
        } else {
            SourceType::Unambiguous
        };
        let skip_exec =
            config.ie8 || config.drop_console || has_global_defs || has_purity_annotation(&input);
        let options = with_mangle(minifier_options(config), mangle);

        let exec_mode = if skip_exec || !has_expect_stdout {
            None
        } else {
            Some(ExecMode::Stdout)
        };

        out.push(TerserMinifierCase {
            path: PathBuf::from(format!("{}#{test_name}", file.display())),
            name: format!("{stem}/{test_name}"),
            input,
            prelude,
            options,
            source_type,
            exec_mode,
        });
    }
}

fn extract_code_section(ast: &Ast<'_>, source: &str, stmt: Stmt) -> Option<String> {
    if let Some(block) = stmt.as_block_statement(ast) {
        let span = block.span(ast);
        let start = (span.start as usize).checked_add(1)?;
        let end = (span.end as usize).checked_sub(1)?;
        if start <= end && end <= source.len() {
            return Some(source[start..end].to_owned());
        }
    }
    extract_string_stmt(ast, stmt)
}

fn extract_string_stmt(ast: &Ast<'_>, stmt: Stmt) -> Option<String> {
    let expr = stmt.as_expression_statement(ast)?.expression(ast);
    extract_string_expr(ast, expr)
}

fn extract_string_expr(ast: &Ast<'_>, expr: Expr) -> Option<String> {
    if let Some(lit) = expr.as_string_literal(ast) {
        return Some(ast.get_wtf8(lit.value(ast)).to_string_lossy().into_owned());
    }
    if let Some(tpl) = expr.as_template_literal(ast)
        && tpl.expressions(ast).is_empty()
        && tpl.quasis(ast).len() == 1
    {
        let quasi_id = tpl.quasis(ast).iter().next()?;
        let quasi = ast.get_node_in_sub_range(quasi_id);
        let cooked = quasi.cooked(ast);
        return Some(ast.get_wtf8(cooked).to_string_lossy().into_owned());
    }
    None
}

fn is_stdout_expectation(ast: &Ast<'_>, stmt: Stmt) -> bool {
    let Some(expr) = stmt.as_expression_statement(ast).map(|s| s.expression(ast)) else {
        return false;
    };
    match ast.node_kind(expr.node_id()) {
        NodeKind::BooleanLiteral => expr
            .as_boolean_literal(ast)
            .is_some_and(|lit| lit.value(ast)),
        NodeKind::StringLiteral | NodeKind::TemplateLiteral => true,
        NodeKind::ArrayExpression => true,
        _ => false,
    }
}

fn expr_to_json(ast: &Ast<'_>, expr: Expr) -> Option<Value> {
    match ast.node_kind(expr.node_id()) {
        NodeKind::NullLiteral => Some(Value::Null),
        NodeKind::BooleanLiteral => Some(Value::Bool(expr.as_boolean_literal(ast)?.value(ast))),
        NodeKind::NumericLiteral => {
            let value = expr.as_numeric_literal(ast)?.value(ast);
            if value.fract() == 0.0 && value >= 0.0 && value <= u64::MAX as f64 {
                Some(Value::Number((value as u64).into()))
            } else {
                serde_json::Number::from_f64(value).map(Value::Number)
            }
        }
        NodeKind::StringLiteral | NodeKind::TemplateLiteral => {
            extract_string_expr(ast, expr).map(Value::String)
        }
        NodeKind::UnaryExpression => {
            let unary = expr.as_unary_expression(ast)?;
            match unary.operator(ast) {
                UnaryOperator::Negate => {
                    let n = unary.argument(ast).as_numeric_literal(ast)?.value(ast);
                    serde_json::Number::from_f64(-n).map(Value::Number)
                }
                UnaryOperator::Positive => {
                    let n = unary.argument(ast).as_numeric_literal(ast)?.value(ast);
                    serde_json::Number::from_f64(n).map(Value::Number)
                }
                UnaryOperator::LogicalNot => {
                    let v = expr_to_json(ast, unary.argument(ast))?;
                    let truthy = match v {
                        Value::Bool(b) => b,
                        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
                        Value::String(s) => !s.is_empty(),
                        Value::Null => false,
                        _ => true,
                    };
                    Some(Value::Bool(!truthy))
                }
                _ => None,
            }
        }
        NodeKind::ArrayExpression => {
            let array = expr.as_array_expression(ast)?;
            let mut items = Vec::new();
            for elem_id in array.elements(ast).iter() {
                if let Some(elem) = ast.get_node_in_sub_range(elem_id)
                    && let Some(elem_expr) = elem.as_expr(ast)
                    && let Some(val) = expr_to_json(ast, elem_expr)
                {
                    items.push(val);
                }
            }
            Some(Value::Array(items))
        }
        NodeKind::ObjectExpression => {
            let object = expr.as_object_expression(ast)?;
            let mut map = Map::new();
            for prop_id in object.properties(ast).iter() {
                let prop = ast.get_node_in_sub_range(prop_id);
                let Some(prop) = prop.as_object_property(ast) else {
                    continue;
                };
                let Some(key) = property_key_name(ast, prop.key(ast)) else {
                    continue;
                };
                if let Some(val) = expr_to_json(ast, prop.value(ast)) {
                    map.insert(key, val);
                }
            }
            Some(Value::Object(map))
        }
        _ => None,
    }
}

fn property_key_name(ast: &Ast<'_>, key: PropertyKey) -> Option<String> {
    if let Some(ident) = key.as_identifier_name(ast) {
        return Some(ast.get_utf8(ident.name(ast)).to_owned());
    }
    key.as_expr(ast)
        .and_then(|expr| extract_string_expr(ast, expr))
}

impl Case for TerserMinifierCase {
    const NAME: &'static str = "terser";

    fn read() -> Vec<Self> {
        Self::try_read().unwrap()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn code(&self) -> &str {
        &self.input
    }

    fn source_type(&self) -> SourceType {
        self.source_type
    }

    fn lang(&self) -> Lang {
        Lang::Js
    }

    fn expects_error(&self) -> bool {
        false
    }
}

impl MinifierExecCase for TerserMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.options.clone()
    }

    fn exec_mode(&self) -> Option<ExecMode> {
        self.exec_mode
    }

    fn exec_prelude(&self) -> Option<String> {
        self.prelude.clone()
    }
}
