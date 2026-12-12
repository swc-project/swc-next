//! Core parser state, token navigation, checkpoints, and AST string/literal helpers.

mod decl;
mod error;
mod expr;
mod jsx;
mod pat;
mod stmt;
mod ts;

use bitflags::bitflags;
use swc_next_allocator::{Allocator, vec::ArenaVec, wtf8::Wtf8Buf};
use swc_next_ecma_ast::*;

use crate::{
    config::{NoTokenParserConfig, ParserConfig},
    lexer::{
        Lexer, LexerCheckpoint,
        string::{decode_identifier_escapes, decode_string_escapes},
    },
    token::{Token, TokenFlags, TokenKind},
};

pub use crate::config::CommentMode;

/// The syntactic context surrounding a parsed expression or statement fragment.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FragmentContext {
    #[default]
    TopLevel,
    Function,
    AsyncFunction,
    Generator,
    AsyncGenerator,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Options {
    pub source_type: SourceType,
    pub lang: Lang,
    pub preserve_parens: bool,
    pub comments: CommentMode,
    pub decode_jsx_html_entities: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            source_type: SourceType::Module,
            lang: Lang::Js,
            preserve_parens: true,
            comments: CommentMode::Flat,
            decode_jsx_html_entities: false,
        }
    }
}

pub struct ParseReturn<'a> {
    pub ast: AstCtx<'a>,
    pub tokens: ArenaVec<'a, Token>,
    pub diagnostics: Vec<Diagnostic>,
}

bitflags! {
    /// Active ECMAScript grammatical parameters and strict/TS flags packed in one byte.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) struct Context: u16 {
        const IN            = 1 << 0;
        const YIELD         = 1 << 1;
        const AWAIT         = 1 << 2;
        const RETURN        = 1 << 3;
        const STRICT        = 1 << 4;
        const AMBIENT       = 1 << 5;
        const DISALLOW_COND = 1 << 6;
        const MODULE        = 1 << 7;
        const IN_CLASS_INIT = 1 << 8;
        const ALLOW_NEW_TGT = 1 << 9;
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::IN
    }
}

/// Reusable scratch stack of `NodeId`s for assembling `SubRange`s without
/// per-list heap allocations.
#[derive(Default)]
pub(crate) struct Scratch {
    items: Vec<NodeId>,
}

impl Scratch {
    #[inline(always)]
    pub(crate) fn start(&self) -> usize {
        self.items.len()
    }

    #[inline(always)]
    pub(crate) fn push(&mut self, node: impl AstNode) {
        self.items.push(node.node_id());
    }

    #[inline(always)]
    pub(crate) fn push_opt(&mut self, node: Option<impl AstNode>) {
        let id = match node {
            Some(n) => n.node_id(),
            None => NodeId::from_raw_unchecked(u32::MAX),
        };
        self.items.push(id);
    }

    #[inline(always)]
    pub(crate) fn slice(&self, start: usize) -> &[NodeId] {
        &self.items[start..]
    }

    #[inline(always)]
    pub(crate) fn truncate(&mut self, start: usize) {
        self.items.truncate(start);
    }

    /// Cold spill helper when a fixed stack `[NodeId; 8]` buffer overflows (> 8 items).
    #[cold]
    #[inline(never)]
    pub(crate) fn spill_stack8(&mut self, stack: &[NodeId; 8], next: NodeId) -> usize {
        let start = self.items.len();
        self.items.extend_from_slice(stack);
        self.items.push(next);
        start
    }
}

macro_rules! finish_scratch {
    ($scratch:expr, $start:expr, $ast:expr, $ty:ty) => {{
        let range: SubRange<$ty> =
            unsafe { $ast.add_sub_range_from_raw_ids($scratch.slice($start)) };
        $scratch.truncate($start);
        range
    }};
}
pub(crate) use finish_scratch;

/// Lightweight, zero-allocation-on-hot-path cover-grammar error tracker.
///
/// For 99.99% of expressions `events` stays completely empty (`len == 0`), so
/// expression commit is a single 1-cycle `events.len() == start` check!
#[derive(Default)]
pub(crate) struct CoverState {
    /// Shorthand property initializers `{ a = 1 }` that are only legal if
    /// reinterpreted as an assignment/binding pattern.
    pub(crate) init_shorthands: Vec<(NodeId, Option<Span>)>,
    /// Trailing commas after `...expr` in array/object/paren covers that are
    /// illegal if converted to rest elements.
    pub(crate) rest_trailing_commas: Vec<(NodeId, Span)>,
}

impl CoverState {
    #[inline(always)]
    pub(crate) fn checkpoint(&self) -> (usize, usize) {
        (self.init_shorthands.len(), self.rest_trailing_commas.len())
    }

    #[inline(always)]
    pub(crate) fn rewind(&mut self, cp: (usize, usize)) {
        self.init_shorthands.truncate(cp.0);
        self.rest_trailing_commas.truncate(cp.1);
    }

    #[inline(always)]
    pub(crate) fn consume_init_shorthand(&mut self, prop: NodeId) {
        if !self.init_shorthands.is_empty() {
            for (id, span) in self.init_shorthands.iter_mut().rev() {
                if *id == prop {
                    *span = None;
                    return;
                }
            }
        }
    }

    #[inline(always)]
    pub(crate) fn take_trailing_comma(&mut self, spread: NodeId) -> Option<Span> {
        if self.rest_trailing_commas.is_empty() {
            return None;
        }
        for i in (0..self.rest_trailing_commas.len()).rev() {
            if self.rest_trailing_commas[i].0 == spread {
                return Some(self.rest_trailing_commas.swap_remove(i).1);
            }
        }
        None
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Checkpoint {
    lexer: LexerCheckpoint,
    cur: Token,
    prev_token_end: u32,
    nodes_len: usize,
    extra_len: usize,
    diagnostics_len: usize,
    scratch_len: usize,
    ctx: Context,
    cover_cp: (usize, usize),
}

/// Public ECMAScript / TypeScript / JSX parser facade.
/// Dispatches once in `parse()` to a language-specialized monomorphized engine
/// (`ParserImpl<C, IS_TS, IS_JSX>`) so JS parsing executes with zero TS/JSX branches
/// and zero dead TS/JSX code in L1i!
pub struct Parser<'a, C: ParserConfig = NoTokenParserConfig> {
    allocator: &'a Allocator,
    source: &'a str,
    options: Options,
    config: C,
}

impl<'a, C: ParserConfig> Parser<'a, C> {
    #[inline]
    pub fn init(allocator: &'a Allocator, source: &'a str, options: Options, config: C) -> Self {
        Self {
            allocator,
            source,
            options,
            config,
        }
    }

    pub fn parse(self) -> ParseReturn<'a> {
        match (
            self.options.lang.is_typescript(),
            self.options.lang.is_jsx(),
        ) {
            (false, false) => ParserImpl::<C, false, false>::init(
                self.allocator,
                self.source,
                self.options,
                self.config,
            )
            .parse(),
            (false, true) => ParserImpl::<C, false, true>::init(
                self.allocator,
                self.source,
                self.options,
                self.config,
            )
            .parse(),
            (true, false) => ParserImpl::<C, true, false>::init(
                self.allocator,
                self.source,
                self.options,
                self.config,
            )
            .parse(),
            (true, true) => ParserImpl::<C, true, true>::init(
                self.allocator,
                self.source,
                self.options,
                self.config,
            )
            .parse(),
        }
    }
}

/// Language-monomorphized internal parser core writing directly into `Ast`.
pub(crate) struct ParserImpl<
    'a,
    C: ParserConfig = NoTokenParserConfig,
    const IS_TS: bool = false,
    const IS_JSX: bool = false,
> {
    pub(crate) ast: Ast<'a>,
    pub(crate) source: &'a str,
    pub(crate) source_type: SourceType,
    pub(crate) lang: Lang,
    pub(crate) preserve_parens: bool,
    pub(crate) lexer: Lexer<'a, C, IS_TS>,
    pub(crate) cur: Token,
    pub(crate) prev_token_end: u32,
    pub(crate) ctx: Context,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) scratch: Scratch,
    pub(crate) scratch_stmts: Scratch,
    pub(crate) scratch_buf: Wtf8Buf,
    pub(crate) cover: CoverState,
    pub(crate) saw_module_syntax: bool,
    pub(crate) saw_cjs_syntax: bool,
}

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    pub(crate) fn init(
        allocator: &'a Allocator,
        source: &'a str,
        options: Options,
        config: C,
    ) -> Self {
        assert!(source.len() <= u32::MAX as usize);
        let mut ast = unsafe { Ast::new(source, allocator) };
        ast.set_source_metadata(options.source_type, options.lang);
        let allow_html_comments = options.source_type != SourceType::Module;
        let lexer = Lexer::<C, IS_TS>::new(
            ast.allocator(),
            source,
            allow_html_comments,
            options.comments,
            options.decode_jsx_html_entities,
            config,
        );
        let prev_end = lexer.prev_end;
        let mut ctx = Context::IN;
        match options.source_type {
            SourceType::Module => {
                ctx |= Context::MODULE | Context::STRICT | Context::AWAIT;
            }
            SourceType::CommonJs => {
                ctx |= Context::RETURN | Context::ALLOW_NEW_TGT;
            }
            SourceType::Unambiguous => {
                ctx |= Context::MODULE | Context::AWAIT;
            }
            SourceType::Script => {}
        }
        if options.lang == Lang::Dts {
            ctx |= Context::AMBIENT;
        }
        Self {
            ast,
            source,
            source_type: options.source_type,
            lang: options.lang,
            preserve_parens: options.preserve_parens,
            lexer,
            cur: Token::eof(prev_end),
            prev_token_end: prev_end,
            ctx,
            diagnostics: Vec::new(),
            scratch: Scratch::default(),
            scratch_stmts: Scratch::default(),
            scratch_buf: Wtf8Buf::new(),
            cover: CoverState::default(),
            saw_module_syntax: false,
            saw_cjs_syntax: false,
        }
    }

    pub fn parse(mut self) -> ParseReturn<'a> {
        self.reserve_ast_capacity();
        self.bump();
        let hashbang = self.lexer.hashbang.map(|hb| {
            let value =
                unsafe { AstUtf8::from_source_range(self.source, hb.start, hb.start + hb.len) };
            self.ast.hashbang(Span::new(0, hb.start + hb.len), value)
        });
        let (directives, body) = self.parse_program_body();
        let end = self.source.len() as u32;
        let program = self
            .ast
            .program(Span::new(0, end), directives, body, hashbang);
        self.ast.set_root_program(program);
        if self.source_type == SourceType::Unambiguous {
            if self.saw_module_syntax {
                self.ast.set_source_metadata(SourceType::Module, self.lang);
            } else if self.saw_cjs_syntax {
                self.ast
                    .set_source_metadata(SourceType::CommonJs, self.lang);
            } else {
                self.ast.set_source_metadata(SourceType::Script, self.lang);
            }
        }
        let comments = std::mem::replace(
            &mut self.lexer.comments,
            ArenaVec::new_in(self.ast.allocator()),
        );
        self.ast.set_attached_comments(comments);
        let tokens = std::mem::replace(
            &mut self.lexer.tokens,
            ArenaVec::new_in(self.ast.allocator()),
        );
        if !self.lexer.errors.is_empty() {
            let errs = std::mem::take(&mut self.lexer.errors);
            for (err, pos) in errs {
                self.report_lexical_error(err, pos);
            }
        }
        ParseReturn {
            ast: AstCtx::from(self.ast),
            tokens,
            diagnostics: self.diagnostics,
        }
    }

    fn reserve_ast_capacity(&mut self) {
        let len = self.source.len();
        let base = if len < 4_000 {
            256.max(len / 4)
        } else if len < 10_000 {
            len / 3
        } else if len < 100_000 {
            len / 6
        } else {
            len / 8
        };
        let est_nodes = base + base / 2;
        let est_extra = base * 6 / 5;
        self.ast.reserve(est_nodes, est_extra);
    }

    // =========================================================================
    // Core Infallible Token Navigation
    // =========================================================================

    #[inline(always)]
    pub(crate) fn add_arg_range(&mut self, ids: &[NodeId]) -> SubRange<Argument> {
        unsafe { self.ast.add_sub_range_from_raw_ids(ids) }
    }

    #[inline(always)]
    pub(crate) fn add_stmt_range(&mut self, ids: &[NodeId]) -> SubRange<Stmt> {
        unsafe { self.ast.add_sub_range_from_raw_ids(ids) }
    }

    #[inline(always)]
    pub(crate) fn add_prop_range(&mut self, ids: &[NodeId]) -> SubRange<ObjectPropertyKind> {
        unsafe { self.ast.add_sub_range_from_raw_ids(ids) }
    }

    #[inline(always)]
    pub(crate) fn add_var_decl_range(&mut self, ids: &[NodeId]) -> SubRange<VariableDeclarator> {
        unsafe { self.ast.add_sub_range_from_raw_ids(ids) }
    }

    #[inline(always)]
    pub(crate) fn add_param_range(&mut self, ids: &[NodeId]) -> SubRange<FormalParameterItem> {
        unsafe { self.ast.add_sub_range_from_raw_ids(ids) }
    }

    #[inline(always)]
    pub(crate) fn emit_ident_ref(&mut self, tok: Token) -> Expr {
        let name = self.ident_utf8(tok);
        self.ast.expr_identifier_reference(tok.span(), name)
    }

    #[inline(always)]
    pub(crate) fn emit_member_ident(&mut self, start: u32, obj: Expr, ps: u32, pe: u32) -> Expr {
        let pname = self.source_utf8(ps, pe);
        let prop = self
            .ast
            .property_key_identifier_name(Span::new(ps, pe), pname);
        self.ast
            .expr_member_expression(Span::new(start, pe), obj, prop, false, false)
    }

    /// Advances to the next token, consuming any immediately attached 1-byte simple
    /// punctuator (`;`, `)`, `,`, `[`, `]`, `:`, `{`, `}`, `(`) in 6 instructions
    /// without calling `advance_into`!
    #[inline(always)]
    pub(crate) fn bump_fast(&mut self) -> TokenKind {
        self.prev_token_end = self.cur.end;
        if let Some(kind) = self.lexer.try_eat_immediate_punct(&mut self.cur) {
            return kind;
        }
        self.lexer.advance_into(&mut self.cur)
    }

    /// Advances to the next token after a direct byte-consumed token ending at `end`,
    /// trying the 6-instruction immediate-punctuator fast path first!
    #[inline(always)]
    pub(crate) fn advance_after_end_fast(&mut self, end: u32) -> TokenKind {
        self.prev_token_end = end;
        if let Some(kind) = self.lexer.try_eat_immediate_punct(&mut self.cur) {
            return kind;
        }
        self.lexer.advance_into(&mut self.cur)
    }

    #[inline(always)]
    pub(crate) const fn is_ts(&self) -> bool {
        IS_TS
    }

    #[inline(always)]
    pub(crate) const fn is_jsx(&self) -> bool {
        IS_JSX
    }

    #[allow(dead_code)]
    #[inline(always)]
    pub(crate) fn cur_kind(&self) -> TokenKind {
        self.cur.kind
    }

    #[allow(dead_code)]
    #[inline(always)]
    pub(crate) fn cur_span(&self) -> Span {
        self.cur.span()
    }

    #[inline(always)]
    pub(crate) fn at(&self, kind: TokenKind) -> bool {
        self.cur.kind == kind
    }

    #[inline(always)]
    pub(crate) fn at_kw(&self, kind: TokenKind) -> bool {
        self.cur.kind == kind && !self.cur.is_escaped()
    }

    /// Advances to the next token unconditionally (infallible, zero error-check branches!).
    #[inline(always)]
    pub(crate) fn bump(&mut self) -> TokenKind {
        self.prev_token_end = self.cur.end;
        self.lexer.advance_into(&mut self.cur)
    }

    /// Advances using the context-specialized property-name scanner (after `.`).
    #[inline(always)]
    pub(crate) fn bump_property_name(&mut self) -> TokenKind {
        self.prev_token_end = self.cur.end;
        self.lexer.advance_property_name_into(&mut self.cur)
    }

    #[cold]
    #[inline(never)]
    fn handle_lexical_error_token(&mut self) {
        if let Some((err, pos)) = self.lexer.last_error.take() {
            self.report_lexical_error(err, pos);
        }
    }

    #[inline(always)]
    pub(crate) fn eat(&mut self, kind: TokenKind) -> bool {
        if self.cur.kind == kind {
            self.bump();
            true
        } else {
            false
        }
    }

    #[inline(always)]
    pub(crate) fn expect(&mut self, kind: TokenKind) {
        if self.cur.kind == kind {
            self.bump();
        } else {
            self.report_expected(kind);
        }
    }

    /// Advances using the semi/brace newline-specialized scanner (`;\n`, `{\n`, `}\n`).
    #[inline(always)]
    pub(crate) fn bump_after_semi(&mut self) -> TokenKind {
        self.prev_token_end = self.cur.end;
        self.lexer.advance_after_semi_into(&mut self.cur)
    }

    /// Consumes the current keyword AND an immediately following expected ASCII byte
    /// (e.g. `if (`, `while (`, `for (`, `switch (`) in ONE `advance_into` call!
    #[inline(always)]
    pub(crate) fn bump_expect_byte(&mut self, expected: u8, kind: TokenKind) {
        if let Some(end) = self.lexer.try_eat_expected_byte(expected) {
            self.prev_token_end = end;
            self.lexer.advance_into(&mut self.cur);
        } else {
            self.bump();
            self.expect(kind);
        }
    }

    /// Automatic Semicolon Insertion (ASI).
    #[inline(always)]
    pub(crate) fn expect_semi(&mut self) {
        if self.cur.kind == TokenKind::Semi {
            self.bump_after_semi();
            return;
        }
        if self.cur.has_line_break_before()
            || self.cur.kind == TokenKind::RBrace
            || self.cur.kind == TokenKind::Eof
        {
            return;
        }
        self.report_expected(TokenKind::Semi);
    }

    #[inline(always)]
    pub(crate) fn can_insert_semi(&self) -> bool {
        self.cur.kind == TokenKind::Semi
            || self.cur.kind == TokenKind::RBrace
            || self.cur.kind == TokenKind::Eof
            || self.cur.has_line_break_before()
    }

    /// Peeks the next token without advancing (saves & restores lightweight checkpoint).
    #[inline]
    pub(crate) fn peek_token(&mut self) -> Token {
        let cp = self.lexer.checkpoint();
        let next = self.lexer.next_token();
        self.lexer.restore(cp);
        next
    }

    /// Fast 3-instruction check whether the next token is `:` (label vs expr)
    /// without checkpointing or full lexing in the 99% ASCII case!
    #[inline(always)]
    pub(crate) fn next_is_colon(&mut self) -> bool {
        if let Some((b, _)) = self.lexer.peek_ascii_byte() {
            return b == b':';
        }
        self.peek_token().kind == TokenKind::Colon
    }

    /// Fast check whether the next token is `=>` on the same line (no line terminator).
    #[inline(always)]
    pub(crate) fn next_is_arrow_same_line(&mut self) -> bool {
        if let Some((b, lb)) = self.lexer.peek_ascii_byte() {
            if lb || b != b'=' {
                return false;
            }
            // Check byte right after `=` is `>`.
            let src = self.source.as_bytes();
            let mut pos = self.lexer.cursor() as usize;
            if pos < src.len() && src[pos] == b' ' {
                pos += 1;
            }
            return pos + 1 < src.len() && src[pos] == b'=' && src[pos + 1] == b'>';
        }
        let next = self.peek_token();
        next.kind == TokenKind::Arrow && !next.has_line_break_before()
    }

    #[inline]
    pub(crate) fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            lexer: self.lexer.checkpoint(),
            cur: self.cur,
            prev_token_end: self.prev_token_end,
            nodes_len: self.ast.node_count(),
            extra_len: self.ast.extra_data_count(),
            diagnostics_len: self.diagnostics.len(),
            scratch_len: self.scratch.start(),
            ctx: self.ctx,
            cover_cp: self.cover.checkpoint(),
        }
    }

    #[inline]
    pub(crate) fn rewind(&mut self, cp: Checkpoint) {
        self.lexer.restore(cp.lexer);
        self.cur = cp.cur;
        self.prev_token_end = cp.prev_token_end;
        unsafe {
            self.ast.truncate(cp.nodes_len, cp.extra_len);
        }
        self.diagnostics.truncate(cp.diagnostics_len);
        self.scratch.truncate(cp.scratch_len);
        self.ctx = cp.ctx;
        self.cover.rewind(cp.cover_cp);
    }

    // =========================================================================
    // String / Identifier / Pure-Annotation AST Helpers
    // =========================================================================

    #[inline(always)]
    pub(crate) fn token_text(&self, tok: Token) -> &'a str {
        unsafe {
            self.source
                .get_unchecked(tok.start as usize..tok.end as usize)
        }
    }

    #[inline(always)]
    pub(crate) fn source_utf8(&self, start: u32, end: u32) -> AstUtf8 {
        unsafe { AstUtf8::from_source_range(self.source, start, end) }
    }

    #[inline(always)]
    pub(crate) fn source_wtf8(&self, start: u32, end: u32) -> AstWtf8 {
        unsafe { AstWtf8::from_source_range(self.source, start, end) }
    }

    /// Decodes an identifier token's name into an `AstUtf8`.
    /// Fast path (99.99% of identifiers): zero-copy source slice!
    #[inline(always)]
    pub(crate) fn ident_utf8(&mut self, tok: Token) -> AstUtf8 {
        if !tok.is_escaped() {
            return self.source_utf8(tok.start, tok.end);
        }
        self.ident_utf8_escaped(tok)
    }

    #[cold]
    #[inline(never)]
    fn ident_utf8_escaped(&mut self, tok: Token) -> AstUtf8 {
        let raw = self.token_text(tok);
        let mut stack = [0u8; 64];
        if raw.len() <= stack.len()
            && let Some(decoded) = decode_identifier_escapes(raw, &mut stack)
            && let Ok(s) = std::str::from_utf8(decoded)
        {
            return self.ast.add_utf8(s);
        }
        let mut buf = vec![0u8; raw.len()];
        if let Some(decoded) = decode_identifier_escapes(raw, &mut buf)
            && let Ok(s) = std::str::from_utf8(decoded)
        {
            return self.ast.add_utf8(s);
        }
        self.source_utf8(tok.start, tok.end)
    }

    /// Decodes a string literal token into `(value, raw)`.
    #[inline(always)]
    pub(crate) fn string_value_and_raw(&mut self, tok: Token) -> (AstWtf8, AstUtf8) {
        let raw = self.source_utf8(tok.start, tok.end);
        if !tok.is_escaped() {
            let inner_start = (tok.start + 1).min(tok.end);
            let inner_end = tok.end.saturating_sub(1).max(inner_start);
            return (self.source_wtf8(inner_start, inner_end), raw);
        }
        (self.decode_escaped_string_value(tok), raw)
    }

    #[cold]
    #[inline(never)]
    fn decode_escaped_string_value(&mut self, tok: Token) -> AstWtf8 {
        let inner_start = (tok.start as usize + 1).min(tok.end as usize);
        let inner_end = (tok.end as usize).saturating_sub(1).max(inner_start);
        let raw_inner = unsafe { self.source.get_unchecked(inner_start..inner_end) };
        if decode_string_escapes(raw_inner, false, &mut self.scratch_buf) {
            self.ast.add_wtf8(&self.scratch_buf)
        } else {
            self.source_wtf8(inner_start as u32, inner_end as u32)
        }
    }

    /// Decodes a template quasi raw slice into `(cooked, raw, is_cooked_undefined)`.
    #[inline]
    pub(crate) fn decode_template_quasi(
        &mut self,
        start: u32,
        end: u32,
        flags: u8,
    ) -> (AstWtf8, AstUtf8, bool) {
        let raw = self.source_utf8(start, end);
        if (flags & TokenFlags::INVALID_ESCAPE) != 0 {
            return (AstWtf8::EMPTY, raw, true);
        }
        if (flags & TokenFlags::ESCAPED) == 0 {
            return (self.source_wtf8(start, end), raw, false);
        }
        let raw_str = unsafe { self.source.get_unchecked(start as usize..end as usize) };
        if decode_string_escapes(raw_str, true, &mut self.scratch_buf) {
            (self.ast.add_wtf8(&self.scratch_buf), raw, false)
        } else {
            (AstWtf8::EMPTY, raw, true)
        }
    }

    /// Checks whether the current token is a valid identifier reference/binding
    /// in the active grammatical context (`[Yield]`, `[Await]`, strict mode).
    #[allow(dead_code)]
    #[inline(always)]
    pub(crate) fn is_valid_ident(&self, kind: TokenKind) -> bool {
        if kind == TokenKind::Ident {
            return true;
        }
        if !kind.is_ident_candidate() {
            return false;
        }
        match kind {
            TokenKind::Await => !self.ctx.contains(Context::AWAIT),
            TokenKind::Yield => !self.ctx.contains(Context::YIELD | Context::STRICT),
            k if k.is_strict_reserved() => !self.ctx.contains(Context::STRICT),
            _ => true,
        }
    }

    #[inline(always)]
    pub(crate) fn parse_binding_ident(&mut self) -> BindingIdentifier {
        let tok = self.cur;
        if tok.kind.is_ident_name() {
            let name = self.ident_utf8(tok);
            self.bump();
            self.ast.binding_identifier(tok.span(), name)
        } else {
            self.report_unexpected();
            self.ast.binding_identifier(tok.span(), AstUtf8::EMPTY)
        }
    }

    #[inline(always)]
    pub(crate) fn parse_ident_name(&mut self) -> IdentifierName {
        let tok = self.cur;
        if tok.kind.is_ident_name() {
            let name = self.ident_utf8(tok);
            self.bump();
            self.ast.identifier_name(tok.span(), name)
        } else {
            self.report_unexpected();
            self.ast.identifier_name(tok.span(), AstUtf8::EMPTY)
        }
    }

    #[inline(always)]
    pub(crate) fn commit_cover_errors(&mut self, start: usize) {
        if self.cover.init_shorthands.len() != start {
            self.commit_cover_errors_cold(start);
        }
    }

    #[cold]
    #[inline(never)]
    fn commit_cover_errors_cold(&mut self, start: usize) {
        while self.cover.init_shorthands.len() > start {
            if let Some((_, Some(span))) = self.cover.init_shorthands.pop() {
                self.error(
                    span,
                    "Shorthand property cannot have a default value in object expression",
                );
            }
        }
    }
}
