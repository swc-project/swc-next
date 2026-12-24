use std::borrow::Cow;

use arrayvec::ArrayVec;
use memchr::{memchr, memchr3};
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{brand::Brand, *};

use crate::operator::{BinaryFrame, Binaryish, BinaryishOperator, ExprContext, OperatorCode};
use crate::util::{
    next_code_point, push_code_point_escape, push_u16_escape, quote_into, quote_template_body_into,
    try_push_clean_double_quoted,
};

use crate::{
    RawSourceMap, SourceMap,
    sourcemap::{
        ChunkBuilder, NameKind, generate_line_offset_tables, make_chunk_builder,
        make_raw_chunk_builder,
    },
};

#[derive(Debug, Default, Clone, Copy, Eq, Hash, PartialEq)]
pub enum NumberFormat {
    #[default]
    Preserve,
    Decimal,
    Binary,
    Octal,
    Hexadecimal {
        lowercase: bool,
    },
}

/// Which comments to emit.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Comments {
    /// Print ordinary source comments. Defaults to `true`.
    pub normal: bool,
    /// Print legal comments (see [`Comment::is_legal`]). Defaults to `true`.
    pub legal: bool,
    /// Print optimizer annotations (see [`Comment::is_annotation`]), including
    /// `pure` flags on calls, `new` expressions, and tagged templates.
    /// Defaults to `true`.
    pub annotations: bool,
}

impl Comments {
    /// Strip all comments, including legal notices and optimizer annotations.
    pub const fn none() -> Self {
        Self {
            normal: false,
            legal: false,
            annotations: false,
        }
    }

    /// Print all comments, including ordinary comments, legal notices, and
    /// optimizer annotations.
    pub const fn all() -> Self {
        Self {
            normal: true,
            legal: true,
            annotations: true,
        }
    }

    /// Print legal comments only (see [`Comment::is_legal`]).
    pub const fn legal() -> Self {
        Self {
            normal: false,
            legal: true,
            annotations: false,
        }
    }

    /// Print optimizer annotations only (see [`Comment::is_annotation`]).
    pub const fn annotations() -> Self {
        Self {
            normal: false,
            legal: false,
            annotations: true,
        }
    }

    /// Returns `true` when no comment category is enabled.
    pub const fn is_none(self) -> bool {
        !self.normal && !self.legal && !self.annotations
    }
}

impl Default for Comments {
    fn default() -> Self {
        Self::all()
    }
}

/// Code generation options.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Options {
    /// Escape non-ASCII characters in strings, templates, identifiers, and
    /// regular expressions. Defaults to `false`.
    pub ascii_only: bool,
    /// Escape closing script tags in strings, JSX text, untagged templates,
    /// template literal types, comments, and hashbangs. Also prevent them from
    /// forming across token boundaries. Defaults to `false`.
    /// Tagged template raw text and regular expression bodies are preserved.
    /// Arbitrary output may still need processing before being embedded in HTML.
    pub inline_script: bool,
    /// Print compact output without unnecessary whitespace or newlines.
    /// Defaults to `false`.
    pub minify: bool,
    /// Numeric literal formatting strategy. Defaults to [`NumberFormat::Preserve`].
    pub number_format: NumberFormat,
    /// Source file path used when generating a source map. When `None`, no
    /// source map is generated. Defaults to `None`.
    pub source_map_path: Option<String>,
    /// Which comments to print. Defaults to [`Comments::all`].
    pub comments: Comments,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            ascii_only: false,
            inline_script: false,
            minify: false,
            number_format: NumberFormat::Preserve,
            source_map_path: None,
            comments: Comments::all(),
        }
    }
}

pub struct GenerateResult<M = SourceMap> {
    pub code: String,
    pub map: Option<M>,
}

const INFINITY_LITERAL: &str = "1e999";

const DIGIT_PAIRS: &[u8; 200] = b"\
    0001020304050607080910111213141516171819\
    2021222324252627282930313233343536373839\
    4041424344454647484950515253545556575859\
    6061626364656667686970717273747576777879\
    8081828384858687888990919293949596979899";

fn radix_integer_parts(value: f64, bits_per_digit: u32) -> Option<(u64, usize)> {
    debug_assert!(value.is_finite());
    debug_assert!(!value.is_sign_negative());
    debug_assert!(matches!(bits_per_digit, 1 | 3 | 4));

    if value == 0.0 {
        return Some((0, 0));
    }

    const FRACTION_BITS: u32 = 52;
    const EXPONENT_BIAS: i32 = 1023;
    const FRACTION_MASK: u64 = (1_u64 << FRACTION_BITS) - 1;

    let bits = value.to_bits();
    let biased_exponent = ((bits >> FRACTION_BITS) & 0x7ff) as i32;
    if biased_exponent == 0 {
        // Every non-zero subnormal is smaller than one and therefore non-integral.
        return None;
    }

    let significand = (1_u64 << FRACTION_BITS) | (bits & FRACTION_MASK);
    let binary_shift = biased_exponent - EXPONENT_BIAS - FRACTION_BITS as i32;
    if binary_shift < 0 {
        let right_shift = (-binary_shift) as u32;
        if right_shift >= u64::BITS {
            return None;
        }
        let discarded_mask = (1_u64 << right_shift) - 1;
        if significand & discarded_mask != 0 {
            return None;
        }
        return Some((significand >> right_shift, 0));
    }

    let binary_shift = binary_shift as u32;
    let trailing_zero_digits = (binary_shift / bits_per_digit) as usize;
    let remaining_shift = binary_shift % bits_per_digit;
    Some((significand << remaining_shift, trailing_zero_digits))
}

fn parse_small_int(bytes: &[u8]) -> i32 {
    let was_negative = bytes[0] == b'-';
    let bytes = if was_negative { &bytes[1..] } else { bytes };

    // Parse without error checking. These integers are floating-point
    // exponents, so they never get large enough to overflow.
    let mut n = 0;
    for &byte in bytes {
        n = n * 10 + i32::from(byte - b'0');
    }
    if was_negative { -n } else { n }
}

struct Printer<'ast, 'a> {
    ast: &'ast Ast<'a>,
    options: Options,
    js: Vec<u8>,
    comments: &'ast [Comment],
    binary_stack: Vec<BinaryFrame>,
    builder: Option<Box<ChunkBuilder<'a>>>,
    next_comment: usize,
    next_comment_end: u32,
    check_ident_ascii: bool,
    needs_column_scan: bool,
    indent: usize,
    print_next_indent_as_space: bool,
    needs_semicolon: bool,

    // Byte offsets used to detect expression contexts where otherwise-valid
    // syntax must be parenthesized.
    stmt_start: usize,
    export_default_start: usize,
    heritage_start: usize,
    arrow_expr_start: usize,
    for_of_init_start: usize,
    for_init_start: usize,

    // State used to keep neighboring tokens lexically separate.
    prev_op_end: usize,
    prev_op: Option<OperatorCode>,
    need_space_before_dot: usize,
    prev_token_end_requiring_space: usize,
    forbid_in: bool,
    int_to_bytes_buffer: [u8; 64],
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TsTypePrecedence {
    Lowest,
    Function,
    Conditional,
    Union,
    Intersection,
    TypeOperator,
    Postfix,
}

enum TsTypeList {
    Union(TsUnionType),
    Intersection(TsIntersectionType),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TsTypeContext {
    Default,
    // Conditional extends clauses and infer constraints accept function types
    // but not bare conditional types. Direct infer constraints consume `extends`.
    ExtendsClause,
    // Function returns allow conditional types again, so a constrained infer
    // needs grouping before the enclosing conditional's `?`.
    BeforeConditionalQuestion,
}

impl TsTypeContext {
    fn inside_group(self, grouped: bool) -> Self {
        if grouped { Self::Default } else { self }
    }

    fn function_return(self, grouped: bool) -> Self {
        match self.inside_group(grouped) {
            Self::Default => Self::Default,
            Self::ExtendsClause | Self::BeforeConditionalQuestion => {
                Self::BeforeConditionalQuestion
            }
        }
    }
}

/// Prints an AST without exposing its unbranded handles.
pub fn generate<'a>(tree: &'a AstCtx<'a>, options: Options) -> GenerateResult<SourceMap<&'a str>> {
    // SAFETY: The printer only reads handles obtained from this AST.
    let ast = unsafe { tree.ast() };
    let comments = ast.comments();
    let mut printer = Printer::init(ast, comments, ast.source().len(), options, false);
    printer.print_program(ast.root_program());
    printer.finish()
}

/// Prints an AST and returns structured source map mappings without VLQ encoding.
///
/// When [`Options::source_map_path`] is `None`, returns `map: None`.
pub fn generate_with_raw_source_map<'a>(
    tree: &'a AstCtx<'a>,
    options: Options,
) -> GenerateResult<RawSourceMap<&'a str>> {
    // SAFETY: The printer only reads handles obtained from this AST.
    let ast = unsafe { tree.ast() };
    let comments = ast.comments();
    let mut printer = Printer::init(ast, comments, ast.source().len(), options, true);
    printer.print_program(ast.root_program());
    printer.finish_raw()
}

/// Prints one expression of an AST.
///
/// The code contains only `expr`, printed at the lowest precedence, so the
/// printer adds no outer parentheses. A parenthesized expression node keeps its
/// parentheses; parse with `preserve_parens: false` to remove them. The source
/// map contains only the mappings of `expr`, and its generated positions start
/// at the start of the code. To build the source map, each call scans the whole
/// source of `ast`, as [`generate`] does.
///
/// Only the comments inside `expr` and the leading comments attached to it are
/// printed. Comments after `expr` are left out, also inside removed
/// parentheses. The comments are selected by the span of `expr`, so a
/// synthesized `expr` with a dummy span gets no source comments. Annotations
/// stored on nodes, such as the pure flag of a call, are still printed. To find
/// the leading comments, each call scans the comments before `expr`.
///
/// Get `ast` and `expr` from the same branded scope, for example from
/// [`AstCtx::with`]:
///
/// ```
/// use swc_next_allocator::Allocator;
/// use swc_next_ecma_codegen::{Options, generate_expression};
/// use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParseOptions, Parser};
///
/// let allocator = Allocator::new();
/// let source = "x = a + b;";
/// let parse_options = ParseOptions::default();
/// let parsed = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
/// let options = Options {
///     source_map_path: Some("input.js".into()),
///     ..Options::default()
/// };
/// let generated = parsed.ast.with(|ast| {
///     let statement = ast.root_program().body(ast).get_node(ast, 0).unwrap();
///     let expression = statement.as_expression_statement(ast).unwrap().expression(ast);
///     let right = expression.as_assignment_expression(ast).unwrap().right(ast);
///     generate_expression(ast, right, options)
/// });
/// assert_eq!(generated.code, "a + b");
/// assert_eq!(generated.map.unwrap().sources, ["input.js"]);
/// ```
///
/// A handle from another AST does not compile:
///
/// ```compile_fail,E0521
/// use swc_next_allocator::Allocator;
/// use swc_next_ecma_ast::AstCtx;
/// use swc_next_ecma_codegen::{Options, generate_expression};
///
/// let allocator = Allocator::new();
/// let a = AstCtx::new("", &allocator);
/// let b = AstCtx::new("", &allocator);
/// a.with(|ast_a| {
///     let expr = ast_a.root_expression();
///     b.with(|ast_b| {
///         generate_expression(ast_b, expr, Options::default());
///     });
/// });
/// ```
pub fn generate_expression<'a, 'id>(
    ast: &Ast<'a, Brand<'id>>,
    expr: Expr<Brand<'id>>,
    options: Options,
) -> GenerateResult<SourceMap<&'a str>> {
    // SAFETY: Both types differ from `Ast<'a>` and `Expr` only in the brand.
    // The shared brand `'id` proves that `expr` belongs to `ast`, and the
    // printer only reads handles obtained from this AST.
    let (ast, expr) = unsafe {
        (
            &*std::ptr::from_ref(ast).cast::<Ast<'a>>(),
            Expr::from_node_id_unchecked(expr.node_id().into_raw()),
        )
    };
    let span = expr.span(ast);
    let comments = expression_comments(ast.comments(), span);
    let output_len = span.end.saturating_sub(span.start) as usize;
    let mut printer = Printer::init(ast, &comments, output_len, options, false);
    printer.print_expr(expr, Precedence::Lowest);
    // Print the comments that no node printer consumed, as an expression
    // statement does.
    printer.print_comments_before(span.end, false, true);
    // Nothing follows the expression, so drop the space after a block comment.
    if printer.js.last() == Some(&b' ') {
        printer.js.pop();
        printer.needs_column_scan = true;
    }
    printer.finish()
}

/// Returns the comments inside `span` and the leading comments before it that
/// are attached to a token inside it.
fn expression_comments(comments: &[Comment], span: Span) -> Cow<'_, [Comment]> {
    let end = comments.partition_point(|comment| comment.span.end <= span.end);
    let inner_start = comments[..end].partition_point(|comment| comment.span.end <= span.start);
    // Select the leading comments by attachment. The parser and transforms
    // attach a leading comment to the expression across removed parentheses
    // and erased syntax, which can hold other comments.
    let is_attached = |comment: &Comment| {
        comment.position == CommentPosition::Leading
            && (span.start..span.end).contains(&comment.attached_to)
    };
    let leading = &comments[..inner_start];
    let start = leading.iter().position(is_attached).unwrap_or(inner_start);
    if leading[start..].iter().all(is_attached) {
        return Cow::Borrowed(&comments[start..end]);
    }
    leading[start..]
        .iter()
        .filter(|comment| is_attached(comment))
        .chain(&comments[inner_start..end])
        .copied()
        .collect()
}

fn finish_result<M>(js: Vec<u8>, map: Option<M>) -> GenerateResult<M> {
    debug_assert!(std::str::from_utf8(&js).is_ok());
    // SAFETY: Every write to `js` appends valid UTF-8 (`&str`, ASCII bytes,
    // `quote_into` which escapes lone UTF-16 surrogates from WTF-8, or UTF-8
    // slices split only at ASCII or U+2028/U+2029 boundaries), and every
    // removal pops or removes an ASCII byte (`b' '` or `b'`'`).
    let code = unsafe { String::from_utf8_unchecked(js) };

    GenerateResult { code, map }
}

impl<'ast, 'a> Printer<'ast, 'a> {
    fn init(
        ast: &'ast Ast<'a>,
        comments: &'ast [Comment],
        output_len: usize,
        options: Options,
        raw_source_map: bool,
    ) -> Self {
        let has_source_map = options.source_map_path.is_some();
        let check_ident_ascii = options.ascii_only || has_source_map;
        let builder = if has_source_map {
            let source = ast.source();
            let line_offset_tables = generate_line_offset_tables(source.as_bytes());
            let builder = if raw_source_map {
                make_raw_chunk_builder(source, line_offset_tables, output_len)
            } else {
                make_chunk_builder(source, line_offset_tables, output_len)
            };
            Some(Box::new(builder))
        } else {
            None
        };
        let js_capacity = if options.minify {
            output_len
        } else {
            output_len.saturating_add(output_len >> 3)
        };
        let comments = if options.comments.is_none() {
            &[]
        } else {
            comments
        };
        debug_assert!(
            comments
                .windows(2)
                .all(|pair| pair[0].span.end <= pair[1].span.end),
            "attached comments must be ordered by span end"
        );
        let next_comment_end = comments
            .first()
            .map_or(u32::MAX, |comment| comment.span.end);
        Self {
            ast,
            options,
            js: Vec::with_capacity(js_capacity),
            comments,
            binary_stack: Vec::new(),
            builder,
            next_comment: 0,
            next_comment_end,
            check_ident_ascii,
            needs_column_scan: false,
            indent: 0,
            print_next_indent_as_space: false,
            needs_semicolon: false,
            stmt_start: usize::MAX,
            export_default_start: usize::MAX,
            heritage_start: usize::MAX,
            arrow_expr_start: usize::MAX,
            for_of_init_start: usize::MAX,
            for_init_start: usize::MAX,
            prev_op_end: usize::MAX,
            prev_op: None,
            need_space_before_dot: usize::MAX,
            prev_token_end_requiring_space: usize::MAX,
            forbid_in: false,
            int_to_bytes_buffer: [0; 64],
        }
    }

    /// Returns the printed code and source map.
    fn finish(self) -> GenerateResult<SourceMap<&'a str>> {
        let Self {
            options,
            js,
            builder,
            mut needs_column_scan,
            ..
        } = self;
        let map = if let (Some(path), Some(builder)) = (options.source_map_path, builder) {
            let chunk = builder.generate_chunk(js.as_slice(), &mut needs_column_scan);
            Some(chunk.finalize(path))
        } else {
            None
        };

        finish_result(js, map)
    }

    fn finish_raw(self) -> GenerateResult<RawSourceMap<&'a str>> {
        let Self {
            options,
            js,
            builder,
            mut needs_column_scan,
            ..
        } = self;
        let map = if let (Some(path), Some(builder)) = (options.source_map_path, builder) {
            Some(builder.generate_raw_source_map(path, js.as_slice(), &mut needs_column_scan))
        } else {
            None
        };

        finish_result(js, map)
    }

    #[inline]
    fn add_source_mapping(&mut self, span: Span) {
        if let Some(builder) = self.builder.as_deref_mut() {
            builder.add_source_mapping(span, &self.js, &mut self.needs_column_scan);
        }
    }

    #[inline]
    fn add_source_mapping_end(&mut self, span: Span, delta: u32) {
        if let Some(builder) = self.builder.as_deref_mut() {
            builder.add_source_mapping_at(
                span,
                span.end.saturating_sub(delta),
                &self.js,
                &mut self.needs_column_scan,
            );
        }
    }

    // Text inside a template or JSX child normally inherits its parent's
    // mapping. Stop that inheritance only for nonempty synthetic text.
    #[inline]
    fn mark_synthetic_text(&mut self, span: Span, text: &[u8]) {
        if let Some(builder) = self.builder.as_deref_mut()
            && !text.is_empty()
            && span.is_dummy()
        {
            builder.add_unmapped_source_mapping(&self.js, &mut self.needs_column_scan);
        }
    }

    #[inline]
    fn add_source_mapping_at(&mut self, span: Span, offset: u32) {
        if let Some(builder) = self.builder.as_deref_mut() {
            builder.add_source_mapping_at(span, offset, &self.js, &mut self.needs_column_scan);
        }
    }

    #[inline(always)]
    fn print(&mut self, text: &str) {
        debug_assert!(
            text.bytes().all(|b| b < 0x80 && b != b'\n' && b != b'\r'),
            "print() called with newline or non-ASCII: {text:?}"
        );
        self.js.extend_from_slice(text.as_bytes());
    }

    #[inline(always)]
    fn print_ascii_bytes(&mut self, text: impl AsRef<[u8]>) {
        let bytes = text.as_ref();
        debug_assert!(
            bytes.iter().all(|&b| b < 0x80 && b != b'\n' && b != b'\r'),
            "print_ascii_bytes() called with newline or non-ASCII: {:?}",
            String::from_utf8_lossy(bytes)
        );
        self.js.extend_from_slice(bytes);
    }

    #[inline]
    fn print_raw_bytes(&mut self, text: impl AsRef<[u8]>) {
        self.needs_column_scan = true;
        self.js.extend_from_slice(text.as_ref());
    }

    #[inline]
    fn print_hard_newline(&mut self) {
        self.js.push(b'\n');
        self.needs_column_scan = true;
    }

    #[inline]
    fn print_jsx_identifier(&mut self, name: &str) {
        if self.builder.is_some() && !name.is_ascii() {
            self.needs_column_scan = true;
        }
        self.js.extend_from_slice(name.as_bytes());
    }

    fn print_program(&mut self, program: Program) {
        if let Some(hashbang) = program.hashbang(self.ast) {
            self.print("#!");
            self.print_script_text(self.ast.get_utf8(hashbang.value(self.ast)).as_bytes());
            self.print_hard_newline();
        }
        for id in program.directives(self.ast).iter() {
            let directive = self.ast.get_node_in_sub_range(id);
            self.print_indent();
            self.print_directive(directive);
            self.print(";");
            self.print_newline();
            self.print_semicolon_if_needed();
        }
        for (index, id) in program.body(self.ast).iter().enumerate() {
            let statement = self.ast.get_node_in_sub_range(id);
            self.print_stmt_with_context(statement, index == 0);
            self.print_semicolon_if_needed();
        }
        let last_statement_end = program
            .body(self.ast)
            .last()
            .map(|id| self.ast.get_node_in_sub_range(id).span(self.ast).end)
            .or_else(|| {
                program
                    .directives(self.ast)
                    .last()
                    .map(|id| self.ast.get_node_in_sub_range(id).span(self.ast).end)
            })
            .unwrap_or(0);
        if !self.options.comments.is_none() {
            while let Some(comment) = self.comments.get(self.next_comment).copied() {
                // Interior comments belong to their node's printer. Keep legal
                // notices even when a node has not consumed them.
                let trailing = comment.span.start >= last_statement_end;
                self.print_comments_before(comment.span.end, true, trailing);
            }
        }
    }

    fn print_directive(&mut self, directive: Directive) {
        let expression = directive.expression(self.ast);
        let value = self.ast.get_wtf8(expression.value(self.ast));
        let raw = self.ast.get_utf8(expression.raw(self.ast));
        let raw_is_safe = !raw.is_empty()
            && (!self.options.inline_script
                || !raw
                    .as_bytes()
                    .windows(8)
                    .any(|text| text.eq_ignore_ascii_case(b"</script")));
        let has_escape = raw.as_bytes().contains(&b'\\');
        let keep_raw = !self.options.minify || has_escape;
        if keep_raw && raw_is_safe && (!self.options.ascii_only || raw.is_ascii()) {
            self.print_raw_bytes(raw);
            return;
        }
        if value == "use strict" && has_escape {
            // Re-encoding an escaped directive must not enable strict mode.
            self.print("\"use\\x20strict\"");
            return;
        }
        self.print_quoted(value, false);
    }

    #[inline]
    fn advance_comment(&mut self) {
        self.next_comment += 1;
        self.next_comment_end = self
            .comments
            .get(self.next_comment)
            .map_or(u32::MAX, |comment| comment.span.end);
    }

    #[inline]
    fn print_comments_before(&mut self, offset: u32, statement: bool, preserve_all: bool) {
        if self.next_comment_end <= offset {
            self.print_comments_before_slow(offset, statement, preserve_all);
        }
    }

    #[inline(never)]
    fn print_comments_before_slow(&mut self, offset: u32, statement: bool, preserve_all: bool) {
        while self.next_comment_end <= offset {
            let comment = self.comments[self.next_comment];
            self.advance_comment();
            let value = self
                .ast
                .get_utf8(comment.value(self.ast.source().as_bytes()))
                .as_bytes();
            let trimmed = value.trim_ascii();
            if comment.kind == CommentKind::Block && Comment::is_annotation_body(trimmed) {
                if preserve_all && self.options.comments.annotations {
                    if self.js.last().is_some_and(|&c| !c.is_ascii_whitespace()) {
                        self.print(" ");
                    }
                    self.print("/* ");
                    self.print_ascii_bytes(trimmed);
                    self.print(" */ ");
                }
                continue;
            }
            let keep_normal = preserve_all && self.options.comments.normal;
            let keep = if self.options.comments.legal == keep_normal {
                keep_normal
            } else if comment.is_legal(self.ast.source()) {
                self.options.comments.legal
            } else {
                keep_normal
            };
            if !keep {
                continue;
            }
            let comment_at_stmt_start = !statement && self.js.len() == self.stmt_start;
            if statement {
                if self.js.last().is_some_and(|&c| c != b'\n') {
                    self.print_newline();
                }
                self.print_indent();
            } else if self
                .js
                .last()
                .is_some_and(|&c| !c.is_ascii_whitespace() && (!self.options.minify || c == b'/'))
            {
                self.print(" ");
            }
            match comment.kind {
                CommentKind::Line => {
                    // In JSX, `<//` starts a closing tag instead of a line comment.
                    if self.js.last() == Some(&b'<') && self.ast.is_jsx() {
                        self.print(" ");
                    }
                    self.print("//");
                    self.print_script_text(value);
                    self.print_hard_newline();
                    if !statement {
                        self.print_indent();
                    }
                }
                CommentKind::Block => {
                    let has_line_terminator = self.print_indented_block_comment(value);
                    if statement || has_line_terminator || comment_at_stmt_start {
                        self.print_newline();
                    } else {
                        self.print_space();
                    }
                }
            }
        }
    }

    /// Prints a block comment and returns whether its value contains a line
    /// terminator.
    fn print_indented_block_comment(&mut self, value: &[u8]) -> bool {
        // Re-indent multi-line comments to match the surrounding statement.
        self.print("/*");
        let mut start = 0;
        let mut search = 0;
        while let Some(relative) = memchr3(b'\n', b'\r', 0xe2, &value[search..]) {
            let end = search + relative;
            let newline_width = match value[end] {
                b'\n' => 1,
                b'\r' => usize::from(value.get(end + 1) == Some(&b'\n')) + 1,
                0xe2 if value.get(end + 1) == Some(&0x80)
                    && matches!(value.get(end + 2), Some(0xa8 | 0xa9)) =>
                {
                    3
                }
                _ => {
                    search = end + 1;
                    continue;
                }
            };
            self.print_script_text(&value[start..end]);
            self.print_hard_newline();
            self.print_indent();
            start = end + newline_width;
            let whitespace_start = start;
            while value[start..]
                .first()
                .is_some_and(|c| c.is_ascii_whitespace())
            {
                start += 1;
            }
            if !self.options.minify
                || start != whitespace_start
                || value[start..].first() == Some(&b'*')
            {
                self.print(" ");
            }
            search = start;
        }
        self.print_script_text(&value[start..]);
        self.print("*/");
        // `start` only moves past a line terminator, so it is nonzero iff one was found.
        start != 0
    }

    fn print_script_text(&mut self, text: &[u8]) {
        self.needs_column_scan = true;
        if !self.options.inline_script {
            self.js.extend_from_slice(text);
            return;
        }

        let mut start = 0;
        let mut search = 0;
        let limit = text.len().saturating_sub(7);
        while search < limit {
            let Some(relative) = memchr(b'<', &text[search..limit]) else {
                break;
            };
            let index = search + relative;
            if text[index + 1] == b'/' && text[index + 2..index + 8].eq_ignore_ascii_case(b"script")
            {
                self.js.extend_from_slice(&text[start..index + 1]);
                self.print("\\");
                start = index + 1;
                search = index + 8;
            } else {
                search = index + 1;
            }
        }
        self.js.extend_from_slice(&text[start..]);
    }

    fn print_jsx_script_text(&mut self, text: &[u8]) {
        self.needs_column_scan = true;
        if !self.options.inline_script {
            self.js.extend_from_slice(text);
            return;
        }

        let mut start = 0;
        let mut search = 0;
        let limit = text.len().saturating_sub(7);
        while search < limit {
            let Some(relative) = memchr(b'<', &text[search..limit]) else {
                break;
            };
            let index = search + relative;
            if text[index + 1] == b'/' && text[index + 2..index + 8].eq_ignore_ascii_case(b"script")
            {
                self.js.extend_from_slice(&text[start..index]);
                self.print("&lt;");
                start = index + 1;
                search = index + 8;
            } else {
                search = index + 1;
            }
        }
        self.js.extend_from_slice(&text[start..]);
    }

    #[inline]
    fn print_attached_trailing_comments(&mut self, attached_to: u32) {
        if self.next_comment_end == u32::MAX || attached_to == 0 {
            return;
        }
        self.print_attached_trailing_comments_slow(attached_to);
    }

    #[cold]
    fn print_attached_trailing_comments_slow(&mut self, attached_to: u32) {
        let mut trim_trailing_space = false;
        while self.next_comment_end != u32::MAX {
            let comment = self.comments[self.next_comment];
            if comment.position != CommentPosition::Trailing || comment.attached_to != attached_to {
                break;
            }
            let len_before = self.js.len();
            self.print_comments_before_slow(comment.span.end, false, true);
            if self.js.len() > len_before {
                trim_trailing_space = comment.kind == CommentKind::Block
                    && !self.comment_has_line_terminator(comment);
            }
        }
        if trim_trailing_space && self.js.last() == Some(&b' ') {
            self.js.pop();
            self.needs_column_scan = true;
        }
    }

    fn discard_comments_before_trailing_comma(&mut self, close_offset: u32) {
        while self.next_comment_end <= close_offset {
            let comment = self.comments[self.next_comment];
            if self.options.comments.legal && comment.is_legal(self.ast.source()) {
                break;
            }
            if !self.ast.source()[comment.span.end as usize..close_offset as usize].contains(',') {
                break;
            }
            self.advance_comment();
        }
    }

    #[inline]
    fn should_print_comment(&self, comment: Comment) -> bool {
        if comment.is_annotation(self.ast.source()) {
            return self.options.comments.annotations;
        }
        if self.options.comments.normal == self.options.comments.legal {
            return self.options.comments.normal;
        }
        if comment.is_legal(self.ast.source()) {
            self.options.comments.legal
        } else {
            self.options.comments.normal
        }
    }

    fn has_direct_argument_comments(
        &self,
        args: impl Iterator<Item = Argument> + Clone,
        close_offset: u32,
    ) -> bool {
        if self.options.comments.is_none() || self.next_comment_end > close_offset {
            return false;
        }
        self.comments[self.next_comment..]
            .iter()
            .take_while(|comment| comment.span.end <= close_offset)
            .any(|comment| {
                self.should_print_comment(*comment)
                    && !args.clone().any(|arg| {
                        let span = arg.span(self.ast);
                        span.start <= comment.span.start && comment.span.end <= span.end
                    })
            })
    }

    #[inline]
    fn print_indent(&mut self) {
        const SPACES: &[u8; 64] = &[b' '; 64];
        if self.options.minify {
            return;
        }
        if self.print_next_indent_as_space {
            self.js.push(b' ');
            self.print_next_indent_as_space = false;
            return;
        }
        let spaces = self.indent * 2;
        if let Some(slice) = SPACES.get(..spaces) {
            self.js.extend_from_slice(slice);
        } else {
            self.print_indent_long(spaces);
        }
    }

    #[cold]
    fn print_indent_long(&mut self, mut remaining: usize) {
        const SPACES: &[u8; 64] = &[b' '; 64];
        self.js.reserve(remaining);
        while remaining > SPACES.len() {
            self.js.extend_from_slice(SPACES);
            remaining -= SPACES.len();
        }
        self.js.extend_from_slice(&SPACES[..remaining]);
    }

    #[inline]
    fn print_space(&mut self) {
        if !self.options.minify {
            self.js.push(b' ');
        }
    }

    #[inline]
    fn print_newline(&mut self) {
        if !self.options.minify {
            self.js.push(b'\n');
            self.needs_column_scan = true;
        }
    }

    #[inline]
    fn print_operator(&mut self, next: OperatorCode, text: &str) {
        self.print_space_before_operator(next, text);
        self.print_operator_token(next, text);
    }

    #[inline]
    fn print_mapped_operator(&mut self, next: OperatorCode, text: &str, span: Span) {
        self.print_space_before_operator(next, text);
        self.add_source_mapping(span);
        self.print_operator_token(next, text);
    }

    #[inline]
    fn print_operator_token(&mut self, next: OperatorCode, text: &str) {
        self.print(text);
        // Assignment operators end in `=` and cannot fuse with the next
        // expression token. Their leading edge still needs separation.
        if !matches!(next, OperatorCode::Assignment) {
            self.prev_op = Some(next);
            self.prev_op_end = self.js.len();
        }
    }

    #[inline]
    fn print_space_before_operator(&mut self, next: OperatorCode, text: &str) {
        if self.prev_op_end != self.js.len() {
            return;
        }
        let Some(previous) = self.prev_op else {
            return;
        };
        let needs_space = match previous {
            // A prefix or binary sign must not turn into an update token.
            OperatorCode::Binary(BinaryOperator::Add)
            | OperatorCode::Unary(UnaryOperator::Positive) => matches!(
                next,
                OperatorCode::Binary(BinaryOperator::Add)
                    | OperatorCode::Unary(UnaryOperator::Positive)
                    | OperatorCode::Update(UpdateOperator::Increment, true)
            ),
            OperatorCode::Binary(BinaryOperator::Subtract)
            | OperatorCode::Unary(UnaryOperator::Negate) => matches!(
                next,
                OperatorCode::Binary(BinaryOperator::Subtract)
                    | OperatorCode::Unary(UnaryOperator::Negate)
                    | OperatorCode::Update(UpdateOperator::Decrement, true)
            ),
            // Avoid HTML comment delimiters across operator boundaries.
            OperatorCode::Update(UpdateOperator::Decrement, false) => {
                next == OperatorCode::Binary(BinaryOperator::GreaterThan)
            }
            OperatorCode::Unary(UnaryOperator::LogicalNot) => {
                next == OperatorCode::Update(UpdateOperator::Decrement, true)
                    && self.js.len() > 1
                    && self.js[self.js.len() - 2] == b'<'
            }
            // A non-null assertion must not fuse into `!=` or `!==`.
            OperatorCode::TsNonNull => text.starts_with('='),
            // A comparison followed by a type assertion must not become `<<`.
            // The same boundary occurs before a generic function type.
            OperatorCode::Binary(BinaryOperator::LessThan) | OperatorCode::TsTypeOpen => {
                next == OperatorCode::TsTypeOpen
            }
            // Keep type closers separate from expression operators, while
            // allowing nested type argument lists to close with `>>`.
            OperatorCode::TsTypeClose => {
                matches!(next, OperatorCode::Binary(_) | OperatorCode::Assignment)
                    && matches!(text.as_bytes()[0], b'>' | b'=')
            }
            _ => false,
        };
        if needs_space {
            self.print(" ");
        }
    }

    #[inline]
    fn print_semicolon_after_statement(&mut self) {
        if self.options.minify {
            self.needs_semicolon = true;
        } else {
            self.js.extend_from_slice(b";\n");
            self.needs_column_scan = true;
            self.needs_semicolon = false;
        }
    }

    #[inline]
    fn print_semicolon_if_needed(&mut self) {
        if self.needs_semicolon {
            self.print(";");
            self.needs_semicolon = false;
        }
    }

    #[inline]
    fn print_space_before_identifier(&mut self) {
        if self.prev_token_end_requiring_space == self.js.len()
            || self
                .js
                .last()
                .is_some_and(|&last| is_ident_continue_ascii(last) || last == b'\\' || last >= 0x80)
        {
            self.print(" ");
        }
    }

    #[inline(always)]
    fn print_mapped_name(&mut self, span: Span, name: &str, kind: NameKind) {
        if matches!(kind, NameKind::Identifier | NameKind::Property) {
            self.print_space_before_identifier();
        }
        if self.builder.is_some() {
            self.print_mapped_spelling(span, name, kind);
        } else {
            self.print_name_text(name, kind);
        }
    }

    #[inline]
    fn print_name_text(&mut self, name: &str, kind: NameKind) {
        if kind == NameKind::Private {
            self.js.push(b'#');
        }
        if kind == NameKind::Jsx {
            self.print_jsx_identifier(name);
        } else {
            self.print_identifier_text(name);
        }
    }

    fn print_mapped_spelling(&mut self, span: Span, name: &str, kind: NameKind) {
        let builder = self.builder.as_deref_mut().unwrap();
        if kind != NameKind::Private && builder.is_original_ascii(span, name) {
            builder.add_source_mapping(span, &self.js, &mut self.needs_column_scan);
            self.js.extend_from_slice(name.as_bytes());
            return;
        }
        self.print_mapped_spelling_slow(span, name, kind);
    }

    #[cold]
    #[inline(never)]
    fn print_mapped_spelling_slow(&mut self, span: Span, name: &str, kind: NameKind) {
        // Map the start of the token, but compare its final spelling, including
        // ASCII escapes and '#'. Keep column scanning for the two slices separate.
        let start = self.js.len();
        let mut scan_prefix = std::mem::take(&mut self.needs_column_scan);
        self.print_name_text(name, kind);
        let (prefix, printed) = self.js.split_at(start);
        self.builder
            .as_deref_mut()
            .unwrap()
            .add_source_mapping_for_name(span, printed, kind, prefix, &mut scan_prefix);
        self.needs_column_scan |= scan_prefix;
    }

    #[inline]
    fn print_identifier(&mut self, name: &str) {
        self.print_space_before_identifier();
        self.print_identifier_text(name);
    }

    #[inline]
    fn print_identifier_text(&mut self, name: &str) {
        if !self.check_ident_ascii || name.is_ascii() {
            self.js.extend_from_slice(name.as_bytes());
        } else {
            self.print_identifier_non_ascii(name);
        }
    }

    #[cold]
    #[inline(never)]
    fn print_identifier_non_ascii(&mut self, name: &str) {
        if self.options.ascii_only {
            self.print_identifier_ascii_only(name);
        } else {
            self.needs_column_scan = true;
            self.js.extend_from_slice(name.as_bytes());
        }
    }

    #[cold]
    fn print_identifier_ascii_only(&mut self, name: &str) {
        let name = name.as_bytes();
        let mut i = 0;
        while i < name.len() {
            let (cp, size) = next_code_point(name, i);
            i += size;
            if cp <= 0x7e {
                if matches!(cp, 10 | 13) {
                    self.needs_column_scan = true;
                }
                self.js.push(cp as u8);
            } else if cp <= 0xffff {
                push_u16_escape(&mut self.js, cp as u16);
            } else {
                push_code_point_escape(&mut self.js, cp);
                self.prev_token_end_requiring_space = self.js.len();
            }
        }
    }

    fn string_quote(&self, value: &Wtf8, allow_backtick: bool) -> u8 {
        let bytes = value.as_bytes();
        if allow_backtick && self.options.minify {
            let mut single_quotes = 0usize;
            let mut double_quotes = 0usize;
            let mut newlines = 0usize;
            let mut backtick_cost = 0usize;
            let mut prev = 0u8;
            for &byte in bytes {
                single_quotes += usize::from(byte == b'\'');
                double_quotes += usize::from(byte == b'"');
                newlines += usize::from(byte == b'\n');
                backtick_cost += usize::from(byte == b'`' || (prev == b'$' && byte == b'{'));
                prev = byte;
            }
            let (quote, quote_cost) = if double_quotes > single_quotes {
                (b'\'', single_quotes + newlines)
            } else {
                (b'"', double_quotes + newlines)
            };
            if backtick_cost < quote_cost {
                b'`'
            } else {
                quote
            }
        } else {
            let mut single_quotes = 0usize;
            let mut double_quotes = 0usize;
            for &byte in bytes {
                single_quotes += usize::from(byte == b'\'');
                double_quotes += usize::from(byte == b'"');
            }
            if double_quotes > single_quotes {
                b'\''
            } else {
                b'"'
            }
        }
    }

    #[inline]
    fn add_quoted_property_mapping(&mut self, span: Span, value: &[u8]) {
        if self.builder.is_some() {
            self.add_quoted_property_mapping_slow(span, value);
        }
    }

    #[cold]
    #[inline(never)]
    fn add_quoted_property_mapping_slow(&mut self, span: Span, value: &[u8]) {
        let builder = self.builder.as_deref_mut().unwrap();
        if builder.is_original_quoted(span, value) {
            builder.add_source_mapping(span, &self.js, &mut self.needs_column_scan);
        } else {
            builder.add_source_mapping_for_name(
                span,
                value,
                NameKind::QuotedProperty,
                &self.js,
                &mut self.needs_column_scan,
            );
        }
    }

    fn print_quoted(&mut self, value: &Wtf8, allow_backtick: bool) {
        if try_push_clean_double_quoted(&mut self.js, value.as_bytes(), self.options.inline_script)
        {
            return;
        }
        self.print_quoted_slow(value, allow_backtick);
    }

    #[inline(never)]
    fn print_quoted_slow(&mut self, value: &Wtf8, allow_backtick: bool) {
        let quote = self.string_quote(value, allow_backtick);
        self.print_quoted_with(value, quote);
    }

    fn print_quoted_with(&mut self, value: &Wtf8, quote: u8) {
        self.needs_column_scan |= quote_into(
            &mut self.js,
            value,
            quote,
            self.options.ascii_only,
            self.options.inline_script,
        );
    }

    fn print_stmt(&mut self, stmt: Stmt) {
        self.print_stmt_with_context(stmt, false);
    }

    fn print_stmt_with_context(&mut self, stmt: Stmt, prevent_directive: bool) {
        let span = stmt.span(self.ast);
        self.print_comments_before(span.start, true, true);
        self.stmt_start = self.js.len();
        match self.ast.stmt_data(stmt) {
            StmtData::BlockStatement(s) => {
                self.print_indent();
                self.print_block(s);
                self.print_newline();
            }
            StmtData::BreakStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("break");
                if let Some(label) = s.label(self.ast) {
                    self.print(" ");
                    let name = self.ast.get_utf8(label.name(self.ast));
                    self.print_mapped_name(label.span(self.ast), name, NameKind::Identifier);
                }
                self.print_semicolon_after_statement();
            }
            StmtData::ContinueStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("continue");
                if let Some(label) = s.label(self.ast) {
                    self.print(" ");
                    let name = self.ast.get_utf8(label.name(self.ast));
                    self.print_mapped_name(label.span(self.ast), name, NameKind::Identifier);
                }
                self.print_semicolon_after_statement();
            }
            StmtData::DebuggerStatement(_) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("debugger");
                self.print_semicolon_after_statement();
            }
            StmtData::DoWhileStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("do");
                let body = s.body(self.ast);
                if let Some(block) = body.as_block_statement(self.ast) {
                    self.print_space();
                    self.print_block(block);
                    self.print_space();
                } else {
                    if self.options.minify
                        && !matches!(self.ast.stmt_data(body), StmtData::EmptyStatement(_))
                    {
                        self.print(" ");
                    }
                    self.print_newline();
                    self.indent += 1;
                    self.print_stmt(body);
                    self.indent -= 1;
                    self.print_indent();
                }
                self.print_semicolon_if_needed();
                self.print("while");
                self.print_space();
                self.print("(");
                self.print_expr(s.test(self.ast), Precedence::Lowest);
                self.print(")");
                if !self.options.minify {
                    self.print(";");
                }
                self.needs_semicolon = false;
                self.print_newline();
            }
            StmtData::EmptyStatement(_) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                // The semicolon is the statement itself, not an optional terminator.
                self.print(";");
                self.needs_semicolon = false;
                self.print_newline();
            }
            StmtData::ExpressionStatement(s) => {
                let expression = s.expression(self.ast);
                if self.next_comment_end != u32::MAX
                    && self.next_comment_end <= expression.span(self.ast).end
                {
                    let first_token = self.expr_first_token_offset(expression);
                    self.print_comments_before(first_token, true, true);
                }
                self.print_indent();
                self.stmt_start = self.js.len();
                // A compact string may print as a template, which cannot start a directive.
                let mut wrap = false;
                if prevent_directive
                    && let ExprData::StringLiteral(literal) = self.ast.expr_data(expression)
                {
                    let value = self.ast.get_wtf8(literal.value(self.ast));
                    let quote = self.string_quote(value, true);
                    wrap = quote != b'`';
                    if wrap {
                        self.add_source_mapping(span);
                        self.print("(");
                    }
                    self.add_source_mapping(literal.span(self.ast));
                    self.print_quoted_with(value, quote);
                } else {
                    self.print_expr(expression, Precedence::Lowest);
                }
                self.print_comments_before(s.span(self.ast).end, false, true);
                if wrap {
                    self.print(")");
                }
                self.print_semicolon_after_statement();
            }
            StmtData::ForInStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("for");
                self.print_space();
                self.print("(");
                let left = s.left(self.ast);
                if !self.options.minify
                    && self.next_comment_end != u32::MAX
                    && self.next_comment_end <= left.span(self.ast).end
                {
                    let comment_end = self.next_comment_end;
                    self.print_newline();
                    self.indent += 1;
                    self.print_comments_before_slow(comment_end, true, true);
                    self.print_indent();
                    self.for_init_start = self.js.len();
                    self.print_for_left(left);
                    self.print(" ");
                    self.print("in");
                    self.print_space();
                    self.print_expr(s.right(self.ast), Precedence::Lowest);
                    self.print_newline();
                    self.indent -= 1;
                    self.print_indent();
                } else {
                    self.for_init_start = self.js.len();
                    self.print_for_left(left);
                    if self.options.minify {
                        self.print_space_before_identifier();
                    } else {
                        self.print(" ");
                    }
                    self.print("in");
                    self.print_space();
                    self.print_expr(s.right(self.ast), Precedence::Lowest);
                }
                self.print(")");
                self.print_body(s.body(self.ast));
            }
            StmtData::ForOfStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("for");
                let is_await = s.r#await(self.ast);
                if is_await {
                    self.print(" await");
                }
                self.print_space();
                self.print("(");
                let left = s.left(self.ast);
                if !self.options.minify
                    && self.next_comment_end != u32::MAX
                    && self.next_comment_end <= left.span(self.ast).end
                {
                    let comment_end = self.next_comment_end;
                    self.print_newline();
                    self.indent += 1;
                    self.print_comments_before_slow(comment_end, true, true);
                    self.print_indent();
                    self.for_of_init_start = self.js.len();
                    self.for_init_start = self.js.len();
                    self.print_for_of_left(left, is_await);
                    self.print(" ");
                    self.print("of");
                    self.print_space();
                    self.print_expr(s.right(self.ast), Precedence::Assignment);
                    self.print_newline();
                    self.indent -= 1;
                    self.print_indent();
                } else {
                    self.for_of_init_start = self.js.len();
                    self.for_init_start = self.js.len();
                    self.print_for_of_left(left, is_await);
                    if self.options.minify {
                        self.print_space_before_identifier();
                    } else {
                        self.print(" ");
                    }
                    self.print("of");
                    self.print_space();
                    self.print_expr(s.right(self.ast), Precedence::Assignment);
                }
                self.print(")");
                self.print_body(s.body(self.ast));
            }
            StmtData::ForStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("for");
                self.print_space();
                self.print("(");
                self.for_init_start = self.js.len();
                if let Some(init) = s.init(self.ast) {
                    let old_forbid_in = self.forbid_in;
                    self.forbid_in = true;
                    match self.ast.for_statement_init_data(init) {
                        ForStatementInitData::VariableDeclaration(v) => {
                            self.print_variable_decl(v, false)
                        }
                        ForStatementInitData::Expr(e) => self.print_expr(e, Precedence::Lowest),
                    }
                    self.forbid_in = old_forbid_in;
                }
                self.print(";");
                self.print_space();
                if let Some(test) = s.test(self.ast) {
                    self.print_expr(test, Precedence::Lowest);
                }
                self.print(";");
                self.print_space();
                if let Some(update) = s.update(self.ast) {
                    self.print_expr(update, Precedence::Lowest);
                }
                self.print(")");
                self.print_body(s.body(self.ast));
            }
            StmtData::IfStatement(s) => self.print_if(s),
            StmtData::LabeledStatement(s) => {
                self.print_indent();
                let label = s.label(self.ast);
                let name = self.ast.get_utf8(label.name(self.ast));
                self.print_mapped_name(label.span(self.ast), name, NameKind::Identifier);
                self.print(":");
                self.print_body(s.body(self.ast));
            }
            StmtData::ReturnStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("return");
                if let Some(value) = s.argument(self.ast) {
                    self.print_space();
                    self.print_expr_without_leading_line_terminator(
                        value,
                        Precedence::Lowest,
                        ExprContext::empty(),
                    );
                }
                self.print_semicolon_after_statement();
            }
            StmtData::SwitchStatement(s) => self.print_switch(s),
            StmtData::ThrowStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("throw");
                self.print_space();
                self.print_expr_without_leading_line_terminator(
                    s.argument(self.ast),
                    Precedence::Lowest,
                    ExprContext::empty(),
                );
                self.print_semicolon_after_statement();
            }
            StmtData::TryStatement(s) => self.print_try(s),
            StmtData::WhileStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("while");
                self.print_space();
                self.print("(");
                self.print_expr(s.test(self.ast), Precedence::Lowest);
                self.print(")");
                self.print_body(s.body(self.ast));
            }
            StmtData::WithStatement(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("with");
                self.print_space();
                self.print("(");
                self.print_expr(s.object(self.ast), Precedence::Lowest);
                self.print(")");
                self.print_body(s.body(self.ast));
            }
            StmtData::Declaration(d) => {
                if !matches!(self.ast.decl_data(d), DeclData::Class(_)) {
                    self.print_indent();
                }
                self.print_decl(d);
                self.print_decl_terminator(d);
            }
            StmtData::ImportDeclaration(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print_import(s);
                self.print_semicolon_after_statement();
            }
            StmtData::ExportNamedDeclaration(s) => self.print_export_named(s),
            StmtData::ExportDefaultDeclaration(s) => self.print_export_default(s),
            StmtData::ExportAllDeclaration(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("export");
                if s.export_kind(self.ast) == ImportOrExportKind::Type {
                    self.print(" type");
                }
                self.print_space();
                self.print("*");
                if let Some(exported) = s.exported(self.ast) {
                    self.print_space();
                    self.print_space_before_identifier();
                    self.print("as");
                    if matches!(
                        self.ast.module_export_name_data(exported),
                        ModuleExportNameData::IdentifierName(_)
                    ) {
                        self.print(" ");
                    } else {
                        self.print_space();
                    }
                    self.print_module_name(exported);
                }
                self.print_space();
                self.print_space_before_identifier();
                self.print("from");
                self.print_space();
                self.add_source_mapping(s.source(self.ast).span(self.ast));
                self.print_quoted(self.ast.get_wtf8(s.source(self.ast).value(self.ast)), false);
                self.print_import_attributes(s.attributes(self.ast), s.span(self.ast));
                self.print_semicolon_after_statement();
            }
            StmtData::TsExportAssignment(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("export = ");
                self.print_expr(s.expression(self.ast), Precedence::Assignment);
                self.print_semicolon_after_statement();
            }
            StmtData::TsNamespaceExportDeclaration(s) => {
                self.print_indent();
                self.add_source_mapping(stmt.span(self.ast));
                self.print("export as namespace ");
                self.print_identifier(self.ast.get_utf8(s.id(self.ast).name(self.ast)));
                self.print_semicolon_after_statement();
            }
        }
    }

    fn print_body(&mut self, body: Stmt) {
        if let Some(block) = body.as_block_statement(self.ast) {
            self.print_space();
            self.print_block(block);
            self.print_newline();
        } else {
            if self.next_comment_end != u32::MAX {
                let body_start = body.span(self.ast).start;
                while self.next_comment_end <= body_start {
                    self.advance_comment();
                }
            }
            self.print_next_indent_as_space = true;
            self.print_stmt(body);
        }
    }

    fn print_block(&mut self, block: BlockStatement) {
        self.add_source_mapping(block.span(self.ast));
        self.print("{");
        let body = block.body(self.ast);
        if body.is_empty() {
            let close_offset = block.span(self.ast).end.saturating_sub(1);
            if self.next_comment_end <= close_offset {
                self.print_newline();
                self.indent += 1;
                self.print_comments_before_slow(close_offset, true, true);
                self.indent -= 1;
                self.print_indent();
            } else if !self.options.minify {
                self.print_newline();
                self.print_indent();
            }
            self.add_source_mapping_end(block.span(self.ast), 1);
            self.print("}");
            return;
        }
        self.print_newline();
        self.indent += 1;
        for id in body.iter() {
            self.print_semicolon_if_needed();
            self.print_stmt(self.ast.get_node_in_sub_range(id));
        }
        self.needs_semicolon = false;
        self.print_comments_before(block.span(self.ast).end.saturating_sub(1), true, true);
        self.indent -= 1;
        self.print_indent();
        self.add_source_mapping_end(block.span(self.ast), 1);
        self.print("}");
    }

    fn print_function_body(&mut self, body: FunctionBody) {
        self.add_source_mapping(body.span(self.ast));
        self.print("{");
        let directives = body.directives(self.ast);
        let statements = body.body(self.ast);
        if directives.is_empty() && statements.is_empty() {
            let close_offset = body.span(self.ast).end.saturating_sub(1);
            if self.next_comment_end <= close_offset {
                self.print_newline();
                self.indent += 1;
                self.print_comments_before_slow(close_offset, true, true);
                self.indent -= 1;
                self.print_indent();
            } else if !self.options.minify {
                self.print_newline();
                self.print_indent();
            }
            self.add_source_mapping_end(body.span(self.ast), 1);
            self.print("}");
            return;
        }
        self.print_newline();
        self.indent += 1;
        for id in directives.iter() {
            self.print_semicolon_if_needed();
            let directive = self.ast.get_node_in_sub_range(id);
            self.print_indent();
            self.print_directive(directive);
            self.print_semicolon_after_statement();
        }
        for (index, id) in statements.iter().enumerate() {
            self.print_semicolon_if_needed();
            let statement = self.ast.get_node_in_sub_range(id);
            self.print_stmt_with_context(statement, index == 0);
        }
        self.needs_semicolon = false;
        self.print_comments_before(body.span(self.ast).end.saturating_sub(1), true, true);
        self.indent -= 1;
        self.print_indent();
        self.add_source_mapping_end(body.span(self.ast), 1);
        self.print("}");
    }

    fn ends_in_open_if(&self, mut statement: Stmt) -> bool {
        loop {
            statement = match self.ast.stmt_data(statement) {
                StmtData::IfStatement(s) => match s.alternate(self.ast) {
                    Some(alternate) => alternate,
                    None => return true,
                },
                StmtData::LabeledStatement(s) => s.body(self.ast),
                StmtData::WhileStatement(s) => s.body(self.ast),
                StmtData::ForStatement(s) => s.body(self.ast),
                StmtData::ForInStatement(s) => s.body(self.ast),
                StmtData::ForOfStatement(s) => s.body(self.ast),
                StmtData::WithStatement(s) => s.body(self.ast),
                _ => return false,
            };
        }
    }

    fn print_if(&mut self, s: IfStatement) {
        self.print_indent();
        self.add_source_mapping(s.span(self.ast));
        self.print("if");
        self.print_space();
        self.print("(");
        self.print_expr(s.test(self.ast), Precedence::Lowest);
        self.print(")");
        let consequent = s.consequent(self.ast);
        let wrap = s.alternate(self.ast).is_some() && self.ends_in_open_if(consequent);
        if let Some(block) = consequent.as_block_statement(self.ast) {
            self.print_space();
            self.print_block(block);
        } else if wrap {
            self.print_space();
            self.print("{");
            self.print_newline();
            self.indent += 1;
            self.print_stmt(consequent);
            self.needs_semicolon = false;
            self.indent -= 1;
            self.print_indent();
            self.print("}");
        } else {
            self.print_body(consequent);
        }
        if let Some(alternate) = s.alternate(self.ast) {
            self.print_semicolon_if_needed();
            if consequent.is_block_statement(self.ast) || wrap {
                self.print_space();
            } else {
                self.print_indent();
            }
            self.print("else");
            if let Some(nested) = alternate.as_if_statement(self.ast) {
                self.print(" ");
                let saved = self.indent;
                self.indent = 0;
                self.print_if(nested);
                self.indent = saved;
                return;
            }
            if let Some(block) = alternate.as_block_statement(self.ast) {
                self.print_space();
                self.print_block(block);
                self.print_newline();
            } else {
                if self.options.minify
                    && !matches!(self.ast.stmt_data(alternate), StmtData::EmptyStatement(_))
                {
                    self.print(" ");
                }
                self.print_body(alternate);
            }
        } else {
            if consequent.is_block_statement(self.ast) {
                self.print_newline();
            }
        }
    }

    fn print_switch(&mut self, s: SwitchStatement) {
        self.print_indent();
        self.add_source_mapping(s.span(self.ast));
        self.print("switch");
        self.print_space();
        self.print("(");
        self.print_expr(s.discriminant(self.ast), Precedence::Lowest);
        self.print(")");
        self.print_space();
        self.print("{");
        let cases = s.cases(self.ast);
        if !cases.is_empty() {
            self.print_newline();
        }
        self.indent += 1;
        for id in cases.iter() {
            self.print_semicolon_if_needed();
            let case = self.ast.get_node_in_sub_range(id);
            self.print_comments_before(case.span(self.ast).start, true, true);
            self.print_indent();
            self.add_source_mapping(case.span(self.ast));
            if let Some(test) = case.test(self.ast) {
                self.print("case");
                self.print_space();
                self.print_expr(test, Precedence::Lowest);
                self.print(":");
            } else {
                self.print("default:");
            }
            let consequent = case.consequent(self.ast);
            if consequent.len() == 1 {
                let statement = self.ast.get_node_in_sub_range(consequent.first().unwrap());
                if let Some(block) = statement.as_block_statement(self.ast) {
                    self.print_space();
                    self.print_block(block);
                    self.print_newline();
                    continue;
                }
            }
            self.print_newline();
            self.indent += 1;
            for id in consequent.iter() {
                self.print_semicolon_if_needed();
                self.print_stmt(self.ast.get_node_in_sub_range(id));
            }
            self.indent -= 1;
        }
        self.needs_semicolon = false;
        self.indent -= 1;
        self.print_indent();
        self.add_source_mapping_end(s.span(self.ast), 1);
        self.print("}");
        self.print_newline();
    }

    fn print_try(&mut self, s: TryStatement) {
        self.print_indent();
        self.add_source_mapping(s.span(self.ast));
        self.print("try");
        self.print_space();
        self.print_block(s.block(self.ast));
        if let Some(handler) = s.handler(self.ast) {
            self.print_space();
            self.print("catch");
            if let Some(param) = handler.param(self.ast) {
                self.print_space();
                self.print("(");
                self.print_binding(param);
                if let Some(annotation) = handler.type_annotation(self.ast) {
                    self.print_ts_annotation(annotation);
                }
                self.print(")");
            }
            self.print_space();
            self.print_block(handler.body(self.ast));
        }
        if let Some(finalizer) = s.finalizer(self.ast) {
            self.print_space();
            self.print("finally");
            self.print_space();
            self.print_block(finalizer);
        }
        self.print_newline();
    }

    fn print_for_left(&mut self, left: ForStatementLeft) {
        match self.ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(v) => {
                let saved = self.forbid_in;
                self.forbid_in = true;
                self.print_variable_decl(v, false);
                self.forbid_in = saved;
            }
            ForStatementLeftData::AssignmentTarget(t) => self.print_assignment_target(t),
        }
    }

    fn print_for_of_left(&mut self, left: ForStatementLeft, is_await: bool) {
        if is_await {
            self.print_for_left(left);
            return;
        }
        let Some(identifier) = left
            .as_assignment_target(self.ast)
            .and_then(|target| target.as_simple_assignment_target(self.ast))
            .and_then(|target| target.as_identifier_reference(self.ast))
        else {
            self.print_for_left(left);
            return;
        };
        let wrap = self.ast.get_utf8(identifier.name(self.ast)) == "async";
        if wrap {
            self.print("(");
        }
        self.print_for_left(left);
        if wrap {
            self.print(")");
        }
    }

    fn print_decl(&mut self, decl: Decl) {
        match self.ast.decl_data(decl) {
            DeclData::VariableDeclaration(v) => self.print_variable_decl(v, true),
            DeclData::Function(f) => self.print_function(f),
            DeclData::TsFunction(f) => self.print_ts_function(f, true),
            DeclData::Class(c) => self.print_class(c, true),
            DeclData::TsTypeAliasDeclaration(d) => self.print_ts_type_alias(d),
            DeclData::TsInterfaceDeclaration(d) => self.print_ts_interface(d),
            DeclData::TsEnumDeclaration(d) => self.print_ts_enum(d),
            DeclData::TsModuleDeclaration(d) => self.print_ts_module(d),
            DeclData::TsGlobalDeclaration(d) => self.print_ts_global(d),
            DeclData::TsImportEqualsDeclaration(d) => self.print_ts_import_equals(d),
        }
    }

    fn print_decl_terminator(&mut self, decl: Decl) {
        let ends_with_block = match self.ast.decl_data(decl) {
            DeclData::Function(_)
            | DeclData::Class(_)
            | DeclData::TsInterfaceDeclaration(_)
            | DeclData::TsEnumDeclaration(_)
            | DeclData::TsGlobalDeclaration(_) => true,
            DeclData::TsModuleDeclaration(module) => module.body(self.ast).is_some(),
            _ => false,
        };
        if ends_with_block {
            self.print_newline();
        } else {
            self.print_semicolon_after_statement();
        }
    }

    fn print_variable_decl(&mut self, decl: VariableDeclaration, include_declare: bool) {
        self.add_source_mapping(decl.span(self.ast));
        if include_declare && decl.declare(self.ast) {
            self.print("declare ");
        }
        self.print(decl.kind(self.ast).as_str());
        self.print_space();
        for (i, id) in decl.declarators(self.ast).iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let d = self.ast.get_node_in_sub_range(id);
            self.print_comments_before(d.span(self.ast).start, false, true);
            self.print_binding(d.id(self.ast));
            if d.definite(self.ast) {
                self.print("!");
            }
            if let Some(annotation) = d.type_annotation(self.ast) {
                self.print_ts_annotation(annotation);
            }
            if let Some(value) = d.init(self.ast) {
                self.print_space();
                self.print("=");
                self.print_space();
                self.print_expr(value, Precedence::Assignment);
            }
        }
        self.print_comments_before(decl.span(self.ast).end, false, true);
    }

    fn print_function(&mut self, f: Function) {
        let old_forbid_in = self.forbid_in;
        self.forbid_in = false;
        let is_expression = matches!(f.function_type(self.ast), FunctionType::FunctionExpression);
        let offset = self.js.len();
        let wrap =
            is_expression && (offset == self.stmt_start || offset == self.export_default_start);
        if wrap {
            self.add_source_mapping(f.span(self.ast));
            self.print("(");
        }
        self.print_space_before_identifier();
        self.add_source_mapping(f.span(self.ast));
        if f.r#async(self.ast) {
            self.print("async ");
        }
        self.print("function");
        if f.generator(self.ast) {
            self.print("*");
            self.print_space();
        }
        if let Some(id) = f.id(self.ast) {
            self.print_binding_identifier(id);
        }
        if let Some(params) = f.type_parameters(self.ast) {
            self.print_ts_type_params(params);
        }
        self.print_formal_parameters(f.params(self.ast), f.this_param(self.ast));
        if let Some(ret) = f.return_type(self.ast) {
            self.print_ts_annotation(ret);
        }
        self.print_space();
        self.print_function_body(f.body(self.ast));
        self.forbid_in = old_forbid_in;
        self.print_attached_trailing_comments(f.body(self.ast).span(self.ast).end);
        if wrap {
            self.print(")");
        }
    }

    fn print_ts_function(&mut self, f: TsFunction, declaration: bool) {
        self.print_space_before_identifier();
        self.add_source_mapping(f.span(self.ast));
        if f.declare(self.ast) {
            self.print("declare ");
        }
        if f.r#async(self.ast) {
            self.print("async ");
        }
        self.print("function");
        if f.generator(self.ast) {
            self.print("*");
        }
        if let Some(id) = f.id(self.ast) {
            self.print_space();
            self.print_binding_identifier(id);
        } else if declaration || f.generator(self.ast) {
            self.print_space();
        }
        if let Some(params) = f.type_parameters(self.ast) {
            self.print_ts_type_params(params);
        }
        self.print_formal_parameters(f.params(self.ast), f.this_param(self.ast));
        if let Some(ret) = f.return_type(self.ast) {
            self.print_ts_annotation(ret);
        }
    }

    fn print_formal_parameters(
        &mut self,
        params: FormalParameters,
        this_param: Option<TsThisParameter>,
    ) {
        self.add_source_mapping(params.span(self.ast));
        self.print("(");
        if let Some(parameter) = this_param {
            self.print("this");
            if let Some(annotation) = parameter.type_annotation(self.ast) {
                self.print_ts_annotation(annotation);
            }
        }
        let items = params.items(self.ast);
        for (i, id) in items.iter().enumerate() {
            if i != 0 || this_param.is_some() {
                self.print(",");
                self.print_space();
            }
            match self
                .ast
                .formal_parameter_item_data(self.ast.get_node_in_sub_range(id))
            {
                FormalParameterItemData::FormalParameter(p) => self.print_formal_parameter(p),
                FormalParameterItemData::TsParameterProperty(p) => {
                    self.print_ts_parameter_property(p)
                }
            }
        }
        if let Some(rest) = params.rest(self.ast) {
            if !items.is_empty() || this_param.is_some() {
                self.print(",");
                self.print_space();
            }
            self.print_decorators(rest.decorators(self.ast));
            self.print("...");
            self.print_binding(rest.argument(self.ast).into());
            if let Some(annotation) = rest.type_annotation(self.ast) {
                self.print_ts_annotation(annotation);
            }
        }
        self.print(")");
    }

    fn print_formal_parameter(&mut self, parameter: FormalParameter) {
        self.print_decorators(parameter.decorators(self.ast));
        self.print_binding(parameter.pattern(self.ast).into());
        if parameter.optional(self.ast) {
            self.print("?");
        }
        if let Some(annotation) = parameter.type_annotation(self.ast) {
            self.print_ts_annotation(annotation);
        }
        if let Some(initializer) = parameter.initializer(self.ast) {
            let old_forbid_in = self.forbid_in;
            self.forbid_in = false;
            self.print_space();
            self.print("=");
            self.print_space();
            self.print_expr(initializer, Precedence::Assignment);
            self.forbid_in = old_forbid_in;
        }
    }

    fn print_binding_identifier(&mut self, id: BindingIdentifier) {
        let name = self.ast.get_utf8(id.name(self.ast));
        self.print_mapped_name(id.span(self.ast), name, NameKind::Identifier);
    }

    #[inline(always)]
    fn print_identifier_reference(&mut self, id: IdentifierReference) {
        let name = self.ast.get_utf8(id.name(self.ast));
        let wrap = self.js.len() == self.for_of_init_start && name == "let";
        if wrap {
            self.print("(");
        }
        self.print_mapped_name(id.span(self.ast), name, NameKind::Identifier);
        if wrap {
            self.print(")");
        }
    }

    fn print_binding(&mut self, binding: BindingPattern) {
        match self.ast.binding_pattern_data(binding) {
            BindingPatternData::BindingIdentifier(id) => self.print_binding_identifier(id),
            BindingPatternData::SimpleAssignmentTarget(t) => self.print_simple_assignment_target(t),
            BindingPatternData::AssignmentPattern(p) => {
                let old_forbid_in = self.forbid_in;
                self.forbid_in = false;
                self.print_binding(p.left(self.ast));
                self.print_space();
                self.print("=");
                self.print_space();
                self.print_expr(p.right(self.ast), Precedence::Assignment);
                self.forbid_in = old_forbid_in;
            }
            BindingPatternData::BindingRestElement(r) => {
                self.add_source_mapping(r.span(self.ast));
                self.print("...");
                self.print_binding(r.argument(self.ast));
            }
            BindingPatternData::ArrayPattern(a) => self.print_array_pattern(a),
            BindingPatternData::ObjectPattern(o) => self.print_object_pattern(o),
        }
    }

    fn print_array_pattern(&mut self, a: ArrayPattern) {
        self.add_source_mapping(a.span(self.ast));
        self.print("[");
        let elements = a.elements(self.ast);
        let rest = a.rest(self.ast);
        for (i, id) in elements.iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            if let Some(item) = self.ast.get_node_in_sub_range(id) {
                self.print_binding(item);
            } else if i + 1 == elements.len() && rest.is_none() {
                self.print(",");
            }
        }
        if let Some(rest) = rest {
            if !elements.is_empty() {
                self.print(",");
                self.print_space();
            }
            self.add_source_mapping(rest.span(self.ast));
            self.print("...");
            self.print_binding(rest.argument(self.ast));
        }
        self.add_source_mapping_end(a.span(self.ast), 1);
        self.print("]");
    }

    fn print_object_pattern(&mut self, o: ObjectPattern) {
        self.add_source_mapping(o.span(self.ast));
        self.print("{");
        let props = o.properties(self.ast);
        if !props.is_empty() || o.rest(self.ast).is_some() {
            self.print_space();
        }
        for (i, id) in props.iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let prop = self.ast.get_node_in_sub_range(id);
            let value = prop.value(self.ast);
            let can_shorthand = self.options.minify
                && !prop.computed(self.ast)
                && match self.ast.property_key_data(prop.key(self.ast)) {
                    PropertyKeyData::IdentifierName(key) => {
                        self.binding_pattern_identifier_name(value)
                            == Some(self.ast.get_utf8(key.name(self.ast)))
                    }
                    _ => false,
                };
            if prop.shorthand(self.ast) {
                self.print_binding(value);
            } else if can_shorthand {
                self.print_property_key(prop.key(self.ast), false);
            } else {
                self.print_property_key(prop.key(self.ast), prop.computed(self.ast));
                self.print(":");
                self.print_space();
                self.print_binding(value);
            }
        }
        if let Some(rest) = o.rest(self.ast) {
            if !props.is_empty() {
                self.print(",");
                self.print_space();
            }
            self.add_source_mapping(rest.span(self.ast));
            self.print("...");
            self.print_binding(rest.argument(self.ast));
        }
        if !props.is_empty() || o.rest(self.ast).is_some() {
            self.print_space();
        }
        self.add_source_mapping_end(o.span(self.ast), 1);
        self.print("}");
    }

    fn print_assignment_target(&mut self, target: AssignmentTarget) {
        match self.ast.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(t) => {
                self.print_simple_assignment_target(t)
            }
            AssignmentTargetData::ArrayAssignmentTarget(a) => self.print_array_pattern(a),
            AssignmentTargetData::ObjectAssignmentTarget(o) => self.print_object_pattern(o),
        }
    }

    fn print_simple_assignment_target(&mut self, target: SimpleAssignmentTarget) {
        match self.ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(i) => {
                self.print_identifier_reference(i)
            }
            SimpleAssignmentTargetData::MemberExpression(m) => self.print_member(m, false),
            SimpleAssignmentTargetData::TsAsExpression(e) => {
                self.print_expr(Expr::TsAsExpression(e), Precedence::Postfix);
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(e) => {
                self.print_expr(Expr::TsSatisfiesExpression(e), Precedence::Postfix);
            }
            SimpleAssignmentTargetData::TsTypeAssertion(e) => {
                self.print_expr(Expr::TsTypeAssertion(e), Precedence::Postfix);
            }
            SimpleAssignmentTargetData::TsNonNullExpression(e) => self.print_ts_non_null(e, false),
        }
    }

    fn comment_has_line_terminator(&self, comment: Comment) -> bool {
        if comment.kind == CommentKind::Line {
            return true;
        }
        let value = self
            .ast
            .get_utf8(comment.value(self.ast.source().as_bytes()))
            .as_bytes();
        let mut search = 0;
        while let Some(relative) = memchr3(b'\n', b'\r', 0xe2, &value[search..]) {
            let pos = search + relative;
            match value[pos] {
                b'\n' | b'\r' => return true,
                0xe2 if value.get(pos + 1) == Some(&0x80)
                    && matches!(value.get(pos + 2), Some(0xa8 | 0xa9)) =>
                {
                    return true;
                }
                _ => search = pos + 1,
            }
        }
        false
    }

    #[inline]
    fn has_leading_line_terminator_before(&self, offset: u32) -> bool {
        if self.next_comment_end > offset {
            return false;
        }
        self.has_leading_line_terminator_before_slow(offset)
    }

    #[cold]
    fn has_leading_line_terminator_before_slow(&self, offset: u32) -> bool {
        if self.options.comments.is_none() {
            return false;
        }
        self.comments[self.next_comment..]
            .iter()
            .take_while(|comment| comment.span.end <= offset)
            .any(|comment| {
                self.should_print_comment(*comment) && self.comment_has_line_terminator(*comment)
            })
    }

    fn simple_assignment_target_expression(&self, target: SimpleAssignmentTarget) -> Expr {
        match self.ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(expression) => {
                Expr::IdentifierReference(expression)
            }
            SimpleAssignmentTargetData::MemberExpression(expression) => {
                Expr::MemberExpression(expression)
            }
            SimpleAssignmentTargetData::TsAsExpression(expression) => {
                Expr::TsAsExpression(expression)
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(expression) => {
                Expr::TsSatisfiesExpression(expression)
            }
            SimpleAssignmentTargetData::TsTypeAssertion(expression) => {
                Expr::TsTypeAssertion(expression)
            }
            SimpleAssignmentTargetData::TsNonNullExpression(expression) => {
                Expr::TsNonNullExpression(expression)
            }
        }
    }

    fn expr_first_token_offset(&self, mut expr: Expr) -> u32 {
        let mut offset = 0;
        loop {
            offset = offset.max(expr.span(self.ast).start);
            expr = match self.ast.expr_data(expr) {
                ExprData::MemberExpression(expression) => expression.object(self.ast),
                ExprData::CallExpression(expression) => expression.callee(self.ast),
                ExprData::ChainExpression(expression) => expression.expression(self.ast),
                ExprData::TaggedTemplateExpression(expression) => expression.tag(self.ast),
                ExprData::BinaryExpression(expression) => expression.left(self.ast),
                ExprData::LogicalExpression(expression) => expression.left(self.ast),
                ExprData::ConditionalExpression(expression) => expression.test(self.ast),
                ExprData::SequenceExpression(expression) => {
                    let Some(first) = expression.expressions(self.ast).get_node(self.ast, 0) else {
                        break offset;
                    };
                    first
                }
                ExprData::AssignmentExpression(expression) => {
                    match self.ast.assignment_target_data(expression.left(self.ast)) {
                        AssignmentTargetData::SimpleAssignmentTarget(target) => {
                            self.simple_assignment_target_expression(target)
                        }
                        AssignmentTargetData::ArrayAssignmentTarget(pattern) => {
                            break offset.max(pattern.span(self.ast).start);
                        }
                        AssignmentTargetData::ObjectAssignmentTarget(pattern) => {
                            break offset.max(pattern.span(self.ast).start);
                        }
                    }
                }
                ExprData::UpdateExpression(expression) if !expression.prefix(self.ast) => {
                    self.simple_assignment_target_expression(expression.argument(self.ast))
                }
                ExprData::TsAsExpression(expression) => expression.expression(self.ast),
                ExprData::TsSatisfiesExpression(expression) => expression.expression(self.ast),
                ExprData::TsNonNullExpression(expression) => expression.expression(self.ast),
                ExprData::TsInstantiationExpression(expression) => expression.expression(self.ast),
                _ => break offset,
            };
        }
    }

    // Only rightmost binary/logical operands carry the cast grouping context.
    // Skip consequent lookahead when it cannot affect the test.
    fn expr_ends_with_ts_cast(&self, mut expr: Expr) -> bool {
        loop {
            expr = match self.ast.expr_data(expr) {
                ExprData::BinaryExpression(expression) => expression.right(self.ast),
                ExprData::LogicalExpression(expression) => expression.right(self.ast),
                data => {
                    break matches!(
                        data,
                        ExprData::TsAsExpression(_) | ExprData::TsSatisfiesExpression(_)
                    );
                }
            };
        }
    }

    // TS6 and TS7 look at the token after `?` when parsing an `as` or
    // `satisfies` type. If it can start a type, `?` starts the conditional.
    // Otherwise, `?` becomes part of a nullable type (`T?`).
    // `x as T ? true : false` is safe because `true` can start a type.
    // A regexp cannot, so we need `(x as T) ? /a/ : false`.
    //
    // TS also looks inside parentheses, so `(/a/)` still needs a grouped cast.
    // `-` can start a type only when followed by a numeric or bigint literal.
    //
    // TS6 (6.0.3): type lookahead and nullable `?` parsing:
    // https://github.com/microsoft/TypeScript/blob/050880ce59e30b356b686bd3144efe24f875ebc8/src/compiler/parser.ts#L4659-L4750
    // TS7 (7.0.2): type lookahead:
    // https://github.com/microsoft/TypeScript/blob/1e4744d68260a7cb91b62b12edc3f6a2187faaf1/tsc/internal/parser/parser.go#L6210-L6242
    // TS7: nullable `?` parsing:
    // https://github.com/microsoft/TypeScript/blob/1e4744d68260a7cb91b62b12edc3f6a2187faaf1/tsc/internal/parser/parser.go#L2719-L2755
    fn expr_can_start_ts_type(&self, mut expr: Expr) -> bool {
        loop {
            expr = match self.ast.expr_data(expr) {
                ExprData::MemberExpression(expression) => expression.object(self.ast),
                ExprData::CallExpression(expression) => expression.callee(self.ast),
                ExprData::ChainExpression(expression) => expression.expression(self.ast),
                ExprData::TaggedTemplateExpression(expression) => expression.tag(self.ast),
                ExprData::BinaryExpression(expression) => expression.left(self.ast),
                ExprData::LogicalExpression(expression) => expression.left(self.ast),
                ExprData::ConditionalExpression(expression) => expression.test(self.ast),
                ExprData::SequenceExpression(expression) => {
                    let Some(first) = expression.expressions(self.ast).get_node(self.ast, 0) else {
                        break true;
                    };
                    first
                }
                ExprData::AssignmentExpression(expression) => {
                    match self.ast.assignment_target_data(expression.left(self.ast)) {
                        AssignmentTargetData::SimpleAssignmentTarget(target) => {
                            self.simple_assignment_target_expression(target)
                        }
                        AssignmentTargetData::ArrayAssignmentTarget(_)
                        | AssignmentTargetData::ObjectAssignmentTarget(_) => break true,
                    }
                }
                ExprData::UpdateExpression(expression) if !expression.prefix(self.ast) => {
                    self.simple_assignment_target_expression(expression.argument(self.ast))
                }
                ExprData::TsAsExpression(expression) => expression.expression(self.ast),
                ExprData::TsSatisfiesExpression(expression) => expression.expression(self.ast),
                ExprData::TsNonNullExpression(expression) => expression.expression(self.ast),
                ExprData::TsInstantiationExpression(expression) => expression.expression(self.ast),
                ExprData::ParenthesizedExpression(expression) => expression.expression(self.ast),
                ExprData::RegExpLiteral(_)
                | ExprData::PrivateIdentifier(_)
                | ExprData::Class(_)
                | ExprData::Super(_)
                | ExprData::UpdateExpression(_) => break false,
                ExprData::UnaryExpression(expression) => {
                    break match expression.operator(self.ast) {
                        UnaryOperator::LogicalNot | UnaryOperator::Typeof | UnaryOperator::Void => {
                            true
                        }
                        UnaryOperator::Negate => {
                            let argument = expression.argument(self.ast);
                            matches!(
                                self.ast.expr_data(argument),
                                ExprData::NumericLiteral(_) | ExprData::BigIntLiteral(_)
                            )
                        }
                        _ => false,
                    };
                }
                _ => break true,
            };
        }
    }

    fn expr_has_leading_line_terminator(&self, expr: Expr) -> bool {
        if self.next_comment_end == u32::MAX {
            return false;
        }
        // Locate the first token before scanning comments. Scanning at every
        // node on the left spine would make deep expressions quadratic.
        let offset = self.expr_first_token_offset(expr);
        self.has_leading_line_terminator_before(offset)
    }

    fn print_expr_without_leading_line_terminator(
        &mut self,
        expr: Expr,
        level: Precedence,
        context: ExprContext,
    ) {
        if self.expr_has_leading_line_terminator(expr) {
            self.print("(");
            self.print_expr(expr, Precedence::Lowest);
            self.print(")");
        } else {
            self.print_expr_with_context(expr, level, context);
        }
    }

    fn print_expr(&mut self, expr: Expr, level: Precedence) {
        self.print_expr_with_context(expr, level, ExprContext::empty());
    }

    fn print_grouped(&mut self, group: bool, span: Span, print: impl FnOnce(&mut Self)) {
        if !group {
            return print(self);
        }
        let forbid_in = self.forbid_in;
        self.forbid_in = false;
        self.add_source_mapping(span);
        self.js.push(b'(');
        print(self);
        self.js.push(b')');
        self.forbid_in = forbid_in;
    }

    #[inline]
    fn print_expr_leading_comments(&mut self, expr: Expr) {
        if self.next_comment_end == u32::MAX {
            return;
        }
        let offset = expr.span(self.ast).start;
        if self.next_comment_end <= offset {
            self.print_expr_comments(offset);
        }
    }

    #[cold]
    fn print_expr_comments(&mut self, offset: u32) {
        let start = self.js.len();
        self.print_comments_before_slow(offset, false, true);
        self.advance_expr_start(start);
    }

    // Leading comments and pure annotations leave the first token in the
    // same syntactic position, even when it belongs to a nested expression.
    fn advance_expr_start(&mut self, start: usize) {
        for offset in [
            &mut self.stmt_start,
            &mut self.export_default_start,
            &mut self.heritage_start,
            &mut self.arrow_expr_start,
            &mut self.for_init_start,
            &mut self.for_of_init_start,
        ] {
            if *offset == start {
                *offset = self.js.len();
            }
        }
    }

    fn print_expr_with_context(&mut self, expr: Expr, level: Precedence, context: ExprContext) {
        self.print_expr_leading_comments(expr);
        match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(e) => self.print_identifier_reference(e),
            ExprData::ThisExpression(_) => {
                self.print_space_before_identifier();
                self.add_source_mapping(expr.span(self.ast));
                self.print("this");
            }
            ExprData::Super(_) => {
                self.print_space_before_identifier();
                self.add_source_mapping(expr.span(self.ast));
                self.print("super");
            }
            ExprData::MetaProperty(e) => {
                self.add_source_mapping(expr.span(self.ast));
                self.print_identifier(self.ast.get_utf8(e.meta(self.ast).name(self.ast)));
                self.print(".");
                self.print_identifier(self.ast.get_utf8(e.property(self.ast).name(self.ast)));
            }
            ExprData::StringLiteral(e) => {
                let value = self.ast.get_wtf8(e.value(self.ast));
                if context.contains(ExprContext::PROPERTY_KEY) {
                    self.add_quoted_property_mapping(expr.span(self.ast), value.as_bytes());
                } else {
                    self.add_source_mapping(expr.span(self.ast));
                }
                self.print_quoted(value, true);
            }
            ExprData::NumericLiteral(e) => {
                self.add_source_mapping(expr.span(self.ast));
                self.print_number_expr(e, level)
            }
            ExprData::BigIntLiteral(e) => {
                self.print_space_before_identifier();
                self.add_source_mapping(expr.span(self.ast));
                self.print_bigint_literal(e);
            }
            ExprData::BooleanLiteral(e) => {
                self.print_space_before_identifier();
                self.add_source_mapping(expr.span(self.ast));
                self.print(if e.value(self.ast) { "true" } else { "false" });
            }
            ExprData::NullLiteral(_) => {
                self.print_space_before_identifier();
                self.add_source_mapping(expr.span(self.ast));
                self.print("null");
            }
            ExprData::RegExpLiteral(e) => {
                // Avoid starting a comment, JSX closing tag or "</script".
                if let Some(&last) = self.js.last()
                    && (last == b'/'
                        || (last == b'<' && self.ast.is_jsx())
                        || (self.options.inline_script
                            && last == b'<'
                            && self
                                .ast
                                .get_utf8(e.pattern(self.ast))
                                .get(..6)
                                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("script"))))
                {
                    self.print(" ");
                }
                self.add_source_mapping(expr.span(self.ast));
                self.print("/");
                self.print_raw_bytes(self.ast.get_utf8(e.pattern(self.ast)));
                self.print("/");
                self.print_raw_bytes(self.ast.get_utf8(e.flags(self.ast)));

                // The next identifier needs a separator or it would become
                // part of the regular expression flags.
                self.prev_token_end_requiring_space = self.js.len();
            }
            ExprData::TemplateLiteral(e) => self.print_template(e, false),
            ExprData::BinaryExpression(e) => {
                self.print_binaryish(Binaryish::Binary(e), level, context)
            }
            ExprData::LogicalExpression(e) => {
                self.print_binaryish(Binaryish::Logical(e), level, context)
            }
            ExprData::UnaryExpression(e) => {
                // Select the operand mode before printing to shorten the context live range.
                if context.contains(ExprContext::NO_INSTANTIATION) {
                    self.print_unary::<true>(e, level);
                } else {
                    self.print_unary::<false>(e, level);
                }
            }
            ExprData::UpdateExpression(e) => self.print_update(e, level),
            ExprData::AssignmentExpression(e) => {
                let at_stmt_start = self.js.len() == self.stmt_start;
                let at_arrow_start = self.js.len() == self.arrow_expr_start;
                let destructuring_at_start = (at_stmt_start || at_arrow_start)
                    && match self.ast.assignment_target_data(e.left(self.ast)) {
                        AssignmentTargetData::ObjectAssignmentTarget(_) => true,
                        AssignmentTargetData::ArrayAssignmentTarget(_) => false,
                        AssignmentTargetData::SimpleAssignmentTarget(_) => false,
                    };
                let wrap = level > Precedence::Assignment || destructuring_at_start;
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                self.print_assignment_target(e.left(self.ast));
                self.print_space();
                let operator = e.operator(self.ast);
                self.print_operator(OperatorCode::Assignment, operator.as_str());
                self.print_space();
                self.print_expr_with_context(
                    e.right(self.ast),
                    Precedence::Assignment,
                    context.comparison_tail(wrap),
                );
                if wrap {
                    self.print(")");
                }
            }
            ExprData::ConditionalExpression(e) => {
                let old_forbid_in = self.forbid_in;
                let wrap = level > Precedence::Conditional;
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                    self.forbid_in = false;
                }
                // TypeScript consumes `T ?` as a nullable type unless the next
                // expression can start a type. Group casts to end the type first.
                let test = e.test(self.ast);
                let consequent = e.consequent(self.ast);
                let mut test_context = ExprContext::empty();
                test_context.set(
                    ExprContext::WRAP_TS_CAST,
                    self.ast.is_ts()
                        && self.expr_ends_with_ts_cast(test)
                        && !self.expr_can_start_ts_type(consequent),
                );
                self.print_expr_with_context(test, Precedence::Conditional.next(), test_context);
                self.print_space();
                self.print("?");
                self.print_space();
                self.forbid_in = false;
                let key = context & ExprContext::PROPERTY_KEY;
                self.print_expr_with_context(consequent, Precedence::Yield, key);
                self.print_space();
                self.print(":");
                self.print_space();
                self.forbid_in = old_forbid_in && !wrap;
                self.print_expr_with_context(
                    e.alternate(self.ast),
                    Precedence::Yield,
                    context.comparison_tail(wrap) | key,
                );
                if wrap {
                    self.print(")");
                }
                self.forbid_in = old_forbid_in;
            }
            ExprData::SequenceExpression(e) => {
                let wrap = level >= Precedence::Comma;
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                let expressions = e.expressions(self.ast);
                let last_close = self.last_ts_close(
                    expressions
                        .iter()
                        .map(|slot| Some(self.ast.get_node_in_sub_range(slot))),
                );
                for (i, id) in expressions.iter().enumerate() {
                    if i != 0 {
                        self.print(",");
                        self.print_space();
                    }
                    let member_level = if self.options.minify {
                        Precedence::Lowest
                    } else {
                        Precedence::Assignment
                    };
                    let mut tail = if i < last_close {
                        ExprContext::WRAP_TS_COMPARISON
                    } else {
                        context.comparison_tail(wrap)
                    };
                    if i + 1 == expressions.len() {
                        tail |= context & ExprContext::PROPERTY_KEY;
                    }
                    let item = self.ast.get_node_in_sub_range(id);
                    self.print_expr_with_context(item, member_level, tail);
                }
                if wrap {
                    self.print(")");
                }
            }
            ExprData::MemberExpression(e) => {
                self.print_member(e, context.contains(ExprContext::IN_NEW_CALLEE))
            }
            ExprData::CallExpression(e) => {
                self.print_call(e, level, context.contains(ExprContext::IN_NEW_CALLEE))
            }
            ExprData::ChainExpression(e) => {
                let wrap =
                    level >= Precedence::Call || context.contains(ExprContext::IN_NEW_CALLEE);
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                let chain_context = context.instantiation_tail(wrap);
                self.print_expr_with_context(
                    e.expression(self.ast),
                    Precedence::Lowest,
                    chain_context,
                );
                if wrap {
                    self.print(")");
                }
            }
            ExprData::NewExpression(e) => self.print_new(e, level, context),
            ExprData::TaggedTemplateExpression(e) => {
                let pure = self.options.comments.annotations && e.pure(self.ast);
                let wrap = pure && level >= Precedence::Postfix;
                if wrap {
                    self.print("(");
                }
                if pure {
                    self.print_pure_annotation(e.span(self.ast));
                }
                let tag = e.tag(self.ast);
                let type_arguments = e.type_arguments(self.ast);
                let tag_level = if type_arguments.is_some() {
                    Precedence::Call
                } else {
                    Precedence::Postfix
                };
                if matches!(self.ast.expr_data(tag), ExprData::ChainExpression(_)) {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                    self.print_expr(tag, Precedence::Lowest);
                    self.print(")");
                } else {
                    let tag_context =
                        ExprContext::NO_INSTANTIATION | (context & ExprContext::IN_NEW_CALLEE);
                    self.print_expr_with_context(tag, tag_level, tag_context);
                }
                if let Some(args) = type_arguments {
                    self.print_ts_type_args(args);
                }
                self.print_template(e.quasi(self.ast), true);
                if wrap {
                    self.print(")");
                }
            }
            ExprData::ArrowFunctionExpression(e) => self.print_arrow(e, level, context),
            ExprData::ArrayExpression(e) => self.print_array(e),
            ExprData::ObjectExpression(e) => self.print_object(e, level),
            ExprData::ParenthesizedExpression(e) => {
                self.print_grouped(true, expr.span(self.ast), |p| {
                    p.print_expr_with_context(
                        e.expression(p.ast),
                        Precedence::Lowest,
                        context & ExprContext::PROPERTY_KEY,
                    );
                    p.print_comments_before(e.span(p.ast).end, false, true);
                });
            }
            ExprData::Function(e) => self.print_function(e),
            ExprData::Class(e) => self.print_class(e, false),
            ExprData::ImportExpression(e) => {
                self.print_grouped(
                    context.contains(ExprContext::IN_NEW_CALLEE),
                    e.span(self.ast),
                    |p| {
                        p.print_space_before_identifier();
                        p.add_source_mapping(e.span(p.ast));
                        p.print(if e.sync(p.ast) {
                            "import.sync"
                        } else {
                            match e.phase(p.ast) {
                                Some(ImportPhase::Source) => "import.source",
                                Some(ImportPhase::Defer) => "import.defer",
                                None => "import",
                            }
                        });
                        let mut args = ArrayVec::<_, 2>::new();
                        args.push(Argument::Expr(e.source(p.ast)));
                        if let Some(options) = e.options(p.ast) {
                            args.push(Argument::Expr(options));
                        }
                        p.print_argument_list(args.iter().copied(), e.span(p.ast));
                    },
                );
            }
            ExprData::AwaitExpression(e) => self.print_await(e, level, context),
            ExprData::YieldExpression(e) => {
                let wrap = level > Precedence::Assignment;
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                self.print_space_before_identifier();
                self.add_source_mapping(expr.span(self.ast));
                self.print("yield");
                if e.delegate(self.ast) {
                    self.print("*");
                }
                if let Some(value) = e.argument(self.ast) {
                    self.print_space();
                    self.print_expr_without_leading_line_terminator(
                        value,
                        Precedence::Yield,
                        context.comparison_tail(wrap),
                    );
                }
                if wrap {
                    self.print(")");
                }
            }
            ExprData::PrivateIdentifier(e) => {
                let name = self.ast.get_utf8(e.name(self.ast));
                self.print_mapped_name(expr.span(self.ast), name, NameKind::Private);
            }
            ExprData::TsAsExpression(e) => self.print_ts_cast(
                expr.span(self.ast),
                e.expression(self.ast),
                " as ",
                e.type_annotation(self.ast),
                level,
                context,
            ),
            ExprData::TsSatisfiesExpression(e) => self.print_ts_cast(
                expr.span(self.ast),
                e.expression(self.ast),
                " satisfies ",
                e.type_annotation(self.ast),
                level,
                context,
            ),
            ExprData::TsTypeAssertion(e) => self.print_ts_type_assertion(e, level, context),
            ExprData::TsNonNullExpression(e) => {
                self.print_ts_non_null(e, context.contains(ExprContext::IN_NEW_CALLEE))
            }
            ExprData::TsInstantiationExpression(e) => {
                let wrap =
                    level > Precedence::Call || context.contains(ExprContext::NO_INSTANTIATION);
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                let mut operand_context =
                    ExprContext::NO_INSTANTIATION | (context & ExprContext::IN_NEW_CALLEE);
                if wrap {
                    operand_context.remove(ExprContext::IN_NEW_CALLEE);
                }
                self.print_expr_with_context(
                    e.expression(self.ast),
                    Precedence::Call,
                    operand_context,
                );
                self.print_ts_type_args(e.type_arguments(self.ast));
                if wrap {
                    self.print(")");
                }
            }
            ExprData::JsxElement(e) => {
                let wrap = level >= Precedence::Postfix;
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                self.print_jsx_element(e);
                if wrap {
                    self.print(")");
                }
            }
            ExprData::JsxFragment(e) => {
                let wrap = level >= Precedence::Postfix;
                if wrap {
                    self.add_source_mapping(expr.span(self.ast));
                    self.print("(");
                }
                self.print_jsx_fragment(e);
                if wrap {
                    self.print(")");
                }
            }
        }
    }

    fn print_ts_cast(
        &mut self,
        span: Span,
        value: Expr,
        operator: &str,
        ty: TsType,
        level: Precedence,
        context: ExprContext,
    ) {
        let wrap = level > Precedence::Compare || context.contains(ExprContext::WRAP_TS_CAST);
        self.print_grouped(wrap, span, |p| {
            p.print_expr(value, Precedence::Compare);
            p.print(operator);
            p.print_ts_type(ty, TsTypePrecedence::Lowest);
        });
    }

    fn print_ts_non_null(&mut self, expression: TsNonNullExpression, in_new_callee: bool) {
        let operand = expression.expression(self.ast);
        let level = if matches!(self.ast.expr_data(operand), ExprData::ChainExpression(_)) {
            Precedence::Call
        } else {
            Precedence::Postfix
        };
        let mut context = ExprContext::NO_INSTANTIATION;
        context.set(ExprContext::IN_NEW_CALLEE, in_new_callee);
        self.print_expr_with_context(operand, level, context);
        self.print_operator(OperatorCode::TsNonNull, "!");
    }

    fn print_binaryish(
        &mut self,
        mut e: Binaryish,
        mut level: Precedence,
        mut context: ExprContext,
    ) {
        // Follow the left spine iteratively. Only unfinished right operands
        // need space on the stack.
        let stack_bottom = self.binary_stack.len();
        loop {
            let (left, operator, right) = e.parts(self.ast);
            let precedence = operator.precedence();
            let forbid_in = self.forbid_in;
            let wrap = level > precedence
                || (forbid_in && operator == BinaryishOperator::Binary(BinaryOperator::In))
                || (operator == BinaryishOperator::Binary(BinaryOperator::LessThan)
                    && context.contains(ExprContext::WRAP_TS_COMPARISON)
                    && self.ast.is_ts());
            if wrap {
                let span = match e {
                    Binaryish::Binary(b) => b.span(self.ast),
                    Binaryish::Logical(l) => l.span(self.ast),
                };
                self.add_source_mapping(span);
                self.js.push(b'(');
                self.forbid_in = false;
            }

            let left_data = self.ast.expr_data(left);
            let (left_level, right_level) =
                self.binary_operand_levels(operator, precedence, left_data, right);
            let right_context = context.inside_group(wrap)
                & (ExprContext::WRAP_TS_CAST
                    | ExprContext::NO_INSTANTIATION
                    | ExprContext::WRAP_TS_COMPARISON);
            let frame = BinaryFrame {
                right,
                operator,
                forbid_in,
                wrap,
                right_level,
                right_context,
            };
            level = left_level;
            context = operator.following_context();
            e = match left_data {
                ExprData::BinaryExpression(e) => Binaryish::Binary(e),
                ExprData::LogicalExpression(e) => Binaryish::Logical(e),
                _ => {
                    self.print_expr_with_context(left, level, context);
                    self.finish_binary(frame);
                    break;
                }
            };
            self.print_expr_leading_comments(left);
            self.binary_stack.push(frame);
        }

        while self.binary_stack.len() > stack_bottom {
            let frame = self.binary_stack.pop().unwrap();
            self.finish_binary(frame);
        }
    }

    fn binary_operand_levels(
        &self,
        operator: BinaryishOperator,
        level: Precedence,
        left: ExprData,
        right: Expr,
    ) -> (Precedence, Precedence) {
        match operator {
            BinaryishOperator::Logical(LogicalOperator::NullishCoalescing) => {
                // `??` cannot directly contain `||` or `&&`.
                let operand = |data: ExprData, normal| {
                    if matches!(data, ExprData::LogicalExpression(e)
                        if matches!(e.operator(self.ast), LogicalOperator::And | LogicalOperator::Or))
                    {
                        Precedence::Prefix
                    } else {
                        normal
                    }
                };
                (
                    operand(left, level),
                    operand(self.ast.expr_data(right), level.next()),
                )
            }
            BinaryishOperator::Binary(BinaryOperator::Exponent) => {
                // Exponentiation associates to the right and disallows unary left operands.
                let lhs = if matches!(
                    left,
                    ExprData::UnaryExpression(_)
                        | ExprData::AwaitExpression(_)
                        | ExprData::TsTypeAssertion(_)
                ) {
                    Precedence::Call
                } else {
                    level.next()
                };
                (lhs, level)
            }
            // Without a group, TypeScript can read `(a < b) > (c || d)` as a generic call.
            BinaryishOperator::Binary(BinaryOperator::GreaterThan)
                if matches!(left, ExprData::BinaryExpression(b) if b.operator(self.ast) == BinaryOperator::LessThan)
                    && self.ast.is_ts()
                    && !self.rejects_type_arguments(right) =>
            {
                (level.next(), level.next())
            }
            _ => (level, level.next()),
        }
    }

    // A newline that moves from before `>` to after it may turn two
    // comparisons into an instantiation followed by a new statement.
    #[cold]
    fn print_comments_before_gt(&mut self, right: Expr) {
        let start = right.span(self.ast).start;
        let before_gt = self.comments[self.next_comment..]
            .iter()
            .take_while(|comment| comment.span.end <= start)
            .find(|comment| {
                self.should_print_comment(**comment)
                    && self
                        .ast
                        .source()
                        .get(comment.span.end as usize..start as usize)
                        .is_some_and(|text| text.trim_start().starts_with('>'))
            });
        if let Some(comment) = before_gt {
            self.print_comments_before(comment.span.end, false, true);
        } else {
            self.print_space();
        }
    }

    fn finish_binary(&mut self, frame: BinaryFrame) {
        if frame.operator == BinaryishOperator::Binary(BinaryOperator::GreaterThan)
            && !self.options.comments.is_none()
            && self.next_comment_end != u32::MAX
            && self.ast.is_ts()
            && self.next_comment_end <= frame.right.span(self.ast).start
        {
            self.print_comments_before_gt(frame.right);
        } else {
            self.print_space();
        }
        match frame.operator {
            BinaryishOperator::Binary(op @ (BinaryOperator::In | BinaryOperator::Instanceof)) => {
                self.print_space_before_identifier();
                self.print(op.as_str());
            }
            BinaryishOperator::Binary(op) => {
                self.print_operator(OperatorCode::Binary(op), op.as_str())
            }
            BinaryishOperator::Logical(op) => self.print(op.as_str()),
        }
        self.print_space();
        self.print_expr_with_context(frame.right, frame.right_level, frame.right_context);
        if frame.wrap {
            self.js.push(b')');
            self.forbid_in = frame.forbid_in;
        }
    }

    // Keep prefix operand contexts outside the main expression dispatch.
    #[inline(never)]
    fn print_await(&mut self, e: AwaitExpression, level: Precedence, context: ExprContext) {
        let wrap = level > Precedence::Prefix;
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        self.print_space_before_identifier();
        self.add_source_mapping(e.span(self.ast));
        self.print("await");
        self.print_space();
        let operand_context = context.instantiation_tail(wrap);
        self.print_expr_with_context(e.argument(self.ast), Precedence::Prefix, operand_context);
        if wrap {
            self.print(")");
        }
    }

    #[inline(never)]
    fn print_ts_type_assertion(
        &mut self,
        e: TsTypeAssertion,
        level: Precedence,
        context: ExprContext,
    ) {
        let wrap = level > Precedence::Prefix;
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        self.print_ts_type_assertion_prefix(e.type_annotation(self.ast), e.span(self.ast));
        let operand_context = context.instantiation_tail(wrap);
        self.print_expr_with_context(e.expression(self.ast), Precedence::Prefix, operand_context);
        if wrap {
            self.print(")");
        }
    }

    fn print_unary<const NO_INSTANTIATION: bool>(&mut self, e: UnaryExpression, level: Precedence) {
        let wrap = level > Precedence::Prefix;
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        let operator = e.operator(self.ast);
        let op = operator.as_str();
        if matches!(
            operator,
            UnaryOperator::Typeof | UnaryOperator::Void | UnaryOperator::Delete
        ) {
            self.print_space_before_identifier();
            self.add_source_mapping(e.span(self.ast));
            self.print(op);
            self.print_space();
        } else {
            let operator_code = OperatorCode::Unary(operator);
            self.print_mapped_operator(operator_code, op, e.span(self.ast));
        }
        let operand_context = if NO_INSTANTIATION && !wrap {
            ExprContext::NO_INSTANTIATION
        } else {
            ExprContext::empty()
        };
        self.print_expr_with_context(e.argument(self.ast), Precedence::Prefix, operand_context);
        if wrap {
            self.print(")");
        }
    }

    fn print_update(&mut self, e: UpdateExpression, level: Precedence) {
        let wrap = level >= Precedence::Postfix;
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        let operator = e.operator(self.ast);
        let op = operator.as_str();
        let operator_code = OperatorCode::Update(operator, e.prefix(self.ast));
        if e.prefix(self.ast) {
            self.print_mapped_operator(operator_code, op, e.span(self.ast));
            self.print_simple_assignment_target(e.argument(self.ast));
        } else {
            self.print_simple_assignment_target(e.argument(self.ast));
            self.print_space_before_operator(operator_code, op);
            self.add_source_mapping_end(e.span(self.ast), 2);
            self.print_operator_token(operator_code, op);
        }
        if wrap {
            self.print(")");
        }
    }

    fn print_member(&mut self, e: MemberExpression, in_new_callee: bool) {
        let object = e.object(self.ast);
        let object_data = self.ast.expr_data(object);
        let computed = e.computed(self.ast);
        let optional = e.optional(self.ast);
        // `let[0]` is ambiguous at the start of a statement because it can
        // begin a lexical declaration. A static member such as `let.foo`
        // doesn't have this ambiguity.
        let wrap_object = computed
            && (!self.options.minify
                || self.js.len() == self.stmt_start
                || self.js.len() == self.for_init_start)
            && matches!(
                object_data,
                ExprData::IdentifierReference(identifier)
                    if self.ast.get_utf8(identifier.name(self.ast)) == "let"
            );
        if wrap_object {
            self.add_source_mapping(object.span(self.ast));
            self.print("(");
        }
        let mut context = ExprContext::empty();
        context.set(ExprContext::IN_NEW_CALLEE, in_new_callee && !wrap_object);
        context.set(ExprContext::NO_INSTANTIATION, !optional || !computed);
        self.print_expr_with_context(
            object,
            if matches!(object_data, ExprData::NewExpression(_)) {
                Precedence::New
            } else {
                Precedence::Call
            },
            context,
        );
        if wrap_object {
            self.print(")");
        }
        let need_space_before_dot = self.need_space_before_dot == self.js.len();
        self.need_space_before_dot = usize::MAX;
        let property = e.property(self.ast);
        if optional {
            self.print("?.");
        }
        if computed {
            self.print("[");
            let old_forbid_in = self.forbid_in;
            self.forbid_in = false;
            self.print_property_key_expr(property, Precedence::Lowest);
            self.forbid_in = old_forbid_in;
            self.add_source_mapping_end(e.span(self.ast), 1);
            self.print("]");
        } else {
            if !optional {
                if need_space_before_dot {
                    // "1.toString" is a syntax error, so print
                    // "1 .toString" instead.
                    self.print(" ");
                }
                self.print(".");
            }
            self.print_property_key_plain(property);
        }
    }

    fn print_pure_annotation(&mut self, span: Span) {
        if self.js.last() == Some(&b'/') {
            self.print(" ");
        }
        let start = self.js.len();
        self.add_source_mapping(span);
        self.print("/* #__PURE__ */ ");
        self.advance_expr_start(start);
    }

    fn print_call(&mut self, e: CallExpression, level: Precedence, in_new_callee: bool) {
        let print_pure = self.options.comments.annotations && e.pure(self.ast);
        let wrap = level > Precedence::Call
            || in_new_callee
            || (print_pure && level >= Precedence::Postfix);
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        if print_pure {
            self.print_pure_annotation(e.span(self.ast));
        }
        let callee = e.callee(self.ast);
        let optional = e.optional(self.ast);
        let callee_level = if matches!(self.ast.expr_data(callee), ExprData::NewExpression(_)) {
            Precedence::New
        } else {
            Precedence::Call
        };
        let type_arguments = e.type_arguments(self.ast);
        let mut context = ExprContext::empty();
        context.set(ExprContext::NO_INSTANTIATION, !optional);
        self.print_expr_with_context(callee, callee_level, context);
        if optional {
            self.print("?.");
        }
        if let Some(args) = type_arguments {
            self.print_ts_type_args(args);
        }
        // The minifier can move a function from elsewhere into the callee
        // position. Map `(`, where stack traces report such a call, back to
        // the call site instead of the end of the callee.
        let span = e.span(self.ast);
        let callee_span = callee.span(self.ast);
        if !span.is_dummy()
            && !callee_span.is_dummy()
            && (callee_span.start < span.start || callee_span.end > span.end)
        {
            self.add_source_mapping(span);
        }
        self.print_arguments(e.arguments(self.ast), span);
        if wrap {
            self.print(")");
        }
    }

    fn print_new(&mut self, e: NewExpression, level: Precedence, context: ExprContext) {
        let print_pure = self.options.comments.annotations && e.pure(self.ast);
        let wrap = level > Precedence::New || (print_pure && level >= Precedence::Postfix);
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        if print_pure {
            self.print_pure_annotation(e.span(self.ast));
        }
        self.print_space_before_identifier();
        self.add_source_mapping(e.span(self.ast));
        self.print("new");
        self.print_space();
        let callee = e.callee(self.ast);
        let type_arguments = e.type_arguments(self.ast);
        let arguments = e.arguments(self.ast);
        let print_arguments = !self.options.minify
            || !arguments.is_empty()
            || type_arguments.is_some() && level > Precedence::Assignment
            || level >= Precedence::Postfix && !context.contains(ExprContext::OMIT_NESTED_NEW_ARGS);
        let mut callee_context = ExprContext::NO_INSTANTIATION | ExprContext::IN_NEW_CALLEE;
        // Keep the inner argument list so outer type arguments stay on the outer `new`.
        callee_context.set(
            ExprContext::OMIT_NESTED_NEW_ARGS,
            !print_arguments && type_arguments.is_none(),
        );
        self.print_expr_with_context(callee, Precedence::New, callee_context);
        if let Some(args) = type_arguments {
            self.print_ts_type_args(args);
        }
        // Generic constructors need `()` before an enclosing operator, but
        // delimiters such as `;`, `,` and `)` safely end the type arguments.
        if print_arguments {
            self.print_arguments(arguments, e.span(self.ast));
        }
        if wrap {
            self.print(")");
        }
    }

    // A sign rejects type arguments even after a newline. An ordinary
    // value does so only on the same line. Be conservative with comments
    // that have not been printed yet.
    fn rejects_type_arguments(&self, expr: Expr) -> bool {
        let data = self.ast.expr_data(expr);
        if let ExprData::UnaryExpression(unary) = data {
            return matches!(
                unary.operator(self.ast),
                UnaryOperator::Positive | UnaryOperator::Negate
            );
        }
        if self.next_comment_end <= expr.span(self.ast).start {
            return false;
        }
        match data {
            ExprData::IdentifierReference(id) => !matches!(
                self.ast.get_utf8(id.name(self.ast)),
                "" | "as" | "satisfies" | "in" | "instanceof"
            ),
            ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_) => true,
            // Strings may print as templates, and regexps start with `/`.
            ExprData::RegExpLiteral(_) | ExprData::StringLiteral(_) => false,
            _ => Self::simple_ts_operand(data),
        }
    }

    fn simple_ts_operand(data: ExprData) -> bool {
        matches!(
            data,
            ExprData::IdentifierReference(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::ThisExpression(_)
                | ExprData::StringLiteral(_)
                | ExprData::RegExpLiteral(_)
        )
    }

    fn may_close_type_arguments(&self, expr: Expr) -> bool {
        let data = self.ast.expr_data(expr);
        let ExprData::BinaryExpression(binary) = data else {
            return !Self::simple_ts_operand(data);
        };
        if !Self::simple_ts_operand(self.ast.expr_data(binary.left(self.ast))) {
            return true;
        }
        let right = binary.right(self.ast);
        match binary.operator(self.ast) {
            BinaryOperator::GreaterThan
            | BinaryOperator::RightShift
            | BinaryOperator::UnsignedRightShift => !self.rejects_type_arguments(right),
            _ => !Self::simple_ts_operand(self.ast.expr_data(right)),
        }
    }

    // A list can contain `f(a < b, c > (d || e))`. Protect exposed comparisons
    // before the last possible closing angle. Keep the scan shallow by
    // treating complex items as potential type argument closers.
    fn last_ts_close(
        &self,
        items: impl DoubleEndedIterator<Item = Option<Expr>> + ExactSizeIterator,
    ) -> usize {
        if !self.ast.is_ts() || items.len() < 2 {
            return 0;
        }
        items
            .enumerate()
            .skip(1)
            .rfind(|(_, item)| item.is_some_and(|e| self.may_close_type_arguments(e)))
            .map_or(0, |(i, _)| i)
    }

    fn argument_expr(&self, arg: Argument) -> Expr {
        match self.ast.argument_data(arg) {
            ArgumentData::Expr(e) => e,
            ArgumentData::SpreadElement(s) => s.argument(self.ast),
        }
    }

    fn print_list_argument(&mut self, arg: Argument, more: bool) {
        self.print_list_argument_at(arg, Precedence::Assignment, more);
    }

    fn print_list_argument_at(&mut self, arg: Argument, level: Precedence, more: bool) {
        if arg.as_spread_element(self.ast).is_some() {
            self.print("...");
        }
        let expr = self.argument_expr(arg);
        self.print_expr_with_context(expr, level, ExprContext::before_comma(more));
    }

    // V8 also rejects the assignment as the operand of `yield`, for example
    // `f({a: 1}, yield [b] = c)`, so look through `yield` and `yield*`.
    fn is_destructuring_assignment(&self, mut expr: Expr) -> bool {
        while let Some(e) = expr.as_yield_expression(self.ast) {
            match e.argument(self.ast) {
                Some(argument) => expr = argument,
                None => return false,
            }
        }
        expr.as_assignment_expression(self.ast).is_some_and(|e| {
            !matches!(
                self.ast.assignment_target_data(e.left(self.ast)),
                AssignmentTargetData::SimpleAssignmentTarget(_)
            )
        })
    }

    // V8 accepts `f(x, [b] = c)`, but rejects `f({a: 1}, [b] = c)` with "Invalid
    // destructuring assignment target", although the grammar allows both. Treat only
    // arguments without nested literals as safe.
    fn keeps_destructuring_unwrapped(&self, arg: Argument) -> bool {
        match self.ast.argument_data(arg) {
            ArgumentData::Expr(e) => matches!(
                self.ast.expr_data(e),
                ExprData::IdentifierReference(_)
                    | ExprData::ThisExpression(_)
                    | ExprData::StringLiteral(_)
                    | ExprData::NumericLiteral(_)
                    | ExprData::BigIntLiteral(_)
                    | ExprData::BooleanLiteral(_)
                    | ExprData::NullLiteral(_)
            ),
            ArgumentData::SpreadElement(_) => false,
        }
    }

    fn print_arguments(&mut self, args: SubRange<Argument>, span: Span) {
        let ast = self.ast;
        self.print_argument_list(args.iter().map(|id| ast.get_node_in_sub_range(id)), span);
    }

    // Calls, constructors and dynamic imports have the same comma and comment boundaries.
    fn print_argument_list(
        &mut self,
        args: impl DoubleEndedIterator<Item = Argument> + ExactSizeIterator + Clone,
        span: Span,
    ) {
        let close_offset = span.end.saturating_sub(1);
        let empty = args.len() == 0;
        let old_forbid_in = self.forbid_in;
        self.forbid_in = false;
        self.print("(");
        let multiline = !self.options.minify
            && !empty
            && self.next_comment_end <= close_offset
            && self.has_direct_argument_comments(args.clone(), close_offset);
        if multiline {
            self.indent += 1;
            self.print_newline();
        }
        let last_close = self.last_ts_close(args.clone().map(|arg| Some(self.argument_expr(arg))));
        let mut wrap_destructuring = false;
        for (i, argument) in args.enumerate() {
            if i != 0 {
                self.print(",");
                if multiline {
                    self.print_newline();
                } else {
                    self.print_space();
                }
            }
            if multiline {
                self.print_comments_before(argument.span(self.ast).start, true, true);
                self.print_indent();
            }
            let level = if wrap_destructuring
                && self.is_destructuring_assignment(self.argument_expr(argument))
            {
                Precedence::Conditional
            } else {
                Precedence::Assignment
            };
            self.print_list_argument_at(argument, level, i < last_close);
            wrap_destructuring |= !self.keeps_destructuring_unwrapped(argument);
        }
        if multiline {
            self.print_newline();
            self.discard_comments_before_trailing_comma(close_offset);
            self.print_comments_before(close_offset, true, true);
            self.indent -= 1;
            self.print_indent();
        } else if empty || self.options.minify {
            self.print_comments_before(close_offset, false, true);
        }
        self.add_source_mapping_at(span, close_offset);
        self.print(")");
        self.forbid_in = old_forbid_in;
    }

    fn print_array(&mut self, e: ArrayExpression) {
        let old_forbid_in = self.forbid_in;
        self.forbid_in = false;
        self.add_source_mapping(e.span(self.ast));
        self.print("[");
        let elements = e.elements(self.ast);
        let last_close = self.last_ts_close(elements.iter().map(|slot| {
            self.ast
                .get_node_in_sub_range(slot)
                .map(|arg| self.argument_expr(arg))
        }));
        for (i, id) in elements.iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            if let Some(arg) = self.ast.get_node_in_sub_range(id) {
                self.print_list_argument(arg, i < last_close);
            }
        }
        if !elements.is_empty()
            && self
                .ast
                .get_node_in_sub_range(elements.last().unwrap())
                .is_none()
        {
            self.print(",");
        }
        let close_offset = e.span(self.ast).end.saturating_sub(1);
        self.print_comments_before(close_offset, false, true);
        self.add_source_mapping_end(e.span(self.ast), 1);
        self.print("]");
        self.forbid_in = old_forbid_in;
    }

    fn print_object(&mut self, e: ObjectExpression, _level: Precedence) {
        let old_forbid_in = self.forbid_in;
        self.forbid_in = false;
        let wrap = self.js.len() == self.stmt_start || self.js.len() == self.arrow_expr_start;
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        self.add_source_mapping(e.span(self.ast));
        self.print("{");
        let props = e.properties(self.ast);
        if !props.is_empty() {
            self.print_space();
        }
        for (i, id) in props.iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let property = self.ast.get_node_in_sub_range(id);
            self.print_comments_before(property.span(self.ast).start, false, true);
            match self.ast.object_property_kind_data(property) {
                ObjectPropertyKindData::SpreadElement(s) => {
                    self.print("...");
                    self.print_expr(s.argument(self.ast), Precedence::Assignment);
                }
                ObjectPropertyKindData::ObjectProperty(p) => self.print_object_property(p),
            }
        }
        let close_offset = e.span(self.ast).end.saturating_sub(1);
        if self.next_comment_end <= close_offset
            && let Some(id) = props.last()
        {
            match self
                .ast
                .object_property_kind_data(self.ast.get_node_in_sub_range(id))
            {
                ObjectPropertyKindData::SpreadElement(s) => {
                    self.print_attached_trailing_comments(s.argument(self.ast).span(self.ast).end);
                }
                ObjectPropertyKindData::ObjectProperty(p)
                    if !p.method(self.ast)
                        && p.kind(self.ast) == PropertyKind::Init
                        && !self.can_use_shorthand_property(p) =>
                {
                    self.print_attached_trailing_comments(p.value(self.ast).span(self.ast).end);
                }
                _ => {}
            }
        }
        self.print_comments_before(close_offset, false, true);
        if !props.is_empty() {
            self.print_space();
        }
        self.add_source_mapping_end(e.span(self.ast), 1);
        self.print("}");
        if wrap {
            self.print(")");
        }
        self.forbid_in = old_forbid_in;
    }

    fn print_object_property(&mut self, p: ObjectProperty) {
        let kind = p.kind(self.ast);
        match kind {
            PropertyKind::Get => {
                self.print("get");
                if self.property_key_needs_modifier_space(p.key(self.ast), p.computed(self.ast)) {
                    self.print(" ");
                }
            }
            PropertyKind::Set => {
                self.print("set");
                if self.property_key_needs_modifier_space(p.key(self.ast), p.computed(self.ast)) {
                    self.print(" ");
                }
            }
            PropertyKind::Init => {}
        }
        if (p.method(self.ast) || kind != PropertyKind::Init)
            && let ExprData::Function(f) = self.ast.expr_data(p.value(self.ast))
        {
            if f.r#async(self.ast) {
                self.print("async ");
            }
            if f.generator(self.ast) {
                self.print("*");
            }
            self.print_property_key(p.key(self.ast), p.computed(self.ast));
            if let Some(t) = f.type_parameters(self.ast) {
                self.print_ts_type_params(t);
            }
            self.print_formal_parameters(f.params(self.ast), f.this_param(self.ast));
            if let Some(t) = f.return_type(self.ast) {
                self.print_ts_annotation(t);
            }
            self.print_space();
            let body = f.body(self.ast);
            self.print_function_body(body);
            if matches!(kind, PropertyKind::Get | PropertyKind::Set) {
                self.print_attached_trailing_comments(body.span(self.ast).end);
            }
            return;
        }
        self.print_property_key(p.key(self.ast), p.computed(self.ast));
        if !self.can_use_shorthand_property(p) {
            self.print(":");
            self.print_space();
            self.print_expr(p.value(self.ast), Precedence::Assignment);
        }
    }

    #[inline(always)]
    fn can_use_shorthand_property(&self, property: ObjectProperty) -> bool {
        property.shorthand(self.ast)
            && !property.computed(self.ast)
            && property.key(self.ast).is_identifier_name(self.ast)
    }

    fn print_property_key(&mut self, key: PropertyKey, computed: bool) {
        if computed {
            self.add_source_mapping(key.span(self.ast));
            self.print("[");
            self.print_comments_before(key.span(self.ast).start, false, true);
            self.print_property_key_expr(key, Precedence::Assignment);
            self.print("]");
        } else {
            self.print_property_key_plain(key);
        }
    }

    fn property_key_needs_modifier_space(&self, key: PropertyKey, computed: bool) -> bool {
        !self.options.minify
            || !computed
                && !matches!(
                    self.ast.property_key_data(key),
                    PropertyKeyData::Expr(expr)
                        if matches!(self.ast.expr_data(expr), ExprData::StringLiteral(_))
                )
    }

    fn print_property_key_expr(&mut self, key: PropertyKey, level: Precedence) {
        match self.ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(e) => self.print_mapped_name(
                key.span(self.ast),
                self.ast.get_utf8(e.name(self.ast)),
                NameKind::Property,
            ),
            // Literal and private keys must not consume expression-leading comments
            // after a property's modifiers have already been printed.
            PropertyKeyData::Expr(expression) => match self.ast.expr_data(expression) {
                ExprData::PrivateIdentifier(e) => {
                    let name = self.ast.get_utf8(e.name(self.ast));
                    self.print_mapped_name(key.span(self.ast), name, NameKind::Private);
                }
                ExprData::StringLiteral(e) => {
                    let value = self.ast.get_wtf8(e.value(self.ast));
                    self.add_quoted_property_mapping(key.span(self.ast), value.as_bytes());
                    self.print_quoted(value, true);
                }
                ExprData::NumericLiteral(e) => {
                    self.add_source_mapping(key.span(self.ast));
                    self.print_number_expr(e, Precedence::Lowest);
                }
                ExprData::BigIntLiteral(e) => {
                    self.add_source_mapping(key.span(self.ast));
                    self.print_bigint_literal(e);
                }
                _ => self.print_expr_with_context(expression, level, ExprContext::PROPERTY_KEY),
            },
        }
    }

    #[inline(always)]
    fn print_property_key_plain(&mut self, key: PropertyKey) {
        self.print_property_key_plain_data(key, self.ast.property_key_data(key));
    }

    #[inline(always)]
    fn print_property_key_plain_data(&mut self, key: PropertyKey, data: PropertyKeyData) {
        match data {
            PropertyKeyData::IdentifierName(value) => {
                let name = self.ast.get_utf8(value.name(self.ast));
                self.print_mapped_name(key.span(self.ast), name, NameKind::Property);
            }
            PropertyKeyData::Expr(expression) => match self.ast.expr_data(expression) {
                ExprData::StringLiteral(value) => {
                    let text = self.ast.get_wtf8(value.value(self.ast));
                    self.add_quoted_property_mapping(key.span(self.ast), text.as_bytes());
                    self.print_quoted(text, false);
                }
                ExprData::NumericLiteral(value) => {
                    self.add_source_mapping(key.span(self.ast));
                    self.print_number_property_key(value);
                }
                _ => self.print_property_key_expr(key, Precedence::Assignment),
            },
        }
    }

    fn print_number_property_key(&mut self, literal: NumericLiteral) {
        let value = literal.value(self.ast);
        let has_source_spelling = literal.raw(self.ast).is_some();
        let requires_string = value.is_sign_negative() || !value.is_finite();
        if !has_source_spelling && requires_string {
            let mut buffer = zmij_ecma::Buffer::new();
            let property_name = buffer.format(value);
            self.print_quoted(Wtf8::from_str(property_name), false);
            return;
        }

        self.print_number_literal(literal, Precedence::Lowest);
    }

    fn print_template(&mut self, e: TemplateLiteral, is_tagged: bool) {
        if !is_tagged || (self.builder.is_some() && e.span(self.ast).is_dummy()) {
            self.add_source_mapping(e.span(self.ast));
        }
        self.print("`");
        let quasis = e.quasis(self.ast);
        let exprs = e.expressions(self.ast);
        for (i, id) in quasis.iter().enumerate() {
            let quasi = self.ast.get_node_in_sub_range(id);
            let raw = self.ast.get_utf8(quasi.raw(self.ast));
            if is_tagged {
                self.mark_synthetic_text(quasi.span(self.ast), raw.as_bytes());
                self.print_raw_bytes(raw);
            } else if !self.options.minify && !self.options.ascii_only && !raw.is_empty() {
                self.mark_synthetic_text(quasi.span(self.ast), raw.as_bytes());
                self.print_script_text(raw.as_bytes());
            } else {
                let cooked = if quasi.is_cooked_undefined(self.ast) {
                    Wtf8::from_str(raw)
                } else {
                    self.ast.get_wtf8(quasi.cooked(self.ast))
                };
                self.mark_synthetic_text(quasi.span(self.ast), cooked.as_bytes());
                self.needs_column_scan |= quote_template_body_into(
                    &mut self.js,
                    cooked,
                    self.options.ascii_only,
                    self.options.inline_script,
                );
            }
            if i < exprs.len() {
                self.print("${");
                self.print_expr(exprs.get_node(self.ast, i).unwrap(), Precedence::Lowest);
                let tail = quasis.get_node(self.ast, i + 1).unwrap();
                let span = tail.span(self.ast);
                self.add_source_mapping_at(span, span.start.saturating_sub(1));
                self.print("}");
            }
        }
        self.print("`");
    }

    fn print_arrow(&mut self, e: ArrowFunctionExpression, level: Precedence, context: ExprContext) {
        let old_forbid_in = self.forbid_in;
        let wrap = level > Precedence::Assignment;
        if wrap {
            self.add_source_mapping(e.span(self.ast));
            self.print("(");
        }
        if old_forbid_in {
            self.forbid_in = false;
        }
        if e.r#async(self.ast) {
            self.print_space_before_identifier();
            self.add_source_mapping(e.span(self.ast));
            self.print("async");
            self.print_space();
        }
        let type_parameters = e.type_parameters(self.ast);
        if let Some(t) = type_parameters {
            self.add_source_mapping(t.span(self.ast));
            // Disambiguate singleton generic arrows from JSX. The comma is valid in TS too.
            let params = t.params(self.ast);
            let trailing_comma = match params.get_node(self.ast, 0) {
                Some(param) if params.len() == 1 => param.constraint(self.ast).is_none(),
                _ => false,
            };
            self.print_ts_type_params_with_trailing_comma(t, trailing_comma);
        }
        let params = e.params(self.ast);
        let return_type = e.return_type(self.ast);
        let bare_parameter =
            if self.options.minify && type_parameters.is_none() && return_type.is_none() {
                self.bare_arrow_parameter(params)
            } else {
                None
            };
        if let Some(identifier) = bare_parameter {
            self.print_binding_identifier(identifier);
        } else {
            self.print_formal_parameters(params, None);
        }
        if let Some(t) = return_type {
            self.print_ts_annotation(t);
        }
        self.print_space();
        self.print("=>");
        self.print_space();
        match self.ast.arrow_function_body_data(e.body(self.ast)) {
            ArrowFunctionBodyData::FunctionBody(body) => self.print_function_body(body),
            ArrowFunctionBodyData::Expr(value) => {
                if old_forbid_in && !wrap {
                    self.forbid_in = true;
                }
                if self.next_comment_end != u32::MAX {
                    let span = value.span(self.ast);
                    if self.next_comment_end <= span.start {
                        self.print_comments_before_slow(span.start, false, true);
                    }
                    if self.next_comment_end != u32::MAX && self.next_comment_end <= span.end {
                        let first_token_offset = self.expr_first_token_offset(value);
                        self.print_comments_before(first_token_offset, false, true);
                    }
                }
                let old_arrow_expr_start = self.arrow_expr_start;
                self.arrow_expr_start = self.js.len();
                self.print_expr_with_context(
                    value,
                    Precedence::Assignment,
                    context.comparison_tail(wrap),
                );
                self.arrow_expr_start = old_arrow_expr_start;
            }
        }
        if wrap {
            self.print(")");
        }
        self.forbid_in = old_forbid_in;
    }

    fn print_class(&mut self, c: Class, declaration: bool) {
        let is_expression = c.class_type(self.ast) == ClassType::ClassExpression;
        let offset = self.js.len();
        // The class can also start a longer base expression, as in
        // `extends (@dec class {}).Base`.
        let wrap = is_expression
            && (offset == self.stmt_start
                || offset == self.export_default_start
                || (offset == self.heritage_start && !c.decorators(self.ast).is_empty()));
        if wrap {
            self.add_source_mapping(c.span(self.ast));
            self.print("(");
        }
        if declaration {
            self.print_indent();
        }
        self.print_decorators(c.decorators(self.ast));
        self.add_source_mapping(c.span(self.ast));
        if c.declare(self.ast) {
            self.print("declare ");
        }
        if c.r#abstract(self.ast) {
            self.print("abstract ");
        }
        self.print_space_before_identifier();
        self.print("class");
        if let Some(id) = c.id(self.ast) {
            self.print(" ");
            self.print_binding_identifier(id);
        }
        if let Some(t) = c.type_parameters(self.ast) {
            self.print_ts_type_params(t);
        }
        if let Some(s) = c.super_class(self.ast) {
            self.print(" extends");
            self.print_space();
            let type_arguments = c.super_type_arguments(self.ast);
            self.heritage_start = self.js.len();
            self.print_expr_with_context(s, Precedence::Postfix, ExprContext::NO_INSTANTIATION);
            if let Some(t) = type_arguments {
                self.print_ts_type_args(t);
            }
        }
        let implements = c.implements(self.ast);
        if !implements.is_empty() {
            self.print(" implements ");
            for (i, id) in implements.iter().enumerate() {
                if i != 0 {
                    self.print(",");
                    self.print_space();
                }
                let item = self.ast.get_node_in_sub_range(id);
                self.print_expr(item.expression(self.ast), Precedence::Assignment);
                if let Some(t) = item.type_arguments(self.ast) {
                    self.print_ts_type_args(t);
                }
            }
        }
        self.print_space();
        let old_forbid_in = self.forbid_in;
        self.forbid_in = false;
        self.add_source_mapping(c.body(self.ast).span(self.ast));
        self.print("{");
        let body = c.body(self.ast).body(self.ast);
        if !body.is_empty() || !self.options.minify {
            self.print_newline();
        }
        self.indent += 1;
        for id in body.iter() {
            self.print_semicolon_if_needed();
            self.print_class_element(self.ast.get_node_in_sub_range(id));
        }
        self.needs_semicolon = false;
        self.print_comments_before(
            c.body(self.ast).span(self.ast).end.saturating_sub(1),
            true,
            true,
        );
        self.indent -= 1;
        self.print_indent();
        self.add_source_mapping_end(c.body(self.ast).span(self.ast), 1);
        self.print("}");
        self.forbid_in = old_forbid_in;
        if wrap {
            self.print(")");
        }
    }

    fn print_class_element(&mut self, element: ClassElement) {
        match self.ast.class_element_data(element) {
            ClassElementData::MethodDefinition(m) => {
                self.print_indent();
                self.print_decorators(m.decorators(self.ast));
                let f = m.value(self.ast);
                if m.accessibility(self.ast) != Accessibility::None
                    || m.r#static(self.ast)
                    || m.r#abstract(self.ast)
                    || m.r#override(self.ast)
                    || f.r#async(self.ast)
                    || matches!(
                        m.kind(self.ast),
                        MethodDefinitionKind::Get | MethodDefinitionKind::Set
                    )
                    || f.generator(self.ast)
                {
                    self.add_source_mapping(element.span(self.ast));
                }
                self.print_accessibility(m.accessibility(self.ast));
                if m.r#static(self.ast) {
                    self.print("static");
                    let f = m.value(self.ast);
                    if !self.options.minify
                        || m.r#abstract(self.ast)
                        || m.r#override(self.ast)
                        || f.r#async(self.ast)
                        || (!f.generator(self.ast)
                            && (!m.computed(self.ast)
                                || matches!(
                                    m.kind(self.ast),
                                    MethodDefinitionKind::Get | MethodDefinitionKind::Set
                                )))
                    {
                        self.print(" ");
                    }
                }
                if m.r#abstract(self.ast) {
                    self.print("abstract ");
                }
                if m.r#override(self.ast) {
                    self.print("override ");
                }
                let f = m.value(self.ast);
                if f.r#async(self.ast) {
                    self.print("async ");
                }
                match m.kind(self.ast) {
                    MethodDefinitionKind::Get | MethodDefinitionKind::Set => {
                        self.print(if m.kind(self.ast) == MethodDefinitionKind::Get {
                            "get"
                        } else {
                            "set"
                        });
                        if self.property_key_needs_modifier_space(
                            m.key(self.ast),
                            m.computed(self.ast),
                        ) {
                            self.print(" ");
                        }
                    }
                    _ => {}
                }
                if f.generator(self.ast) {
                    self.print("*");
                }
                self.print_property_key(m.key(self.ast), m.computed(self.ast));
                if m.optional(self.ast) {
                    self.print("?");
                }
                if let Some(t) = f.type_parameters(self.ast) {
                    self.print_ts_type_params(t);
                }
                self.print_formal_parameters(f.params(self.ast), f.this_param(self.ast));
                if let Some(t) = f.return_type(self.ast) {
                    self.print_ts_annotation(t);
                }
                self.print_space();
                self.print_function_body(f.body(self.ast));
                self.print_newline();
            }
            ClassElementData::TsMethodDefinition(m) => {
                self.print_indent();
                self.print_decorators(m.decorators(self.ast));
                let f = m.value(self.ast);
                if m.accessibility(self.ast) != Accessibility::None
                    || m.r#static(self.ast)
                    || m.r#abstract(self.ast)
                    || m.r#override(self.ast)
                    || f.r#async(self.ast)
                    || matches!(
                        m.kind(self.ast),
                        MethodDefinitionKind::Get | MethodDefinitionKind::Set
                    )
                    || f.generator(self.ast)
                {
                    self.add_source_mapping(element.span(self.ast));
                }
                self.print_accessibility(m.accessibility(self.ast));
                if m.r#static(self.ast) {
                    self.print("static");
                    let f = m.value(self.ast);
                    if !self.options.minify
                        || m.r#abstract(self.ast)
                        || m.r#override(self.ast)
                        || f.r#async(self.ast)
                        || (!f.generator(self.ast)
                            && (!m.computed(self.ast)
                                || matches!(
                                    m.kind(self.ast),
                                    MethodDefinitionKind::Get | MethodDefinitionKind::Set
                                )))
                    {
                        self.print(" ");
                    }
                }
                if m.r#abstract(self.ast) {
                    self.print("abstract ");
                }
                if m.r#override(self.ast) {
                    self.print("override ");
                }
                let f = m.value(self.ast);
                if f.r#async(self.ast) {
                    self.print("async ");
                }
                match m.kind(self.ast) {
                    MethodDefinitionKind::Get | MethodDefinitionKind::Set => {
                        self.print(if m.kind(self.ast) == MethodDefinitionKind::Get {
                            "get"
                        } else {
                            "set"
                        });
                        if self.property_key_needs_modifier_space(
                            m.key(self.ast),
                            m.computed(self.ast),
                        ) {
                            self.print(" ");
                        }
                    }
                    _ => {}
                }
                if f.generator(self.ast) {
                    self.print("*");
                }
                self.print_property_key(m.key(self.ast), m.computed(self.ast));
                if m.optional(self.ast) {
                    self.print("?");
                }
                if let Some(t) = f.type_parameters(self.ast) {
                    self.print_ts_type_params(t);
                }
                self.print_formal_parameters(f.params(self.ast), f.this_param(self.ast));
                if let Some(t) = f.return_type(self.ast) {
                    self.print_ts_annotation(t);
                }
                self.print_semicolon_after_statement();
            }
            ClassElementData::PropertyDefinition(p) => {
                self.print_indent();
                self.print_decorators(p.decorators(self.ast));
                if p.accessibility(self.ast) != Accessibility::None
                    || p.r#static(self.ast)
                    || p.r#abstract(self.ast)
                    || p.declare(self.ast)
                    || p.r#override(self.ast)
                    || p.readonly(self.ast)
                    || p.accessor(self.ast)
                {
                    self.add_source_mapping(element.span(self.ast));
                }
                self.print_accessibility(p.accessibility(self.ast));
                if p.r#static(self.ast) {
                    self.print("static ");
                }
                if p.r#abstract(self.ast) {
                    self.print("abstract ");
                }
                if p.declare(self.ast) {
                    self.print("declare ");
                }
                if p.r#override(self.ast) {
                    self.print("override ");
                }
                if p.readonly(self.ast) {
                    self.print("readonly ");
                }
                if p.accessor(self.ast) {
                    self.print("accessor");
                    if !self.options.minify || !p.computed(self.ast) {
                        self.print(" ");
                    }
                }
                self.print_property_key(p.key(self.ast), p.computed(self.ast));
                if p.optional(self.ast) {
                    self.print("?");
                }
                if p.definite(self.ast) {
                    self.print("!");
                }
                if let Some(t) = p.type_annotation(self.ast) {
                    self.print_ts_annotation(t);
                }
                if let Some(v) = p.value(self.ast) {
                    self.print_space();
                    self.print("=");
                    self.print_space();
                    self.print_expr(v, Precedence::Assignment);
                }
                self.print_semicolon_after_statement();
            }
            ClassElementData::StaticBlock(b) => {
                self.print_indent();
                self.add_source_mapping(element.span(self.ast));
                self.print("static");
                self.print_space();
                self.print("{");
                let body = b.body(self.ast);
                if !body.is_empty() {
                    self.print_newline();
                    self.indent += 1;
                    for id in body.iter() {
                        self.print_semicolon_if_needed();
                        self.print_stmt(self.ast.get_node_in_sub_range(id));
                    }
                    self.needs_semicolon = false;
                    self.indent -= 1;
                    self.print_indent();
                } else if !self.options.minify {
                    self.print_newline();
                    self.print_indent();
                }
                self.add_source_mapping_end(element.span(self.ast), 1);
                self.print("}");
                self.print_newline();
            }
            ClassElementData::TsIndexSignature(s) => {
                self.print_indent();
                self.add_source_mapping(element.span(self.ast));
                self.print_ts_index_signature(s);
                self.print_semicolon_after_statement();
            }
        }
    }

    fn print_decorators(&mut self, decorators: SubRange<Decorator>) {
        fn need_wrap(ast: &Ast<'_>, mut expression: Expr) -> bool {
            loop {
                match ast.expr_data(expression) {
                    ExprData::IdentifierReference(_) => return false,
                    ExprData::ParenthesizedExpression(_) => return false,
                    ExprData::CallExpression(call) => expression = call.callee(ast),
                    ExprData::TsNonNullExpression(assertion) => {
                        expression = assertion.expression(ast)
                    }
                    ExprData::MemberExpression(member) if !member.computed(ast) => {
                        let name = match ast.property_key_data(member.property(ast)) {
                            PropertyKeyData::IdentifierName(identifier) => {
                                ast.get_utf8(identifier.name(ast))
                            }
                            PropertyKeyData::Expr(expression) => match ast.expr_data(expression) {
                                ExprData::PrivateIdentifier(identifier) => {
                                    ast.get_utf8(identifier.name(ast))
                                }
                                _ => return true,
                            },
                        };
                        if !is_identifier_es5_and_esnext(name.as_bytes()) {
                            return true;
                        }
                        expression = member.object(ast);
                    }
                    _ => return true,
                }
            }
        }

        for id in decorators.iter() {
            let decorator = self.ast.get_node_in_sub_range(id);
            self.add_source_mapping(decorator.span(self.ast));
            self.print("@");
            let expression = decorator.expression(self.ast);
            let wrap = need_wrap(self.ast, expression);
            if wrap {
                self.print("(");
            }
            self.print_expr(expression, Precedence::Lowest);
            if wrap {
                self.print(")");
            }
            self.print_space();
            self.print_space_before_identifier();
        }
    }

    fn print_accessibility(&mut self, a: Accessibility) {
        match a {
            Accessibility::None => {}
            Accessibility::Public => self.print("public "),
            Accessibility::Private => self.print("private "),
            Accessibility::Protected => self.print("protected "),
        }
    }

    fn print_bigint_literal(&mut self, literal: BigIntLiteral) {
        let raw = self.ast.get_utf8(literal.raw(self.ast));
        debug_assert!(
            raw.bytes().all(|b| b < 0x80 && b != b'\n' && b != b'\r'),
            "bigint raw literal contained newline or non-ASCII: {raw:?}"
        );
        for byte in raw.bytes() {
            if byte != b'_' {
                self.js.push(byte);
            }
        }
        self.print("n");
    }

    fn print_number_literal(&mut self, literal: NumericLiteral, level: Precedence) {
        let value = literal.value(self.ast);
        assert!(
            !value.is_nan(),
            "NaN cannot be represented as a numeric literal"
        );
        if self.try_print_number_raw(literal) {
            return;
        }
        if value.is_infinite() {
            // Literal-only positions cannot use the `1 / 0` expression. Emit a canonical
            // overflowing numeric token derived from the authoritative value instead.
            if value.is_sign_negative() {
                self.print("-");
            } else {
                self.print_space_before_identifier();
            }
            self.print(INFINITY_LITERAL);
        } else {
            self.print_number_value(value, level);
        }
    }

    fn print_number_expr(&mut self, literal: NumericLiteral, level: Precedence) {
        if self.try_print_number_raw(literal) {
            return;
        }
        let value = literal.value(self.ast);
        self.print_number_value(value, level);
    }

    #[inline(always)]
    fn try_print_number_raw(&mut self, literal: NumericLiteral) -> bool {
        if self.options.minify || self.options.number_format != NumberFormat::Preserve {
            return false;
        }
        let Some(raw) = literal.raw(self.ast) else {
            return false;
        };
        let raw = self.ast.get_utf8(raw);

        self.print_space_before_identifier();
        self.print_ascii_bytes(raw);
        self.mark_raw_number_before_dot(raw);
        true
    }

    #[inline]
    fn mark_raw_number_before_dot(&mut self, raw: &str) {
        let mut has_digit = false;
        for &byte in raw.as_bytes() {
            if byte.is_ascii_digit() {
                has_digit = true;
            } else if byte != b'_' {
                return;
            }
        }
        if has_digit {
            self.need_space_before_dot = self.js.len();
        }
    }

    #[inline(always)]
    fn print_number_value(&mut self, value: f64, level: Precedence) {
        if !value.is_finite() {
            self.print_non_finite_number_expr(value, level);
            return;
        }
        if self.options.number_format != NumberFormat::Preserve
            && self.try_print_number_with_format(value, level)
        {
            return;
        }
        if !value.is_sign_negative() {
            self.print_space_before_identifier();
            self.print_non_negative_float(value);
        } else {
            self.print_signed_finite_number(value, level, |printer| {
                printer.print_non_negative_float(value.abs());
            });
        }
    }

    #[cold]
    fn try_print_number_with_format(&mut self, value: f64, level: Precedence) -> bool {
        let (prefix, bits_per_digit, alphabet) = match self.options.number_format {
            NumberFormat::Preserve => return false,
            NumberFormat::Decimal => {
                let abs_value = value.abs();
                self.print_signed_finite_number(value, level, |printer| {
                    printer.print_non_negative_number_as_decimal(abs_value);
                });
                return true;
            }
            NumberFormat::Binary => ("0b", 1, b"01".as_slice()),
            NumberFormat::Octal => ("0o", 3, b"01234567".as_slice()),
            NumberFormat::Hexadecimal { lowercase: true } => {
                ("0x", 4, b"0123456789abcdef".as_slice())
            }
            NumberFormat::Hexadecimal { lowercase: false } => {
                ("0x", 4, b"0123456789ABCDEF".as_slice())
            }
        };

        let abs_value = value.abs();
        let Some((mut integer, trailing_zero_digits)) =
            radix_integer_parts(abs_value, bits_per_digit)
        else {
            return false;
        };

        let digit_mask = (1_u64 << bits_per_digit) - 1;
        let mut digits = [0u8; 64];
        let mut start = digits.len();
        loop {
            start -= 1;
            digits[start] = alphabet[(integer & digit_mask) as usize];
            integer >>= bits_per_digit;
            if integer == 0 {
                break;
            }
        }
        self.print_signed_finite_number(value, level, |printer| {
            printer.print(prefix);
            printer.print_ascii_bytes(&digits[start..]);
            for _ in 0..trailing_zero_digits {
                printer.print("0");
            }
        });
        true
    }

    fn print_signed_finite_number(
        &mut self,
        value: f64,
        level: Precedence,
        print_absolute_value: impl FnOnce(&mut Self),
    ) {
        debug_assert!(value.is_finite());
        if !value.is_sign_negative() {
            self.print_space_before_identifier();
            print_absolute_value(self);
            return;
        }

        let wrap = level >= Precedence::Prefix;
        if wrap {
            self.print("(");
        }
        self.print_operator(OperatorCode::Unary(UnaryOperator::Negate), "-");
        print_absolute_value(self);
        if wrap {
            self.print(")");
        }
    }

    fn print_non_negative_number_as_decimal(&mut self, value: f64) {
        debug_assert!(!value.is_sign_negative());

        let mut buffer = zmij_ecma::Buffer::new();
        let formatted = buffer.format_finite(value);
        self.print_ascii_bytes(formatted);
        if formatted.bytes().all(|byte| byte.is_ascii_digit()) {
            self.need_space_before_dot = self.js.len();
        }
    }

    #[cold]
    fn print_non_finite_number_expr(&mut self, value: f64, level: Precedence) {
        let requires_parentheses = level > Precedence::Multiply;
        if requires_parentheses && value == f64::INFINITY {
            self.print_space_before_identifier();
            self.print(INFINITY_LITERAL);
        } else {
            if requires_parentheses {
                self.print("(");
            }
            if value.is_nan() {
                self.print_space_before_identifier();
                self.print("0");
            } else {
                if value.is_sign_negative() {
                    self.print_operator(OperatorCode::Unary(UnaryOperator::Negate), "-");
                } else {
                    self.print_space_before_identifier();
                }
                self.print("1");
            }
            self.print_space();
            self.print("/");
            self.print_space();
            self.print("0");
            if requires_parentheses {
                self.print(")");
            }
        }
    }

    // Convert an integer to bytes without allocating.
    fn small_int_to_bytes(&mut self, mut n: i32) -> usize {
        let was_negative = n < 0;
        if was_negative {
            // Negating i32::MIN is not a concern because these integers are
            // floating-point exponents and never get that large.
            n = -n;
        }
        let mut start = self.int_to_bytes_buffer.len();

        // Write the number from the end of the buffer toward the front.
        loop {
            start -= 1;
            self.int_to_bytes_buffer[start] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        if was_negative {
            // Put the negative sign immediately before the digits.
            start -= 1;
            self.int_to_bytes_buffer[start] = b'-';
        }
        start
    }

    #[inline]
    fn print_non_negative_float(&mut self, abs_value: f64) {
        debug_assert!(abs_value.is_finite() && !abs_value.is_sign_negative());

        // Integers below 1e12 never use hexadecimal shortening and can be
        // formatted directly without going through `zmij_ecma` or buffer scans.
        if abs_value < 1_000_000_000_000.0 {
            let n = abs_value as u64;
            if n as f64 == abs_value {
                if n < 10 {
                    self.js.push(b'0' + n as u8);
                    self.need_space_before_dot = self.js.len();
                    return;
                }
                if n < 100 {
                    let idx = (n as usize) * 2;
                    self.js.extend_from_slice(&DIGIT_PAIRS[idx..idx + 2]);
                    self.need_space_before_dot = self.js.len();
                    return;
                }
                if n < 1000 {
                    let hi = (n / 100) as u8;
                    let lo = ((n % 100) as usize) * 2;
                    self.js
                        .extend_from_slice(&[b'0' + hi, DIGIT_PAIRS[lo], DIGIT_PAIRS[lo + 1]]);
                    self.need_space_before_dot = self.js.len();
                    return;
                }
                self.print_medium_integer(n);
                return;
            }
        }

        self.print_non_negative_float_slow(abs_value);
    }

    #[inline(never)]
    fn print_medium_integer(&mut self, mut n: u64) {
        debug_assert!((1000..1_000_000_000_000).contains(&n));

        let mut buf = [0u8; 16];
        let mut pos = buf.len();
        // For integers < 1e12, exponent form `<digits>e<zeros>` is strictly
        // shorter than plain decimal if and only if there are at least 3
        // trailing zeros (3..=9 -> 2 bytes `eN`; 10..=11 -> 3 bytes `eNN`).
        let has_exponent = n.is_multiple_of(1000);
        if has_exponent {
            n /= 1000;
            let mut zeros: u8 = 3;
            while n.is_multiple_of(10) {
                n /= 10;
                zeros += 1;
            }
            if zeros >= 10 {
                pos -= 2;
                buf[pos] = b'1';
                buf[pos + 1] = b'0' + (zeros - 10);
            } else {
                pos -= 1;
                buf[pos] = b'0' + zeros;
            }
            pos -= 1;
            buf[pos] = b'e';
        }

        while n >= 100 {
            let rem = ((n % 100) as usize) * 2;
            n /= 100;
            pos -= 2;
            buf[pos] = DIGIT_PAIRS[rem];
            buf[pos + 1] = DIGIT_PAIRS[rem + 1];
        }
        if n >= 10 {
            let idx = (n as usize) * 2;
            pos -= 2;
            buf[pos] = DIGIT_PAIRS[idx];
            buf[pos + 1] = DIGIT_PAIRS[idx + 1];
        } else {
            pos -= 1;
            buf[pos] = b'0' + n as u8;
        }

        self.js.extend_from_slice(&buf[pos..]);
        if !has_exponent {
            self.need_space_before_dot = self.js.len();
        }
    }

    #[inline(never)]
    fn print_non_negative_float_slow(&mut self, abs_value: f64) {
        // Format according to ECMAScript Number::toString, then copy into a
        // stack-backed mutable buffer so subsequent source-level shortening can
        // happen in place without allocating for every numeric literal. The
        // longest finite f64 representation produced by `zmij_ecma` is 24 bytes,
        // and every rewrite below preserves or reduces that length.
        let mut buffer = zmij_ecma::Buffer::new();
        let formatted = buffer.format_finite(abs_value).as_bytes();
        let mut result = ArrayVec::<u8, 24>::new();
        result
            .try_extend_from_slice(formatted)
            .expect("an ECMAScript f64 representation fits in 24 bytes");

        // The plus sign is optional in a positive JavaScript exponent.
        let e = result.iter().rposition(|&byte| byte == b'e');
        if let Some(e) = e
            && result.get(e + 1) == Some(&b'+')
        {
            result.remove(e + 1);
        }

        let dot = result.iter().position(|&byte| byte == b'.');
        if dot == Some(1) && result[0] == b'0' {
            // Simplify numbers beginning with "0.".
            let mut after_dot = 2;
            if self.options.minify {
                // "0.5" => ".5"
                result.remove(0);
                after_dot -= 1;
            }
            if result.get(after_dot) == Some(&b'0') {
                // Try exponent notation: "0.001" => "1e-3".
                let mut i = after_dot + 1;
                while result.get(i) == Some(&b'0') {
                    i += 1;
                }
                let remaining_len = result.len() - i;
                let start =
                    self.small_int_to_bytes(after_dot as i32 - i as i32 - remaining_len as i32);
                let exponent = &self.int_to_bytes_buffer[start..];

                // Only switch representations when it is actually shorter.
                if result.len() > remaining_len + 1 + exponent.len() {
                    result.copy_within(i.., 0);
                    result.truncate(remaining_len);
                    result.push(b'e');
                    result
                        .try_extend_from_slice(exponent)
                        .expect("the shorter exponent representation fits");
                }
            }
        } else if let Some(dot) = dot {
            // Try removing the decimal point and, when possible, the exponent.
            if let Some(e) = e {
                let integer_len = dot;
                let fraction_len = e - dot - 1;
                let parsed_exponent = parse_small_int(&result[e + 1..]);
                let exponent = parsed_exponent - fraction_len as i32;
                if (0..=2).contains(&exponent) {
                    // Small exponents can be replaced by appended zeros:
                    // "1.2e1" => "12", "1.2e2" => "120".
                    let new_len = integer_len + fraction_len + exponent as usize;
                    if result.len() >= new_len {
                        result.copy_within(dot + 1..e, dot);
                        result.truncate(integer_len + fraction_len);
                        while result.len() < new_len {
                            result.push(b'0');
                        }
                    }
                } else {
                    // "1.2e4" => "12e3"
                    let start = self.small_int_to_bytes(exponent);
                    let exponent_bytes = &self.int_to_bytes_buffer[start..];
                    if result.len() >= integer_len + fraction_len + 1 + exponent_bytes.len() {
                        result.copy_within(dot + 1..e, dot);
                        result.truncate(integer_len + fraction_len);
                        result.push(b'e');
                        result
                            .try_extend_from_slice(exponent_bytes)
                            .expect("the shorter exponent representation fits");
                    }
                }
            }
        } else if result.last() == Some(&b'0') {
            // Try exponent notation for trailing zeros: "1000" => "1e3".
            let mut i = result.len() - 1;
            while i > 0 && result[i - 1] == b'0' {
                i -= 1;
            }
            let start = self.small_int_to_bytes((result.len() - i) as i32);
            let exponent = &self.int_to_bytes_buffer[start..];

            // Only switch representations when it is actually shorter.
            if result.len() > i + 1 + exponent.len() {
                result.truncate(i);
                result.push(b'e');
                result
                    .try_extend_from_slice(exponent)
                    .expect("the shorter exponent representation fits");
            }
        }

        // Integers in this range may be one byte shorter in hexadecimal. The
        // upper bound is the largest relevant exactly representable f64 below
        // the point where conversion can no longer fit in u64.
        if self.options.minify
            && (1_000_000_000_000.0..=18_446_744_073_709_549_568.0).contains(&abs_value)
        {
            let as_int = abs_value as u64;
            if abs_value == as_int as f64 {
                let mut hex_buffer = [0u8; 16];
                let mut value = as_int;
                let mut start = hex_buffer.len();
                loop {
                    start -= 1;
                    hex_buffer[start] = b"0123456789abcdef"[(value & 15) as usize];
                    value >>= 4;
                    if value == 0 {
                        break;
                    }
                }
                if 2 + hex_buffer.len() - start < result.len() {
                    result.clear();
                    result
                        .try_extend_from_slice(b"0x")
                        .expect("the shorter hexadecimal representation fits");
                    result
                        .try_extend_from_slice(&hex_buffer[start..])
                        .expect("the shorter hexadecimal representation fits");
                }
            }
        }

        self.print_ascii_bytes(&result);

        // A following "." needs a separator if it could be parsed as a decimal
        // point.
        if !result
            .iter()
            .any(|&byte| matches!(byte, b'.' | b'e' | b'x'))
        {
            self.need_space_before_dot = self.js.len();
        }
    }

    fn print_import(&mut self, d: ImportDeclaration) {
        self.print("import");
        if d.phase(self.ast) == Some(ImportPhase::Source) {
            self.print(" source");
        } else if d.phase(self.ast) == Some(ImportPhase::Defer) {
            self.print(" defer");
        }
        if d.import_kind(self.ast) == ImportOrExportKind::Type {
            self.print(" type");
        }
        let specs = d.specifiers(self.ast);
        if specs.is_empty() {
            self.print_space();
            if d.import_kind(self.ast) == ImportOrExportKind::Type {
                self.print("{}");
                self.print_space();
                self.print("from");
                self.print_space();
            }
            self.add_source_mapping(d.source(self.ast).span(self.ast));
            self.print_quoted(self.ast.get_wtf8(d.source(self.ast).value(self.ast)), false);
        } else {
            self.print_space();
            let mut first = true;
            let mut named = Vec::new();
            for id in specs.iter() {
                match self
                    .ast
                    .import_declaration_specifier_data(self.ast.get_node_in_sub_range(id))
                {
                    ImportDeclarationSpecifierData::ImportDefaultSpecifier(s) => {
                        self.print_binding_identifier(s.local(self.ast));
                        first = false;
                    }
                    ImportDeclarationSpecifierData::ImportNamespaceSpecifier(s) => {
                        if !first {
                            self.print(",");
                            self.print_space();
                        }
                        self.print("*");
                        self.print_space();
                        self.print("as ");
                        self.print_binding_identifier(s.local(self.ast));
                        first = false;
                    }
                    ImportDeclarationSpecifierData::ImportSpecifier(s) => named.push(s),
                }
            }
            if !named.is_empty() {
                if !first {
                    self.print(",");
                    self.print_space();
                }
                self.print("{");
                self.print_space();
                for (i, s) in named.into_iter().enumerate() {
                    if i != 0 {
                        self.print(",");
                        self.print_space();
                    }
                    if s.import_kind(self.ast) == ImportOrExportKind::Type {
                        self.print("type ");
                    }
                    let imported = s.imported(self.ast);
                    self.print_module_name(imported);
                    let quoted = !self.options.minify
                        && self.ast.node_kind(imported.node_id()) == NodeKind::StringLiteral;
                    let local = self.ast.get_utf8(s.local(self.ast).name(self.ast));
                    if quoted || self.module_name(imported) != local {
                        self.print_space();
                        self.print_space_before_identifier();
                        self.print("as ");
                        self.print_binding_identifier(s.local(self.ast));
                    }
                }
                self.print_space();
                self.print("}");
            }
            self.print_space();
            self.print_space_before_identifier();
            self.print("from");
            self.print_space();
            self.add_source_mapping(d.source(self.ast).span(self.ast));
            self.print_quoted(self.ast.get_wtf8(d.source(self.ast).value(self.ast)), false);
        }
        self.print_import_attributes(d.attributes(self.ast), d.span(self.ast));
    }

    fn print_import_attributes(&mut self, attrs: SubRange<ImportAttribute>, span: Span) {
        if attrs.is_empty() {
            return;
        }

        self.print_space();
        self.add_source_mapping(span);
        self.print("with");
        self.print_space();
        self.print("{");
        self.print_space();
        for (i, id) in attrs.iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let a = self.ast.get_node_in_sub_range(id);
            let key = a.key(self.ast);
            if let ModuleExportNameData::StringLiteral(string) =
                self.ast.module_export_name_data(key)
            {
                self.add_source_mapping(key.span(self.ast));
                self.print_quoted(self.ast.get_wtf8(string.value(self.ast)), false);
            } else {
                self.print_module_name(key);
            }
            self.print(":");
            self.print_space();
            self.add_source_mapping(a.value(self.ast).span(self.ast));
            self.print_quoted(self.ast.get_wtf8(a.value(self.ast).value(self.ast)), false);
        }
        self.print_space();
        self.add_source_mapping_end(span, 0);
        self.print("}");
    }

    fn print_module_name(&mut self, name: ModuleExportName) {
        match self.ast.module_export_name_data(name) {
            ModuleExportNameData::IdentifierName(i) => {
                let text = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(name.span(self.ast), text, NameKind::Identifier)
            }
            ModuleExportNameData::StringLiteral(s) => {
                let text = self.ast.get_wtf8(s.value(self.ast));
                self.add_source_mapping(name.span(self.ast));
                if let Some(text) = text
                    .as_str()
                    .filter(|text| self.options.minify && is_identifier(text.as_bytes()))
                {
                    self.print_identifier(text)
                } else {
                    self.print_quoted(text, false)
                }
            }
        }
    }

    fn print_export_named(&mut self, d: ExportNamedDeclaration) {
        self.print_indent();
        self.add_source_mapping(d.span(self.ast));
        let declaration = d.declaration(self.ast);
        self.print("export");
        if let Some(decl) = declaration {
            let decorated_class = matches!(
                self.ast.decl_data(decl),
                DeclData::Class(class) if !class.decorators(self.ast).is_empty()
            );
            if decorated_class {
                self.print_space();
            } else {
                self.print(" ");
            }
        } else if d.export_kind(self.ast) == ImportOrExportKind::Type {
            self.print(" type ");
        } else {
            self.print_space();
        }
        if let Some(decl) = declaration {
            if let DeclData::Class(class) = self.ast.decl_data(decl) {
                self.print_class(class, false);
            } else {
                self.print_decl(decl);
            }
            self.print_decl_terminator(decl);
            return;
        }
        self.print("{");
        let specs = d.specifiers(self.ast);
        if !specs.is_empty() {
            self.print_space();
        }
        for (i, id) in specs.iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let s = self.ast.get_node_in_sub_range(id);
            if s.export_kind(self.ast) == ImportOrExportKind::Type {
                self.print("type ");
            }
            let local = s.local(self.ast);
            let exported = s.exported(self.ast);
            self.print_module_name(local);
            let preserve_kind = !self.options.minify
                && self.ast.node_kind(local.node_id()) != self.ast.node_kind(exported.node_id());
            if preserve_kind || self.module_name(local) != self.module_name(exported) {
                self.print_space();
                self.print_space_before_identifier();
                self.print("as");
                if matches!(
                    self.ast.module_export_name_data(exported),
                    ModuleExportNameData::IdentifierName(_)
                ) {
                    self.print(" ");
                } else {
                    self.print_space();
                }
                self.print_module_name(exported);
            }
        }
        if !specs.is_empty() {
            self.print_space();
        }
        self.print("}");
        if let Some(source) = d.source(self.ast) {
            self.print_space();
            self.print_space_before_identifier();
            self.print("from");
            self.print_space();
            self.add_source_mapping(source.span(self.ast));
            self.print_quoted(self.ast.get_wtf8(source.value(self.ast)), false);
        }
        self.print_import_attributes(d.attributes(self.ast), d.span(self.ast));
        self.print_semicolon_after_statement();
    }

    fn print_export_default(&mut self, d: ExportDefaultDeclaration) {
        self.print_indent();
        self.add_source_mapping(d.span(self.ast));
        self.print("export default");
        let decorated_class = matches!(
            self.ast
                .export_default_declaration_kind_data(d.declaration(self.ast)),
            ExportDefaultDeclarationKindData::Class(class)
                if !class.decorators(self.ast).is_empty()
        );
        if decorated_class
            || matches!(
                self.ast
                    .export_default_declaration_kind_data(d.declaration(self.ast)),
                ExportDefaultDeclarationKindData::Expr(_)
            )
        {
            self.print_space();
        } else {
            self.print(" ");
        }
        self.export_default_start = self.js.len();
        match self
            .ast
            .export_default_declaration_kind_data(d.declaration(self.ast))
        {
            ExportDefaultDeclarationKindData::Function(f) => {
                self.print_function(f);
                self.print_newline();
            }
            ExportDefaultDeclarationKindData::TsFunction(f) => {
                self.print_ts_function(f, false);
                self.print_semicolon_after_statement();
            }
            ExportDefaultDeclarationKindData::Class(c) => {
                self.print_class(c, false);
                self.print_newline();
            }
            ExportDefaultDeclarationKindData::TsInterfaceDeclaration(i) => {
                self.print_ts_interface(i);
                self.print_newline();
            }
            ExportDefaultDeclarationKindData::Expr(e) => {
                self.export_default_start = self.js.len();
                self.print_expr(e, Precedence::Comma);
                self.print_semicolon_after_statement();
            }
        }
    }

    // TypeScript printing follows the same recursive shape as the JavaScript
    // printer. Keeping it here avoids a second representation or conversion.
    fn print_ts_annotation(&mut self, a: TsTypeAnnotation) {
        self.print(":");
        self.print_space();
        self.print_ts_type(a.type_annotation(self.ast), TsTypePrecedence::Lowest);
    }

    fn print_ts_type_params(&mut self, d: TsTypeParameterDeclaration) {
        self.print_ts_type_params_with_trailing_comma(d, false);
    }

    fn print_ts_type_params_with_trailing_comma(
        &mut self,
        d: TsTypeParameterDeclaration,
        trailing_comma: bool,
    ) {
        self.print_operator(OperatorCode::TsTypeOpen, "<");
        for (i, id) in d.params(self.ast).iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let p = self.ast.get_node_in_sub_range(id);
            if p.r#const(self.ast) {
                self.print("const ");
            }
            if p.r#in(self.ast) {
                self.print("in ");
            }
            if p.out(self.ast) {
                self.print("out ");
            }
            self.print_binding_identifier(p.name(self.ast));
            if let Some(t) = p.constraint(self.ast) {
                self.print(" extends ");
                self.print_ts_type(t, TsTypePrecedence::Lowest);
            }
            if let Some(t) = p.default(self.ast) {
                self.print_space();
                self.print("=");
                self.print_space();
                self.print_ts_type(t, TsTypePrecedence::Lowest);
            }
        }
        if trailing_comma {
            self.print(",");
        }
        self.print_operator(OperatorCode::TsTypeClose, ">");
    }

    fn print_ts_type_args(&mut self, d: TsTypeParameterInstantiation) {
        self.print_operator(OperatorCode::TsTypeOpen, "<");
        for (i, id) in d.params(self.ast).iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            self.print_ts_type(self.ast.get_node_in_sub_range(id), TsTypePrecedence::Lowest);
        }
        self.print_operator(OperatorCode::TsTypeClose, ">");
    }

    fn print_ts_type_assertion_prefix(&mut self, ty: TsType, span: Span) {
        self.print_mapped_operator(OperatorCode::TsTypeOpen, "<", span);
        self.print_ts_type(ty, TsTypePrecedence::Lowest);
        self.print_operator(OperatorCode::TsTypeClose, ">");
    }

    fn print_ts_type(&mut self, ty: TsType, level: TsTypePrecedence) {
        self.print_ts_type_with_context(ty, level, TsTypeContext::Default);
    }

    fn print_ts_type_with_context(
        &mut self,
        ty: TsType,
        level: TsTypePrecedence,
        context: TsTypeContext,
    ) {
        match self.ast.ts_type_data(ty) {
            TsTypeData::TsAnyKeyword(_)
            | TsTypeData::TsUnknownKeyword(_)
            | TsTypeData::TsNeverKeyword(_)
            | TsTypeData::TsVoidKeyword(_)
            | TsTypeData::TsNullKeyword(_)
            | TsTypeData::TsUndefinedKeyword(_)
            | TsTypeData::TsStringKeyword(_)
            | TsTypeData::TsNumberKeyword(_)
            | TsTypeData::TsBigIntKeyword(_)
            | TsTypeData::TsBooleanKeyword(_)
            | TsTypeData::TsSymbolKeyword(_)
            | TsTypeData::TsObjectKeyword(_)
            | TsTypeData::TsIntrinsicKeyword(_)
            | TsTypeData::TsThisType(_)
            | TsTypeData::TsJsDocUnknownType(_) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print(match self.ast.ts_type_data(ty) {
                    TsTypeData::TsAnyKeyword(_) => "any",
                    TsTypeData::TsUnknownKeyword(_) => "unknown",
                    TsTypeData::TsNeverKeyword(_) => "never",
                    TsTypeData::TsVoidKeyword(_) => "void",
                    TsTypeData::TsNullKeyword(_) => "null",
                    TsTypeData::TsUndefinedKeyword(_) => "undefined",
                    TsTypeData::TsStringKeyword(_) => "string",
                    TsTypeData::TsNumberKeyword(_) => "number",
                    TsTypeData::TsBigIntKeyword(_) => "bigint",
                    TsTypeData::TsBooleanKeyword(_) => "boolean",
                    TsTypeData::TsSymbolKeyword(_) => "symbol",
                    TsTypeData::TsObjectKeyword(_) => "object",
                    TsTypeData::TsIntrinsicKeyword(_) => "intrinsic",
                    TsTypeData::TsThisType(_) => "this",
                    TsTypeData::TsJsDocUnknownType(_) => "?",
                    _ => unreachable!(),
                });
            }
            TsTypeData::TsTypeReference(t) => {
                self.print_ts_type_name(t.type_name(self.ast));
                if let Some(a) = t.type_arguments(self.ast) {
                    self.print_ts_type_args(a);
                }
            }
            TsTypeData::TsTypeQuery(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print("typeof ");
                self.print_ts_query_name(t.expr_name(self.ast));
                if let Some(a) = t.type_arguments(self.ast) {
                    self.print_ts_type_args(a);
                }
            }
            TsTypeData::TsImportType(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print_ts_import_type(t);
            }
            TsTypeData::TsLiteralType(t) => self.print_ts_literal(t.literal(self.ast)),
            TsTypeData::TsTemplateLiteralType(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print("`");
                let qs = t.quasis(self.ast);
                let types = t.types(self.ast);
                for (i, id) in qs.iter().enumerate() {
                    let quasi = self.ast.get_node_in_sub_range(id);
                    let raw = self.ast.get_utf8(quasi.raw(self.ast)).as_bytes();
                    self.mark_synthetic_text(quasi.span(self.ast), raw);
                    self.print_script_text(raw);
                    if i < types.len() {
                        self.print("${");
                        self.print_ts_type(
                            types.get_node(self.ast, i).unwrap(),
                            TsTypePrecedence::Lowest,
                        );
                        if let Some(tail) = qs.get_node(self.ast, i + 1) {
                            let span = tail.span(self.ast);
                            self.add_source_mapping_at(span, span.start.saturating_sub(1));
                        }
                        self.print("}");
                    }
                }
                self.print("`");
            }
            TsTypeData::TsArrayType(t) => {
                let wrap = level > TsTypePrecedence::Postfix;
                if wrap {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("(");
                }
                self.print_ts_type(t.element_type(self.ast), TsTypePrecedence::Postfix);
                self.print("[]");
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsIndexedAccessType(t) => {
                let wrap = level > TsTypePrecedence::Postfix;
                if wrap {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("(");
                }
                self.print_ts_type(t.object_type(self.ast), TsTypePrecedence::Postfix);
                self.print("[");
                self.print_ts_type(t.index_type(self.ast), TsTypePrecedence::Lowest);
                self.print("]");
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsTupleType(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print("[");
                for (i, id) in t.element_types(self.ast).iter().enumerate() {
                    if i != 0 {
                        self.print(",");
                        self.print_space();
                    }
                    self.print_ts_tuple_element(self.ast.get_node_in_sub_range(id));
                }
                self.print("]");
            }
            TsTypeData::TsOptionalType(t) => {
                let wrap = level > TsTypePrecedence::Postfix;
                if wrap {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("(");
                }
                self.print_ts_type(t.type_annotation(self.ast), TsTypePrecedence::Postfix);
                self.print("?");
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsRestType(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print("...");
                self.print_ts_tuple_element(t.type_annotation(self.ast));
            }
            TsTypeData::TsJsDocNullableType(t) => {
                let postfix = t.postfix(self.ast);
                let annotation = t.type_annotation(self.ast);
                // Group bare identifiers so `(T?)` cannot be read as an optional parameter.
                let wrap = postfix
                    && matches!(
                        self.ast.ts_type_data(annotation),
                        TsTypeData::TsTypeReference(reference)
                            if reference.type_arguments(self.ast).is_none()
                                && reference.type_name(self.ast).is_identifier_reference(self.ast)
                    );
                if !postfix {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("?");
                } else if wrap {
                    self.add_source_mapping(ty.span(self.ast));
                }
                if wrap {
                    self.print("(");
                }
                self.print_ts_type(annotation, TsTypePrecedence::TypeOperator);
                if wrap {
                    self.print(")");
                }
                if postfix {
                    self.print("?");
                }
            }
            TsTypeData::TsJsDocNonNullableType(t) => {
                if !t.postfix(self.ast) {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("!");
                }
                self.print_ts_type(t.type_annotation(self.ast), TsTypePrecedence::TypeOperator);
                if t.postfix(self.ast) {
                    self.print("!");
                }
            }
            TsTypeData::TsUnionType(t) => {
                self.print_ts_type_list(ty.span(self.ast), TsTypeList::Union(t), level)
            }
            TsTypeData::TsIntersectionType(t) => {
                self.print_ts_type_list(ty.span(self.ast), TsTypeList::Intersection(t), level)
            }
            TsTypeData::TsConditionalType(t) => {
                let wrap = level > TsTypePrecedence::Conditional
                    || context == TsTypeContext::ExtendsClause;
                if wrap {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("(");
                }
                self.print_ts_type(t.check_type(self.ast), TsTypePrecedence::Union);
                self.print(" extends ");
                self.print_ts_type_with_context(
                    t.extends_type(self.ast),
                    TsTypePrecedence::Lowest,
                    TsTypeContext::ExtendsClause,
                );
                self.print(" ? ");
                self.print_ts_type(t.true_type(self.ast), TsTypePrecedence::Lowest);
                self.print(" : ");
                self.print_ts_type_with_context(
                    t.false_type(self.ast),
                    TsTypePrecedence::Lowest,
                    context.inside_group(wrap),
                );
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsInferType(t) => {
                let p = t.type_parameter(self.ast);
                let precedence = if p.constraint(self.ast).is_some()
                    && context != TsTypeContext::ExtendsClause
                {
                    TsTypePrecedence::Conditional
                } else {
                    TsTypePrecedence::TypeOperator
                };
                let wrap = level > precedence
                    || (context == TsTypeContext::BeforeConditionalQuestion
                        && p.constraint(self.ast).is_some());
                self.add_source_mapping(ty.span(self.ast));
                if wrap {
                    self.print("(");
                }
                self.print("infer ");
                self.print_binding_identifier(p.name(self.ast));
                if let Some(c) = p.constraint(self.ast) {
                    self.print(" extends ");
                    self.print_ts_type_with_context(
                        c,
                        TsTypePrecedence::Lowest,
                        TsTypeContext::ExtendsClause,
                    );
                }
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsTypeOperator(t) => {
                let wrap = level > TsTypePrecedence::TypeOperator;
                self.add_source_mapping(ty.span(self.ast));
                if wrap {
                    self.print("(");
                }
                self.print(t.operator(self.ast).as_str());
                self.print(" ");
                self.print_ts_type_with_context(
                    t.type_annotation(self.ast),
                    TsTypePrecedence::TypeOperator,
                    context.inside_group(wrap),
                );
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsParenthesizedType(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print("(");
                self.print_ts_type(t.type_annotation(self.ast), TsTypePrecedence::Lowest);
                self.print(")");
            }
            TsTypeData::TsFunctionType(t) => {
                let wrap = level > TsTypePrecedence::Function;
                if wrap {
                    self.add_source_mapping(ty.span(self.ast));
                    self.print("(");
                }
                if let Some(p) = t.type_parameters(self.ast) {
                    if !wrap {
                        self.add_source_mapping(ty.span(self.ast));
                    }
                    self.print_ts_type_params(p);
                }
                self.print_formal_parameters(t.params(self.ast), t.this_param(self.ast));
                self.print(" => ");
                self.print_ts_type_with_context(
                    t.return_type(self.ast).type_annotation(self.ast),
                    TsTypePrecedence::Function,
                    context.function_return(wrap),
                );
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsConstructorType(t) => {
                let wrap = level > TsTypePrecedence::Function;
                self.add_source_mapping(ty.span(self.ast));
                if wrap {
                    self.print("(");
                }
                if t.r#abstract(self.ast) {
                    self.print("abstract ");
                }
                self.print("new ");
                if let Some(p) = t.type_parameters(self.ast) {
                    self.print_ts_type_params(p);
                }
                self.print_formal_parameters(t.params(self.ast), None);
                self.print(" => ");
                self.print_ts_type_with_context(
                    t.return_type(self.ast).type_annotation(self.ast),
                    TsTypePrecedence::Function,
                    context.function_return(wrap),
                );
                if wrap {
                    self.print(")");
                }
            }
            TsTypeData::TsTypePredicate(t) => {
                self.add_source_mapping(ty.span(self.ast));
                if t.asserts(self.ast) {
                    self.print("asserts ");
                }
                match self
                    .ast
                    .ts_type_predicate_name_data(t.parameter_name(self.ast))
                {
                    TsTypePredicateNameData::IdentifierName(i) => {
                        self.print_identifier(self.ast.get_utf8(i.name(self.ast)))
                    }
                    TsTypePredicateNameData::TsThisType(_) => self.print("this"),
                };
                if let Some(a) = t.type_annotation(self.ast) {
                    self.print(" is ");
                    self.print_ts_type_with_context(
                        a.type_annotation(self.ast),
                        TsTypePrecedence::Lowest,
                        context,
                    );
                }
            }
            TsTypeData::TsTypeLiteral(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print_ts_type_members(t.members(self.ast));
            }
            TsTypeData::TsMappedType(t) => {
                self.add_source_mapping(ty.span(self.ast));
                self.print_ts_mapped(t);
            }
        }
    }

    fn print_ts_type_list(&mut self, span: Span, list: TsTypeList, level: TsTypePrecedence) {
        let (types, sep, precedence, member_precedence) = match list {
            TsTypeList::Union(t) => (
                t.types(self.ast),
                " | ",
                TsTypePrecedence::Union,
                TsTypePrecedence::Intersection,
            ),
            TsTypeList::Intersection(t) => (
                t.types(self.ast),
                " & ",
                TsTypePrecedence::Intersection,
                TsTypePrecedence::TypeOperator,
            ),
        };
        let wrap = level > precedence;
        if wrap {
            self.add_source_mapping(span);
            self.print("(");
        }
        if types.len() == 1 && !self.options.minify {
            if !wrap {
                self.add_source_mapping(span);
            }
            self.print(sep.trim());
            self.print_space();
        }
        let member_precedence = if self.options.minify {
            precedence
        } else {
            member_precedence
        };
        for (i, id) in types.iter().enumerate() {
            if i != 0 {
                self.print(sep);
            }
            self.print_ts_type(self.ast.get_node_in_sub_range(id), member_precedence);
        }
        if wrap {
            self.print(")");
        }
    }

    fn print_ts_type_name(&mut self, n: TsTypeName) {
        match self.ast.ts_type_name_data(n) {
            TsTypeNameData::IdentifierReference(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Identifier)
            }
            TsTypeNameData::TsQualifiedName(q) => self.print_ts_qualified(q),
        }
    }

    fn print_ts_qualified(&mut self, q: TsQualifiedName) {
        match self.ast.ts_qualified_name_left_data(q.left(self.ast)) {
            TsQualifiedNameLeftData::IdentifierReference(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Identifier)
            }
            TsQualifiedNameLeftData::IdentifierName(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Identifier)
            }
            TsQualifiedNameLeftData::BindingIdentifier(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Identifier)
            }
            TsQualifiedNameLeftData::ThisExpression(_) => {
                self.add_source_mapping(q.left(self.ast).span(self.ast));
                self.print("this");
            }
            TsQualifiedNameLeftData::TsQualifiedName(x) => self.print_ts_qualified(x),
        }
        self.print(".");
        let right = q.right(self.ast);
        let name = self.ast.get_utf8(right.name(self.ast));
        self.print_mapped_name(right.span(self.ast), name, NameKind::Identifier);
    }

    fn print_ts_import_type(&mut self, t: TsImportType) {
        self.print("import(");
        let source = t.source(self.ast);
        self.add_source_mapping(source.span(self.ast));
        self.print_quoted(self.ast.get_wtf8(source.value(self.ast)), false);
        if let Some(options) = t.options(self.ast) {
            self.print(",");
            self.print_space();
            self.print_expr(options, Precedence::Assignment);
        }
        self.print(")");
        if let Some(qualifier) = t.qualifier(self.ast) {
            self.print(".");
            self.print_ts_import_qualifier(qualifier);
        }
        if let Some(type_arguments) = t.type_arguments(self.ast) {
            self.print_ts_type_args(type_arguments);
        }
    }

    fn print_ts_import_qualifier(&mut self, q: TsImportTypeQualifier) {
        match self.ast.ts_import_type_qualifier_data(q) {
            TsImportTypeQualifierData::IdentifierName(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Identifier)
            }
            TsImportTypeQualifierData::TsQualifiedName(q) => self.print_ts_qualified(q),
        }
    }

    fn print_ts_query_name(&mut self, n: TsTypeQueryExprName) {
        match self.ast.ts_type_query_expr_name_data(n) {
            TsTypeQueryExprNameData::TsTypeName(n) => self.print_ts_type_name(n),
            TsTypeQueryExprNameData::ThisExpression(_) => self.print("this"),
            TsTypeQueryExprNameData::TsImportType(t) => self.print_ts_import_type(t),
        }
    }

    fn print_ts_literal(&mut self, l: TsLiteral) {
        match self.ast.ts_literal_data(l) {
            TsLiteralData::StringLiteral(s) => {
                self.add_source_mapping(l.span(self.ast));
                self.print_quoted(self.ast.get_wtf8(s.value(self.ast)), true)
            }
            TsLiteralData::NumericLiteral(n) => {
                self.add_source_mapping(l.span(self.ast));
                self.print_number_literal(n, Precedence::Lowest);
            }
            TsLiteralData::BigIntLiteral(n) => {
                self.add_source_mapping(l.span(self.ast));
                self.print_bigint_literal(n);
            }
            TsLiteralData::BooleanLiteral(b) => {
                self.add_source_mapping(l.span(self.ast));
                self.print(if b.value(self.ast) { "true" } else { "false" })
            }
            TsLiteralData::TemplateLiteral(t) => self.print_template(t, false),
            TsLiteralData::UnaryExpression(u) => self.print_ts_signed_numeric_literal(u),
        }
    }

    fn print_ts_signed_numeric_literal(&mut self, expression: UnaryExpression) {
        let operator = expression.operator(self.ast);
        let argument = expression.argument(self.ast);
        let ExprData::NumericLiteral(number) = self.ast.expr_data(argument) else {
            self.print_unary::<false>(expression, Precedence::Lowest);
            return;
        };
        if !matches!(operator, UnaryOperator::Negate | UnaryOperator::Positive) {
            self.print_unary::<false>(expression, Precedence::Lowest);
            return;
        }

        self.print_comments_before(argument.span(self.ast).start, false, true);
        let operator_code = OperatorCode::Unary(operator);
        self.print_mapped_operator(operator_code, operator.as_str(), expression.span(self.ast));

        self.add_source_mapping(argument.span(self.ast));
        self.print_number_literal(number, Precedence::Prefix);
    }

    fn print_ts_tuple_element(&mut self, e: TsTupleElement) {
        match self.ast.ts_tuple_element_data(e) {
            TsTupleElementData::TsType(t) => self.print_ts_type(t, TsTypePrecedence::Lowest),
            TsTupleElementData::TsNamedTupleMember(n) => {
                let label = n.label(self.ast);
                let name = self.ast.get_utf8(label.name(self.ast));
                self.print_mapped_name(label.span(self.ast), name, NameKind::Identifier);
                if n.optional(self.ast) {
                    self.print("?");
                }
                self.print(":");
                self.print_space();
                self.print_ts_type(n.element_type(self.ast), TsTypePrecedence::Lowest);
            }
        }
    }

    fn print_ts_type_members(&mut self, m: SubRange<TsTypeElement>) {
        self.print("{");
        if !m.is_empty() {
            self.print_newline();
        }
        self.indent += 1;
        for (index, id) in m.iter().enumerate() {
            self.print_indent();
            self.print_ts_type_element(self.ast.get_node_in_sub_range(id));
            // Type member separators must not affect deferred statement semicolons.
            if !self.options.minify || index + 1 < m.len() {
                self.print(";");
            }
            self.print_newline();
        }
        self.indent -= 1;
        self.print_indent();
        self.print("}");
    }

    fn print_ts_type_element(&mut self, e: TsTypeElement) {
        match self.ast.ts_type_element_data(e) {
            TsTypeElementData::TsPropertySignature(s) => {
                if s.readonly(self.ast) {
                    self.print("readonly ");
                }
                self.print_property_key(s.key(self.ast), s.computed(self.ast));
                if s.optional(self.ast) {
                    self.print("?");
                }
                if let Some(a) = s.type_annotation(self.ast) {
                    self.print_ts_annotation(a);
                }
            }
            TsTypeElementData::TsMethodSignature(s) => {
                match s.kind(self.ast) {
                    TsMethodSignatureKind::Get => self.print("get "),
                    TsMethodSignatureKind::Set => self.print("set "),
                    _ => {}
                }
                self.print_property_key(s.key(self.ast), s.computed(self.ast));
                if s.optional(self.ast) {
                    self.print("?");
                }
                if let Some(p) = s.type_parameters(self.ast) {
                    self.print_ts_type_params(p);
                }
                self.print_formal_parameters(s.params(self.ast), s.this_param(self.ast));
                if let Some(a) = s.return_type(self.ast) {
                    self.print_ts_annotation(a);
                }
            }
            TsTypeElementData::TsCallSignatureDeclaration(s) => {
                if let Some(p) = s.type_parameters(self.ast) {
                    self.print_ts_type_params(p);
                }
                self.print_formal_parameters(s.params(self.ast), s.this_param(self.ast));
                if let Some(a) = s.return_type(self.ast) {
                    self.print_ts_annotation(a);
                }
            }
            TsTypeElementData::TsConstructSignatureDeclaration(s) => {
                self.print("new ");
                if let Some(p) = s.type_parameters(self.ast) {
                    self.print_ts_type_params(p);
                }
                self.print_formal_parameters(s.params(self.ast), None);
                if let Some(a) = s.return_type(self.ast) {
                    self.print_ts_annotation(a);
                }
            }
            TsTypeElementData::TsIndexSignature(s) => self.print_ts_index_signature(s),
        }
    }

    fn print_ts_index_signature(&mut self, s: TsIndexSignature) {
        if s.r#static(self.ast) {
            self.print("static ");
        }
        if s.readonly(self.ast) {
            self.print("readonly ");
        }
        self.print("[");
        for (i, id) in s.parameters(self.ast).iter().enumerate() {
            if i != 0 {
                self.print(",");
                self.print_space();
            }
            let parameter = self.ast.get_node_in_sub_range(id);
            self.print_binding_identifier(parameter.name(self.ast));
            self.print_ts_annotation(parameter.type_annotation(self.ast));
        }
        self.print("]");
        self.print_ts_annotation(s.type_annotation(self.ast));
    }

    fn print_ts_mapped(&mut self, t: TsMappedType) {
        self.print("{");
        self.print_newline();
        self.indent += 1;
        self.print_indent();
        match t.readonly(self.ast) {
            TsMappedTypeModifier::True => self.print("readonly "),
            TsMappedTypeModifier::Plus => self.print("+readonly "),
            TsMappedTypeModifier::Minus => self.print("-readonly "),
            TsMappedTypeModifier::None => {}
        }
        self.print("[");
        self.print_binding_identifier(t.key(self.ast));
        self.print(" in ");
        self.print_ts_type(t.constraint(self.ast), TsTypePrecedence::Lowest);
        if let Some(n) = t.name_type(self.ast) {
            self.print(" as ");
            self.print_ts_type(n, TsTypePrecedence::Lowest);
        }
        self.print("]");
        match t.optional(self.ast) {
            TsMappedTypeModifier::True => self.print("?"),
            TsMappedTypeModifier::Plus => self.print("+?"),
            TsMappedTypeModifier::Minus => self.print("-?"),
            TsMappedTypeModifier::None => {}
        }
        if let Some(a) = t.type_annotation(self.ast) {
            self.print(":");
            self.print_space();
            self.print_ts_type(a, TsTypePrecedence::Lowest);
        }
        self.print(";");
        self.print_newline();
        self.indent -= 1;
        self.print_indent();
        self.print("}");
    }

    // TypeScript parses a leading unqualified `intrinsic` in a type alias body as a keyword.
    // Follow wrappers that print a child type first to find references that need grouping.
    fn is_leftmost_intrinsic_reference(&self, mut ty: TsType) -> bool {
        loop {
            ty = match self.ast.ts_type_data(ty) {
                TsTypeData::TsTypeReference(reference) => {
                    return matches!(
                        self.ast.ts_type_name_data(reference.type_name(self.ast)),
                        TsTypeNameData::IdentifierReference(identifier)
                            if self.ast.get_utf8(identifier.name(self.ast)) == "intrinsic"
                    );
                }
                TsTypeData::TsArrayType(array) => array.element_type(self.ast),
                TsTypeData::TsIndexedAccessType(access) => access.object_type(self.ast),
                TsTypeData::TsUnionType(union) => {
                    let Some(first) = union.types(self.ast).get_node(self.ast, 0) else {
                        return false;
                    };
                    first
                }
                TsTypeData::TsIntersectionType(intersection) => {
                    let Some(first) = intersection.types(self.ast).get_node(self.ast, 0) else {
                        return false;
                    };
                    first
                }
                TsTypeData::TsConditionalType(conditional) => conditional.check_type(self.ast),
                TsTypeData::TsJsDocNullableType(t) if t.postfix(self.ast) => {
                    t.type_annotation(self.ast)
                }
                TsTypeData::TsJsDocNonNullableType(t) if t.postfix(self.ast) => {
                    t.type_annotation(self.ast)
                }
                _ => return false,
            };
        }
    }

    fn print_ts_type_alias(&mut self, d: TsTypeAliasDeclaration) {
        self.add_source_mapping(d.span(self.ast));
        if d.declare(self.ast) {
            self.print("declare ");
        }
        self.print("type ");
        self.print_binding_identifier(d.id(self.ast));
        if let Some(p) = d.type_parameters(self.ast) {
            self.print_ts_type_params(p);
        }
        self.print_space();
        self.print("=");
        self.print_space();
        let annotation = d.type_annotation(self.ast);
        let wrap = self.is_leftmost_intrinsic_reference(annotation);
        if wrap {
            self.print("(");
        }
        self.print_ts_type(annotation, TsTypePrecedence::Lowest);
        if wrap {
            self.print(")");
        }
    }

    fn print_ts_interface(&mut self, d: TsInterfaceDeclaration) {
        self.add_source_mapping(d.span(self.ast));
        if d.declare(self.ast) {
            self.print("declare ");
        }
        self.print("interface ");
        self.print_binding_identifier(d.id(self.ast));
        if let Some(p) = d.type_parameters(self.ast) {
            self.print_ts_type_params(p);
        }
        let ex = d.extends(self.ast);
        if !ex.is_empty() {
            self.print(" extends ");
            for (i, id) in ex.iter().enumerate() {
                if i != 0 {
                    self.print(",");
                    self.print_space();
                }
                let h = self.ast.get_node_in_sub_range(id);
                self.print_expr(h.expression(self.ast), Precedence::Assignment);
                if let Some(a) = h.type_arguments(self.ast) {
                    self.print_ts_type_args(a);
                }
            }
        }
        self.print_space();
        self.print_ts_type_members(d.body(self.ast).body(self.ast));
    }

    fn print_ts_enum(&mut self, d: TsEnumDeclaration) {
        self.add_source_mapping(d.span(self.ast));
        if d.declare(self.ast) {
            self.print("declare ");
        }
        if d.is_const(self.ast) {
            self.print("const ");
        }
        self.print("enum ");
        self.print_binding_identifier(d.id(self.ast));
        self.print_space();
        self.add_source_mapping(d.body(self.ast).span(self.ast));
        self.print("{");
        let m = d.body(self.ast).members(self.ast);
        if !m.is_empty() {
            self.print_newline();
        }
        self.indent += 1;
        for (index, id) in m.iter().enumerate() {
            let x = self.ast.get_node_in_sub_range(id);
            self.print_indent();
            if x.computed(self.ast) {
                self.add_source_mapping(x.span(self.ast));
            }
            self.print_ts_enum_name(x.id(self.ast), x.computed(self.ast));
            if let Some(v) = x.initializer(self.ast) {
                self.print_space();
                self.print("=");
                self.print_space();
                self.print_expr(v, Precedence::Assignment);
            }
            if !self.options.minify || index + 1 < m.len() {
                self.print(",");
            }
            self.print_newline();
        }
        self.indent -= 1;
        self.print_indent();
        self.add_source_mapping_end(d.body(self.ast).span(self.ast), 1);
        self.print("}");
    }

    fn print_ts_enum_name(&mut self, n: TsEnumMemberName, computed: bool) {
        if computed {
            self.print("[");
            self.print_comments_before(n.span(self.ast).start, false, true);
        }
        match self.ast.ts_enum_member_name_data(n) {
            TsEnumMemberNameData::IdentifierName(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Identifier)
            }
            TsEnumMemberNameData::StringLiteral(s) => {
                self.add_source_mapping(s.span(self.ast));
                self.print_quoted(self.ast.get_wtf8(s.value(self.ast)), computed)
            }
            TsEnumMemberNameData::TemplateLiteral(t) => self.print_template(t, false),
        }
        if computed {
            self.print("]");
        }
    }

    fn print_ts_module(&mut self, d: TsModuleDeclaration) {
        self.add_source_mapping(d.span(self.ast));
        if d.declare(self.ast) {
            self.print("declare ");
        }
        self.print(match d.kind(self.ast) {
            TsModuleDeclarationKind::Namespace => "namespace ",
            TsModuleDeclarationKind::Module => "module ",
        });
        self.print_ts_module_name(d.id(self.ast));
        if let Some(attributes) = d.attributes(self.ast) {
            self.print(" with ");
            self.print_ts_type_members(attributes.members(self.ast));
        }
        if let Some(b) = d.body(self.ast) {
            if b.as_ts_module_block(self.ast).is_some() {
                self.print_space();
            }
            self.print_ts_module_body(b);
        }
    }

    fn print_ts_module_name(&mut self, n: TsModuleName) {
        match self.ast.ts_module_name_data(n) {
            TsModuleNameData::BindingIdentifier(i) => self.print_binding_identifier(i),
            TsModuleNameData::StringLiteral(s) => {
                self.add_source_mapping(s.span(self.ast));
                self.print_quoted(self.ast.get_wtf8(s.value(self.ast)), false)
            }
            TsModuleNameData::TsQualifiedName(q) => self.print_ts_qualified(q),
        }
    }

    fn print_ts_module_body(&mut self, b: TsModuleBody) {
        match self.ast.ts_module_body_data(b) {
            TsModuleBodyData::TsModuleBlock(b) => {
                self.add_source_mapping(b.span(self.ast));
                self.print("{");
                let directives = b.directives(self.ast);
                let statements = b.body(self.ast);
                if !directives.is_empty() || !statements.is_empty() {
                    self.print_newline();
                }
                self.indent += 1;
                for id in directives.iter() {
                    self.print_semicolon_if_needed();
                    let directive = self.ast.get_node_in_sub_range(id);
                    self.print_indent();
                    self.print_directive(directive);
                    self.print_semicolon_after_statement();
                }
                for (index, id) in statements.iter().enumerate() {
                    self.print_semicolon_if_needed();
                    let statement = self.ast.get_node_in_sub_range(id);
                    self.print_stmt_with_context(statement, index == 0);
                }
                self.needs_semicolon = false;
                self.indent -= 1;
                self.print_indent();
                self.add_source_mapping_end(b.span(self.ast), 1);
                self.print("}");
            }
            TsModuleBodyData::TsModuleDeclaration(d) => {
                self.print(".");
                self.print_ts_module_name(d.id(self.ast));
                if let Some(body) = d.body(self.ast) {
                    if body.as_ts_module_block(self.ast).is_some() {
                        self.print_space();
                    }
                    self.print_ts_module_body(body);
                }
            }
        }
    }

    fn print_ts_global(&mut self, d: TsGlobalDeclaration) {
        self.add_source_mapping(d.span(self.ast));
        if d.declare(self.ast) {
            self.print("declare ");
        }
        let id = d.id(self.ast);
        let name = self.ast.get_utf8(id.name(self.ast));
        self.print_mapped_name(id.span(self.ast), name, NameKind::Identifier);
        self.print_space();
        let b = d.body(self.ast);
        self.add_source_mapping(b.span(self.ast));
        self.print("{");
        let directives = b.directives(self.ast);
        let statements = b.body(self.ast);
        if !directives.is_empty() || !statements.is_empty() {
            self.print_newline();
        }
        self.indent += 1;
        // Keep the existing TS global behavior: directives participate in
        // statement-list layout but are not emitted.
        for _ in directives.iter() {
            self.print_semicolon_if_needed();
        }
        for (index, id) in statements.iter().enumerate() {
            self.print_semicolon_if_needed();
            let statement = self.ast.get_node_in_sub_range(id);
            self.print_stmt_with_context(statement, index == 0);
        }
        self.needs_semicolon = false;
        self.indent -= 1;
        self.print_indent();
        self.add_source_mapping_end(b.span(self.ast), 1);
        self.print("}");
    }

    fn print_ts_parameter_property(&mut self, p: TsParameterProperty) {
        self.print_decorators(p.decorators(self.ast));
        self.print_accessibility(p.accessibility(self.ast));
        if p.r#override(self.ast) {
            self.print("override ");
        }
        if p.readonly(self.ast) {
            self.print("readonly ");
        }
        self.print_formal_parameter(p.parameter(self.ast));
    }

    fn print_ts_import_equals(&mut self, d: TsImportEqualsDeclaration) {
        self.add_source_mapping(d.span(self.ast));
        self.print("import ");
        if d.import_kind(self.ast) == ImportOrExportKind::Type {
            self.print("type ");
        }
        self.print_binding_identifier(d.id(self.ast));
        self.print_space();
        self.print("=");
        self.print_space();
        match self
            .ast
            .ts_module_reference_data(d.module_reference(self.ast))
        {
            TsModuleReferenceData::TsTypeName(n) => self.print_ts_type_name(n),
            TsModuleReferenceData::TsExternalModuleReference(r) => {
                self.print("require(");
                self.add_source_mapping(r.expression(self.ast).span(self.ast));
                self.print_quoted(
                    self.ast.get_wtf8(r.expression(self.ast).value(self.ast)),
                    false,
                );
                self.print(")");
            }
        }
    }

    fn print_jsx_element(&mut self, e: JsxElement) {
        let o = e.opening_element(self.ast);
        self.print_space_before_operator(OperatorCode::TsTypeOpen, "<");
        self.add_source_mapping(e.span(self.ast));
        self.print("<");
        self.print_jsx_name(o.name(self.ast));
        if let Some(type_arguments) = o.type_arguments(self.ast) {
            self.print_ts_type_args(type_arguments);
        }
        for id in o.attributes(self.ast).iter() {
            let item = self.ast.get_node_in_sub_range(id);
            self.print_comments_before(item.span(self.ast).start, false, false);
            let data = self.ast.jsx_attribute_item_data(item);
            self.print_space();
            match data {
                JsxAttributeItemData::JsxAttribute(a) => {
                    if self.options.minify && self.js.last() == Some(&b'-') {
                        self.print(" ");
                    }
                    self.print_space_before_identifier();
                    self.print_jsx_attr_name(a.name(self.ast));
                    if let Some(v) = a.value(self.ast) {
                        self.print("=");
                        self.print_jsx_attr_value(v);
                    }
                }
                JsxAttributeItemData::JsxSpreadAttribute(s) => {
                    self.add_source_mapping(item.span(self.ast));
                    self.print("{...");
                    self.print_expr(s.argument(self.ast), Precedence::Comma);
                    self.print_comments_before(s.span(self.ast).end.saturating_sub(1), false, true);
                    self.print("}");
                }
            }
        }
        self.print_comments_before(o.span(self.ast).end, false, false);
        if o.self_closing(self.ast) || (self.options.minify && e.children(self.ast).is_empty()) {
            self.print_space();
            self.add_source_mapping_end(o.span(self.ast), 2);
            self.print("/>");
            return;
        }
        self.print(">");
        for id in e.children(self.ast).iter() {
            self.print_jsx_child(self.ast.get_node_in_sub_range(id));
        }
        if let Some(c) = e.closing_element(self.ast) {
            self.add_source_mapping(c.span(self.ast));
            self.print("</");
            if self.options.inline_script
                && let Some(name) = c.name(self.ast).as_jsx_identifier(self.ast)
                && let Some(prefix) = self.ast.get_utf8(name.name(self.ast)).as_bytes().get(..6)
                && prefix.eq_ignore_ascii_case(b"script")
            {
                self.print(" ");
            }
            self.print_jsx_name(c.name(self.ast));
            self.print_comments_before(c.span(self.ast).end, false, false);
            self.print(">");
        }
    }

    fn print_jsx_fragment(&mut self, e: JsxFragment) {
        self.print_space_before_operator(OperatorCode::TsTypeOpen, "<");
        self.add_source_mapping(e.span(self.ast));
        self.print("<>");
        for id in e.children(self.ast).iter() {
            self.print_jsx_child(self.ast.get_node_in_sub_range(id));
        }
        self.add_source_mapping_end(e.span(self.ast), 3);
        self.print("</>");
    }

    fn print_jsx_name(&mut self, n: JsxElementName) {
        self.print_comments_before(n.span(self.ast).start, false, false);
        match self.ast.jsx_element_name_data(n) {
            JsxElementNameData::JsxIdentifier(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(n.span(self.ast), name, NameKind::Jsx)
            }
            JsxElementNameData::JsxNamespacedName(x) => {
                self.add_source_mapping(n.span(self.ast));
                self.print_jsx_identifier(self.ast.get_utf8(x.namespace(self.ast).name(self.ast)));
                self.print(":");
                self.print_jsx_identifier(self.ast.get_utf8(x.name(self.ast).name(self.ast)));
            }
            JsxElementNameData::JsxMemberExpression(m) => self.print_jsx_member(m),
        }
    }

    fn print_jsx_member(&mut self, m: JsxMemberExpression) {
        match self
            .ast
            .jsx_member_expression_object_data(m.object(self.ast))
        {
            JsxMemberExpressionObjectData::JsxIdentifier(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(i.span(self.ast), name, NameKind::Jsx)
            }
            JsxMemberExpressionObjectData::JsxMemberExpression(m) => self.print_jsx_member(m),
        }
        self.print(".");
        let property = m.property(self.ast);
        let name = self.ast.get_utf8(property.name(self.ast));
        self.print_mapped_name(property.span(self.ast), name, NameKind::Jsx);
    }

    fn print_jsx_attr_name(&mut self, n: JsxAttributeName) {
        match self.ast.jsx_attribute_name_data(n) {
            JsxAttributeNameData::JsxIdentifier(i) => {
                let name = self.ast.get_utf8(i.name(self.ast));
                self.print_mapped_name(n.span(self.ast), name, NameKind::Jsx)
            }
            JsxAttributeNameData::JsxNamespacedName(x) => {
                self.add_source_mapping(n.span(self.ast));
                self.print_jsx_identifier(self.ast.get_utf8(x.namespace(self.ast).name(self.ast)));
                self.print(":");
                self.print_jsx_identifier(self.ast.get_utf8(x.name(self.ast).name(self.ast)));
            }
        }
    }

    fn print_jsx_attr_value(&mut self, v: JsxAttributeValue) {
        self.print_comments_before(v.span(self.ast).start, false, false);
        match self.ast.jsx_attribute_value_data(v) {
            JsxAttributeValueData::StringLiteral(s) => self.print_jsx_attr_string(s),
            JsxAttributeValueData::JsxExpressionContainer(c) => self.print_jsx_container(c),
            JsxAttributeValueData::JsxElement(e) => self.print_jsx_element(e),
            JsxAttributeValueData::JsxFragment(e) => self.print_jsx_fragment(e),
        }
    }

    fn print_jsx_attr_string(&mut self, literal: StringLiteral) {
        self.add_source_mapping(literal.span(self.ast));
        let raw = self.ast.get_utf8(literal.raw(self.ast));
        if !raw.is_empty() {
            self.print_jsx_script_text(raw.as_bytes());
            return;
        }

        let value = self.ast.get_wtf8(literal.value(self.ast));
        let bytes = value.as_bytes();
        let has_double_quote = bytes.contains(&b'"');
        let has_both_quotes = has_double_quote && bytes.contains(&b'\'');
        let needs_escape = bytes
            .iter()
            .any(|&byte| matches!(byte, b'&' | b'\r' | b'\n' | b'\t'));
        let needs_expression = value.as_str().is_none()
            || has_both_quotes
            || needs_escape
            || (self.options.ascii_only && !value.is_ascii());

        if needs_expression {
            // JSX attribute strings do not interpret JavaScript escape sequences.
            self.print("{");
            self.print_quoted(value, false);
            self.print("}");
        } else {
            let quote = if has_double_quote { "'" } else { "\"" };
            self.print(quote);
            self.print_jsx_script_text(bytes);
            self.print(quote);
        }
    }

    fn print_jsx_container(&mut self, c: JsxExpressionContainer) {
        self.print("{");
        match self.ast.jsx_expression_data(c.expression(self.ast)) {
            JsxExpressionData::Expr(e) => {
                self.print_expr(e, Precedence::Assignment);
            }
            JsxExpressionData::JsxEmptyExpression(_) => {
                let close_offset = c.span(self.ast).end.saturating_sub(1);
                if !self.options.minify && self.next_comment_end <= close_offset {
                    self.print_newline();
                    self.indent += 1;
                    self.print_comments_before_slow(close_offset, true, true);
                    self.indent -= 1;
                    self.print_indent();
                }
            }
        }
        self.print_comments_before(c.span(self.ast).end.saturating_sub(1), false, true);
        self.print("}");
    }

    fn print_jsx_child(&mut self, c: JsxChild) {
        match self.ast.jsx_child_data(c) {
            JsxChildData::JsxText(t) => {
                let text = self.ast.get_utf8(t.value(self.ast)).as_bytes();
                self.mark_synthetic_text(t.span(self.ast), text);
                self.print_jsx_script_text(text);
            }
            JsxChildData::JsxExpressionContainer(c) => self.print_jsx_container(c),
            JsxChildData::JsxSpreadChild(s) => {
                self.print("{...");
                self.print_expr(s.expression(self.ast), Precedence::Assignment);
                self.print_comments_before(s.span(self.ast).end.saturating_sub(1), false, true);
                self.print("}");
            }
            JsxChildData::JsxElement(e) => self.print_jsx_element(e),
            JsxChildData::JsxFragment(e) => self.print_jsx_fragment(e),
        }
    }
}

impl Printer<'_, '_> {
    fn binding_pattern_identifier_name(&self, binding: BindingPattern) -> Option<&str> {
        match self.ast.binding_pattern_data(binding) {
            BindingPatternData::BindingIdentifier(identifier) => {
                Some(self.ast.get_utf8(identifier.name(self.ast)))
            }
            BindingPatternData::SimpleAssignmentTarget(target) => {
                match self.ast.simple_assignment_target_data(target) {
                    SimpleAssignmentTargetData::IdentifierReference(identifier) => {
                        Some(self.ast.get_utf8(identifier.name(self.ast)))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn bare_arrow_parameter(&self, params: FormalParameters) -> Option<BindingIdentifier> {
        let ast = self.ast;
        let items = params.items(ast);
        if items.len() != 1 || params.rest(ast).is_some() {
            return None;
        }
        let item = items.get_node(ast, 0)?;
        let param = item.as_formal_parameter(ast)?;
        let identifier = param.pattern(ast).as_binding_identifier(ast)?;
        if !param.decorators(ast).is_empty()
            || param.type_annotation(ast).is_some()
            || param.initializer(ast).is_some()
            || param.optional(ast)
        {
            return None;
        }
        Some(identifier)
    }

    fn module_name(&self, n: ModuleExportName) -> &Wtf8 {
        let ast = self.ast;
        match ast.module_export_name_data(n) {
            ModuleExportNameData::IdentifierName(i) => Wtf8::from_str(ast.get_utf8(i.name(ast))),
            ModuleExportNameData::StringLiteral(s) => ast.get_wtf8(s.value(ast)),
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use super::*;

    fn leading_comment(start: u32, end: u32, attached_to: u32) -> Comment {
        Comment {
            span: Span::new(start, end),
            attached_to,
            kind: CommentKind::Block,
            position: CommentPosition::Leading,
        }
    }

    #[test]
    fn expression_comments_across_erased_syntax() {
        // `x = /*!a*/ < /*b*/ T> f();`: TypeScript erasure attaches `/*!a*/` to
        // `f`, and `/*b*/` stays attached to the erased `T`.
        let comments = [leading_comment(4, 10, 22), leading_comment(13, 18, 19)];
        let selected = expression_comments(&comments, Span::new(22, 25));
        assert_eq!(&*selected, &comments[..1]);
    }

    fn format_fast_and_slow(value: f64, minify: bool) -> ((String, bool), (String, bool)) {
        let allocator = Allocator::new();
        // SAFETY: Empty AST used only to satisfy `Printer::init` for isolated number formatting.
        let ast = unsafe { Ast::new("", &allocator) };
        let options = Options {
            minify,
            ..Options::default()
        };

        let mut fast = Printer::init(&ast, &[], 0, options.clone(), false);
        fast.print_non_negative_float(value);
        let fast_need_dot = fast.need_space_before_dot == fast.js.len();
        let fast_out = String::from_utf8(fast.js).unwrap();

        let mut slow = Printer::init(&ast, &[], 0, options, false);
        slow.print_non_negative_float_slow(value);
        let slow_need_dot = slow.need_space_before_dot == slow.js.len();
        let slow_out = String::from_utf8(slow.js).unwrap();

        ((fast_out, fast_need_dot), (slow_out, slow_need_dot))
    }

    fn format_number_value(value: f64, level: Precedence, minify: bool) -> (String, bool) {
        let allocator = Allocator::new();
        // SAFETY: Empty AST used only to satisfy `Printer::init` for isolated number formatting.
        let ast = unsafe { Ast::new("", &allocator) };
        let mut printer = Printer::init(
            &ast,
            &[],
            0,
            Options {
                minify,
                ..Options::default()
            },
            false,
        );
        printer.print_number_value(value, level);
        let need_dot = printer.need_space_before_dot == printer.js.len();
        (String::from_utf8(printer.js).unwrap(), need_dot)
    }

    #[test]
    fn fast_number_formatting_matches_slow_path() {
        for minify in [false, true] {
            for n in 0..=10_000_u64 {
                let (fast, slow) = format_fast_and_slow(n as f64, minify);
                assert_eq!(fast, slow, "mismatch for {n} (minify={minify})");
            }

            let mut pow10 = 1_u64;
            for _ in 0..=15 {
                for value in [
                    pow10 as f64,
                    (pow10.saturating_sub(1)) as f64,
                    (pow10 + 1) as f64,
                    (pow10.saturating_mul(12)) as f64,
                ] {
                    let (fast, slow) = format_fast_and_slow(value, minify);
                    assert_eq!(fast, slow, "mismatch for {value} (minify={minify})");
                }
                pow10 *= 10;
            }

            let (fast, slow) = format_fast_and_slow(0.0, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(0.5, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(0.001, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(0.0001, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(1.5, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(123.456, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(999_999_999_000.0, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(999_999_999_999.0, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(999_999_999_999.5, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(1_000_000_000_000.0, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(1_000_000_000_001.0, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(1e-7, minify);
            assert_eq!(fast, slow);

            let (fast, slow) = format_fast_and_slow(1e21, minify);
            assert_eq!(fast, slow);
        }
    }

    fn generate_pretty(source: &str) -> String {
        let allocator = Allocator::new();
        let parse_options = swc_next_ecma_parser::Options {
            preserve_parens: false,
            ..swc_next_ecma_parser::Options::default()
        };
        let parsed = swc_next_ecma_parser::Parser::init(
            &allocator,
            source,
            parse_options,
            swc_next_ecma_parser::NoTokenParserConfig,
        )
        .parse();
        generate(&parsed.ast, Options::default()).code
    }

    #[test]
    fn number_value_edge_cases_and_dot_spacing() {
        assert_eq!(
            format_number_value(-0.0, Precedence::Lowest, true),
            ("-0".to_string(), true)
        );

        assert_eq!(
            format_number_value(-100.0, Precedence::Lowest, true),
            ("-100".to_string(), true)
        );

        assert_eq!(
            format_number_value(-1000.0, Precedence::Lowest, true),
            ("-1e3".to_string(), false)
        );

        assert_eq!(
            format_number_value(100.0, Precedence::Lowest, true),
            ("100".to_string(), true)
        );

        assert_eq!(
            format_number_value(1000.0, Precedence::Lowest, true),
            ("1e3".to_string(), false)
        );

        assert_eq!(
            format_number_value(f64::NAN, Precedence::Lowest, true),
            ("0/0".to_string(), false)
        );

        assert_eq!(
            format_number_value(f64::INFINITY, Precedence::Lowest, true),
            ("1/0".to_string(), false)
        );

        assert_eq!(
            format_number_value(f64::NEG_INFINITY, Precedence::Lowest, true),
            ("-1/0".to_string(), false)
        );

        assert_eq!(
            generate_pretty("(1_000).toString()"),
            "1_000 .toString();\n"
        );

        assert_eq!(generate_pretty("(0x10).toString()"), "0x10.toString();\n");
    }
}
