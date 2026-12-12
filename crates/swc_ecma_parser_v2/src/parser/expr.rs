//! Iterative Pratt expression parser with context-specialized postfix lexing.

use swc_next_ecma_ast::*;

use crate::{
    config::ParserConfig,
    number::{parse_decimal_int, parse_number_literal},
    token::{Token, TokenKind},
};

use super::{Context, ParserImpl};

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    /// Parses a comma-separated sequence expression (`Expression`).
    #[inline]
    pub(crate) fn parse_expr(&mut self) -> Expr {
        let first = self.parse_assignment_expr();
        if !self.at(TokenKind::Comma) {
            return first;
        }
        self.parse_sequence_expr(first)
    }

    #[inline(never)]
    pub(crate) fn parse_sequence_expr(&mut self, first: Expr) -> Expr {
        let start = first.span(&self.ast).start;
        let scratch_start = self.scratch.start();
        self.scratch.push(first);
        while self.eat(TokenKind::Comma) {
            let next = self.parse_assignment_expr();
            self.scratch.push(next);
        }
        let end = self.prev_token_end;
        let exprs = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Expr);
        self.ast
            .expr_sequence_expression(Span::new(start, end), exprs)
    }

    /// Parses an `AssignmentExpression` (including arrows, `yield`, conditional,
    /// binary/logical chains, and assignments).
    #[inline]
    pub(crate) fn parse_assignment_expr(&mut self) -> Expr {
        let cover_start = self.cover.init_shorthands.len();
        let expr = self.parse_assignment_expr_inner();
        if self.cover.init_shorthands.len() != cover_start {
            self.commit_cover_errors(cover_start);
        }
        expr
    }

    /// Completes an expression (and optional comma sequence) when its leading
    /// `Ident` token was already consumed (used by zero-lookahead labeled stmt check).
    #[inline]
    pub(crate) fn finish_expr_starting_with_ident(&mut self, tok: Token, name: AstUtf8) -> Expr {
        let first = if self.cur.kind == TokenKind::Arrow && !self.cur.has_line_break_before() {
            self.finish_single_param_arrow(false, tok.start, tok.span(), name)
        } else {
            let id = self.ast.expr_identifier_reference(tok.span(), name);
            let mut lhs = if self.cur.kind.can_start_postfix(self.is_ts()) {
                self.parse_postfix_chain(id, tok.start, true)
            } else {
                id
            };
            if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
                && !self.cur.has_line_break_before()
            {
                lhs = self.parse_postfix_update_expr(lhs, tok.start);
            }
            let next_kind = self.cur.kind;
            if next_kind.is_assign_op() {
                self.parse_assignment_rhs(lhs, tok.start, next_kind)
            } else if next_kind.infix_precedence() >= Precedence::Conditional as u8 {
                self.parse_infix_from(lhs, tok.start, Precedence::Conditional as u8)
            } else {
                lhs
            }
        };
        if self.at(TokenKind::Comma) {
            self.parse_sequence_expr(first)
        } else {
            first
        }
    }

    /// Completes an expression (and optional comma sequence) starting from an
    /// already-parsed primary expression (used by zero-dead-node directive prologue).
    #[inline(never)]
    pub(crate) fn finish_expr_from_primary(&mut self, primary: Expr, start: u32) -> Expr {
        let first = self.finish_assign_expr_from_primary(primary, start);
        if self.at(TokenKind::Comma) {
            self.parse_sequence_expr(first)
        } else {
            first
        }
    }

    /// Parses an assignment expression WITHOUT committing cover errors yet
    /// (used inside array/object/paren covers that might become destructuring targets).
    #[inline(never)]
    pub(crate) fn parse_assignment_expr_inner(&mut self) -> Expr {
        let kind = self.cur.kind;
        let expr_start = self.cur.start;

        // Check `Ident` FIRST (~60% of all expressions!) before rare `LParen`/`Async`/`Yield`!
        let (lhs, lhs_start) = if kind == TokenKind::Ident {
            let tok = self.cur;
            let nb = self.lexer.peek_immediate_byte();
            let (expr, next) = if nb == b'.' || nb == b'(' {
                let id = self.emit_ident_ref(tok);
                if nb == b'.' {
                    self.finish_immediate_dot(id, tok.start)
                } else {
                    self.lexer.skip_bytes_unchecked(1);
                    let call = self.parse_call_after_lparen(id, tok.start, false);
                    (call, self.cur.kind)
                }
            } else {
                let n = self.bump_fast();
                if n == TokenKind::Arrow && !self.cur.has_line_break_before() {
                    let name = self.ident_utf8(tok);
                    return self.finish_single_param_arrow(false, tok.start, tok.span(), name);
                }
                (self.emit_ident_ref(tok), n)
            };
            let lhs = if next.can_start_postfix(self.is_ts()) {
                self.parse_postfix_chain(expr, tok.start, true)
            } else {
                expr
            };
            let lhs = if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
                && !self.cur.has_line_break_before()
            {
                self.parse_postfix_update_expr(lhs, tok.start)
            } else {
                lhs
            };
            (lhs, tok.start)
        } else {
            if kind == TokenKind::LParen {
                if let Some(arrow) = self.try_parse_paren_or_arrow() {
                    return arrow;
                }
            } else if kind == TokenKind::Async && !self.cur.is_escaped() {
                if let Some(arrow) = self.try_parse_async_arrow_or_fn() {
                    return arrow;
                }
            } else if kind == TokenKind::Yield
                && self.ctx.contains(Context::YIELD)
                && !self.cur.is_escaped()
            {
                return self.parse_yield_expr();
            } else if kind.is_ident_candidate()
                && self.lexer.peek_ascii_byte() == Some((b'=', false))
                && self.peek_token().kind == TokenKind::Arrow
            {
                let tok = self.cur;
                let name = self.ident_utf8(tok);
                self.bump();
                return self.finish_single_param_arrow(false, tok.start, tok.span(), name);
            }
            let lhs = self.parse_unary_or_update_expr();
            let s = if kind == TokenKind::LParen {
                lhs.span(&self.ast).start
            } else {
                expr_start
            };
            (lhs, s)
        };

        let next_kind = self.cur.kind;

        // Fast path: assignment `lhs = rhs`, `lhs += rhs`, etc.
        if next_kind.is_assign_op() {
            return self.parse_assignment_rhs(lhs, lhs_start, next_kind);
        }

        // Fast path: binary / logical / conditional expression.
        let prec = next_kind.infix_precedence();
        if prec >= Precedence::Conditional as u8 {
            return self.parse_infix_from(lhs, lhs_start, Precedence::Conditional as u8);
        }

        lhs
    }

    #[inline(never)]
    fn parse_assignment_rhs(&mut self, lhs: Expr, start: u32, op_kind: TokenKind) -> Expr {
        let target = if op_kind == TokenKind::Eq {
            self.expr_to_assignment_target(lhs)
        } else {
            AssignmentTarget::SimpleAssignmentTarget(self.expr_to_simple_assignment_target(lhs))
        };
        let op = token_to_assign_op(op_kind);
        self.bump();
        let right = self.parse_assignment_expr_inner();
        let end = self.prev_token_end;
        self.ast
            .expr_assignment_expression(Span::new(start, end), target, right, op)
    }

    /// Flat iterative Pratt precedence-climbing loop (zero recursive calls for
    /// binary/logical chains like `a === b && c !== d`, zero stack zero-fill!).
    #[inline(never)]
    fn parse_infix_from(&mut self, mut left: Expr, mut left_start: u32, min_prec: u8) -> Expr {
        use core::mem::MaybeUninit;
        // Uninitialized stack: ZERO prologue stores!
        let mut stack: [MaybeUninit<(Expr, u32, TokenKind, u8)>; 16] =
            [const { MaybeUninit::uninit() }; 16];
        let mut sp = 0usize;
        let mut cur_min_prec = min_prec;

        loop {
            let kind = self.cur.kind;
            let prec = kind.infix_precedence();
            if prec < cur_min_prec
                || (kind == TokenKind::In && !self.ctx.contains(Context::IN))
                || (matches!(kind, TokenKind::As | TokenKind::Satisfies)
                    && (!self.is_ts() || self.cur.has_line_break_before() || self.cur.is_escaped()))
            {
                if sp == 0 {
                    break;
                }
                sp -= 1;
                let (prev_lhs, prev_start, prev_op, _) = unsafe { stack[sp].assume_init() };
                let end = self.prev_token_end;
                left = self.build_binary_or_logical(prev_start, end, prev_lhs, left, prev_op);
                left_start = prev_start;
                cur_min_prec = if sp == 0 {
                    min_prec
                } else {
                    unsafe { stack[sp - 1].assume_init_ref().3 + 1 }
                };
                continue;
            }

            if matches!(kind, TokenKind::As | TokenKind::Satisfies) {
                left = self.parse_ts_as_or_satisfies(left, kind);
                continue;
            }

            if kind == TokenKind::Question {
                while sp > 0 {
                    sp -= 1;
                    let (prev_lhs, prev_start, prev_op, _) = unsafe { stack[sp].assume_init() };
                    let end = self.prev_token_end;
                    left = self.build_binary_or_logical(prev_start, end, prev_lhs, left, prev_op);
                    left_start = prev_start;
                }
                self.bump();
                let prev_ctx = self.ctx;
                self.ctx.insert(Context::IN);
                let consequent = self.parse_assignment_expr();
                self.ctx = prev_ctx;
                self.expect(TokenKind::Colon);
                let alternate = self.parse_assignment_expr();
                let end = self.prev_token_end;
                left = self.ast.expr_conditional_expression(
                    Span::new(left_start, end),
                    left,
                    consequent,
                    alternate,
                );
                break;
            }

            if kind.is_assign_op() {
                while sp > 0 {
                    sp -= 1;
                    let (prev_lhs, prev_start, prev_op, _) = unsafe { stack[sp].assume_init() };
                    let end = self.prev_token_end;
                    left = self.build_binary_or_logical(prev_start, end, prev_lhs, left, prev_op);
                    left_start = prev_start;
                }
                return self.parse_assignment_rhs(left, left_start, kind);
            }

            self.bump();
            let rhs_kind = self.cur.kind;
            let rhs_raw_start = self.cur.start;
            let rhs = self.parse_unary_or_update_expr();
            let rhs_start = if rhs_kind == TokenKind::LParen {
                rhs.span(&self.ast).start
            } else {
                rhs_raw_start
            };

            let next_kind = self.cur.kind;
            let next_prec = next_kind.infix_precedence();
            let should_climb = if next_kind == TokenKind::StarStar {
                next_prec >= prec
            } else {
                next_prec > prec
            };
            if !should_climb
                || (next_kind == TokenKind::In && !self.ctx.contains(Context::IN))
                || (matches!(next_kind, TokenKind::As | TokenKind::Satisfies)
                    && (!self.is_ts() || self.cur.has_line_break_before() || self.cur.is_escaped()))
            {
                let end = self.prev_token_end;
                left = self.build_binary_or_logical(left_start, end, left, rhs, kind);
            } else if sp < 16 {
                stack[sp].write((left, left_start, kind, prec));
                sp += 1;
                left = rhs;
                left_start = rhs_start;
                cur_min_prec = if next_kind == TokenKind::StarStar {
                    prec
                } else {
                    prec + 1
                };
            } else {
                let climbed = self.parse_infix_from(rhs, rhs_start, next_prec);
                let end = self.prev_token_end;
                left = self.build_binary_or_logical(left_start, end, left, climbed, kind);
            }
        }

        left
    }

    #[inline(never)]
    fn build_binary_or_logical(
        &mut self,
        start: u32,
        end: u32,
        left: Expr,
        right: Expr,
        kind: TokenKind,
    ) -> Expr {
        if kind.is_logical_op() {
            let op = match kind {
                TokenKind::And => LogicalOperator::And,
                TokenKind::Or => LogicalOperator::Or,
                TokenKind::Nullish => LogicalOperator::NullishCoalescing,
                _ => unreachable!(),
            };
            self.ast
                .expr_logical_expression(Span::new(start, end), left, right, op)
        } else {
            let op = token_to_binary_op(kind);
            self.ast
                .expr_binary_expression(Span::new(start, end), left, right, op)
        }
    }

    /// Consumes a full chain of immediate `.a.b.c` member accesses (AND an immediately
    /// following `(args)` call, ` = ` assignment, or 1-byte punctuator!) inline using
    /// runtime-dispatched 32B AVX2 without calling `try_consume_dot_prop` or `advance_into`!
    #[inline(always)]
    pub(crate) fn finish_immediate_dot(&mut self, expr: Expr, start: u32) -> (Expr, TokenKind) {
        #[cfg(target_arch = "x86_64")]
        if self.lexer.has_avx2_bmi2() {
            return unsafe { self.finish_immediate_dot_avx2(expr, start) };
        }
        self.finish_immediate_dot_fallback(expr, start)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2", enable = "bmi1")]
    #[inline(never)]
    unsafe fn finish_immediate_dot_avx2(
        &mut self,
        mut expr: Expr,
        start: u32,
    ) -> (Expr, TokenKind) {
        use crate::lexer::{
            FAST_KIND,
            ident::{ident_stop_mask_32_avx2, needs_slow_ident_scan},
        };
        let base = self.lexer.source.as_ptr();
        let safe_end = self.lexer.safe_end;
        let mut pos = self.lexer.cursor as usize + 1; // skip `.`

        if pos < safe_end {
            let first_b = unsafe { *base.add(pos) };
            if FAST_KIND.0[first_b as usize] == TokenKind::Ident as u8 {
                loop {
                    let mask = unsafe { ident_stop_mask_32_avx2(base.add(pos + 1)) };
                    if mask == 0 {
                        break;
                    }
                    let end = pos + 1 + mask.trailing_zeros() as usize;
                    let stop = unsafe { *base.add(end) };
                    if needs_slow_ident_scan(stop) {
                        break;
                    }
                    let ps = pos as u32;
                    let pe = end as u32;
                    expr = self.emit_member_ident(start, expr, ps, pe);
                    if stop == b'.' {
                        let next_p = end + 1;
                        if next_p < safe_end {
                            let nb = unsafe { *base.add(next_p) };
                            if FAST_KIND.0[nb as usize] == TokenKind::Ident as u8 {
                                pos = next_p;
                                continue;
                            }
                        }
                        self.lexer.cursor = next_p as u32;
                        self.cur = Token::new(TokenKind::Dot, pe, pe + 1, 0);
                        self.prev_token_end = pe + 1;
                        return (expr, TokenKind::Dot);
                    }
                    if stop == b'(' {
                        self.lexer.cursor = pe + 1;
                        let call = self.parse_call_after_lparen(expr, start, false);
                        return (call, self.cur.kind);
                    }
                    // Fast inline `a.b = val` / `this.x = val` synthesis: skips BOTH
                    // `advance_into` AND `scan_non_trivial_into`!
                    if stop == b' ' && end + 2 < safe_end {
                        let b1 = unsafe { *base.add(end + 1) };
                        if b1 == b'=' {
                            let b2 = unsafe { *base.add(end + 2) };
                            if b2 != b'=' && b2 != b'>' {
                                self.prev_token_end = pe;
                                self.lexer.cursor = pe + 2;
                                self.cur = Token::new(TokenKind::Eq, pe + 1, pe + 2, 0);
                                return (expr, TokenKind::Eq);
                            }
                        }
                    }
                    self.lexer.cursor = pe;
                    let n = self.advance_after_end_fast(pe);
                    return (expr, n);
                }
                // Long (>32B) or slow ident fallback: rewind cursor to `.` before `pos`.
                self.lexer.cursor = (pos - 1) as u32;
                return (expr, self.bump());
            }
        }
        self.finish_immediate_dot_fallback(expr, start)
    }

    #[cold]
    #[inline(never)]
    fn finish_immediate_dot_fallback(&mut self, mut expr: Expr, start: u32) -> (Expr, TokenKind) {
        if let Some((mut ps, mut pe, mut more_dot)) = self.lexer.try_consume_dot_prop() {
            loop {
                expr = self.emit_member_ident(start, expr, ps, pe);
                if !more_dot {
                    if self.lexer.peek_immediate_byte() == b'(' {
                        self.lexer.skip_bytes_unchecked(1);
                        let call = self.parse_call_after_lparen(expr, start, false);
                        return (call, self.cur.kind);
                    }
                    let n = self.advance_after_end_fast(pe);
                    return (expr, n);
                }
                if let Some((ns, ne, nm)) = self.lexer.try_scan_fused_property_name() {
                    ps = ns;
                    pe = ne;
                    more_dot = nm;
                } else {
                    self.cur = Token::new(TokenKind::Dot, pe, pe + 1, 0);
                    self.prev_token_end = pe + 1;
                    return (expr, TokenKind::Dot);
                }
            }
        } else {
            (expr, self.bump())
        }
    }

    /// Parses unary prefix expressions (`!x`, `-x`, `typeof x`, `await x`, `++x`)
    /// or falls through to LHS + postfix update (`x++`, `x--`).
    #[inline(never)]
    pub(crate) fn parse_unary_or_update_expr(&mut self) -> Expr {
        let tok = self.cur;
        match tok.kind {
            TokenKind::Ident => {
                let id = self.emit_ident_ref(tok);
                let nb = self.lexer.peek_immediate_byte();
                let (expr, next) = if nb == b'.' {
                    self.finish_immediate_dot(id, tok.start)
                } else if nb == b'(' {
                    self.lexer.skip_bytes_unchecked(1);
                    let call = self.parse_call_after_lparen(id, tok.start, false);
                    (call, self.cur.kind)
                } else {
                    (id, self.bump_fast())
                };
                let lhs = if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(expr, tok.start, true)
                } else {
                    expr
                };
                if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
                    && !self.cur.has_line_break_before()
                {
                    return self.parse_postfix_update_expr(lhs, tok.start);
                }
                lhs
            }
            TokenKind::This => {
                let this_expr = self.ast.expr_this_expression(tok.span());
                let (expr, next) = if self.lexer.peek_immediate_byte() == b'.' {
                    self.finish_immediate_dot(this_expr, tok.start)
                } else {
                    (this_expr, self.bump_fast())
                };
                let lhs = if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(expr, tok.start, true)
                } else {
                    expr
                };
                if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
                    && !self.cur.has_line_break_before()
                {
                    return self.parse_postfix_update_expr(lhs, tok.start);
                }
                lhs
            }
            TokenKind::DecimalInt => {
                let raw_bytes = self.token_text(tok).as_bytes();
                let value = parse_decimal_int(raw_bytes);
                let raw = self.source_utf8(tok.start, tok.end);
                let next = self.bump_fast();
                let lit = self.ast.expr_numeric_literal(tok.span(), value, Some(raw));
                if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(lit, tok.start, true)
                } else {
                    lit
                }
            }
            TokenKind::Str => {
                let (value, raw) = self.string_value_and_raw(tok);
                let next = self.bump_fast();
                let lit = self.ast.expr_string_literal(tok.span(), value, raw);
                if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(lit, tok.start, true)
                } else {
                    lit
                }
            }
            TokenKind::True => {
                let next = self.bump_fast();
                let lit = self.ast.expr_boolean_literal(tok.span(), true);
                if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(lit, tok.start, true)
                } else {
                    lit
                }
            }
            TokenKind::False => {
                let next = self.bump_fast();
                let lit = self.ast.expr_boolean_literal(tok.span(), false);
                if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(lit, tok.start, true)
                } else {
                    lit
                }
            }
            TokenKind::Null => {
                let next = self.bump_fast();
                let lit = self.ast.expr_null_literal(tok.span());
                if next.can_start_postfix(self.is_ts()) {
                    self.parse_postfix_chain(lit, tok.start, true)
                } else {
                    lit
                }
            }
            TokenKind::Bang
            | TokenKind::Tilde
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Typeof
            | TokenKind::Void
            | TokenKind::Delete => self.parse_unary_expr(),
            TokenKind::PlusPlus | TokenKind::MinusMinus => self.parse_prefix_update_expr(),
            TokenKind::Await if self.ctx.contains(Context::AWAIT) && !self.cur.is_escaped() => {
                self.parse_await_expr()
            }
            _ => {
                let lhs = self.parse_lhs_expr();
                if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
                    && !self.cur.has_line_break_before()
                {
                    let start = lhs.span(&self.ast).start;
                    return self.parse_postfix_update_expr(lhs, start);
                }
                lhs
            }
        }
    }

    #[inline(never)]
    fn parse_unary_expr(&mut self) -> Expr {
        let start = self.cur.start;
        let op = match self.cur.kind {
            TokenKind::Bang => UnaryOperator::LogicalNot,
            TokenKind::Tilde => UnaryOperator::BitwiseNot,
            TokenKind::Plus => UnaryOperator::Positive,
            TokenKind::Minus => UnaryOperator::Negate,
            TokenKind::Typeof => UnaryOperator::Typeof,
            TokenKind::Void => UnaryOperator::Void,
            TokenKind::Delete => UnaryOperator::Delete,
            _ => unreachable!(),
        };
        self.bump();
        let arg = self.parse_unary_or_update_expr();
        let end = self.prev_token_end;
        self.ast
            .expr_unary_expression(Span::new(start, end), arg, op)
    }

    #[inline(never)]
    fn parse_prefix_update_expr(&mut self) -> Expr {
        let start = self.cur.start;
        let op = if self.cur.kind == TokenKind::PlusPlus {
            UpdateOperator::Increment
        } else {
            UpdateOperator::Decrement
        };
        self.bump();
        let arg = self.parse_unary_or_update_expr();
        let end = self.prev_token_end;
        let target = self.expr_to_simple_assignment_target(arg);
        self.ast
            .expr_update_expression(Span::new(start, end), target, op, true)
    }

    #[inline(never)]
    fn parse_postfix_update_expr(&mut self, lhs: Expr, start: u32) -> Expr {
        let op = if self.cur.kind == TokenKind::PlusPlus {
            UpdateOperator::Increment
        } else {
            UpdateOperator::Decrement
        };
        let end = self.cur.end;
        self.bump();
        let target = self.expr_to_simple_assignment_target(lhs);
        self.ast
            .expr_update_expression(Span::new(start, end), target, op, false)
    }

    #[inline(never)]
    fn parse_await_expr(&mut self) -> Expr {
        let start = self.cur.start;
        self.bump();
        let arg = self.parse_unary_or_update_expr();
        let end = self.prev_token_end;
        self.ast.expr_await_expression(Span::new(start, end), arg)
    }

    #[inline(never)]
    fn parse_yield_expr(&mut self) -> Expr {
        let start = self.cur.start;
        self.bump();
        if self.cur.has_line_break_before()
            || matches!(
                self.cur.kind,
                TokenKind::Semi
                    | TokenKind::RBrace
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Comma
                    | TokenKind::Colon
                    | TokenKind::Eof
            )
        {
            return self.ast.expr_yield_expression(
                Span::new(start, self.prev_token_end),
                None,
                false,
            );
        }
        let delegate = self.eat(TokenKind::Star);
        let arg = self.parse_assignment_expr_inner();
        let end = self.prev_token_end;
        self.ast
            .expr_yield_expression(Span::new(start, end), Some(arg), delegate)
    }

    /// Parses a `LeftHandSideExpression`: primary/prefix followed by postfix chain.
    #[inline]
    pub(crate) fn parse_lhs_expr(&mut self) -> Expr {
        let start = self.cur.start;
        let primary = self.parse_primary_expr();
        if self.cur.kind.can_start_postfix(self.is_ts()) {
            self.parse_postfix_chain(primary, start, true)
        } else {
            primary
        }
    }

    /// Ultra-compact primary expression dispatch (single copy in L1i, rare cases outlined).
    #[inline(never)]
    fn parse_primary_expr(&mut self) -> Expr {
        let tok = self.cur;
        match tok.kind {
            TokenKind::Ident => {
                self.bump_fast();
                self.emit_ident_ref(tok)
            }
            TokenKind::DecimalInt => {
                let raw_bytes = self.token_text(tok).as_bytes();
                let value = parse_decimal_int(raw_bytes);
                let raw = self.source_utf8(tok.start, tok.end);
                self.bump_fast();
                self.ast.expr_numeric_literal(tok.span(), value, Some(raw))
            }
            TokenKind::Str => {
                let (value, raw) = self.string_value_and_raw(tok);
                self.bump_fast();
                self.ast.expr_string_literal(tok.span(), value, raw)
            }
            TokenKind::This => {
                self.bump_fast();
                self.ast.expr_this_expression(tok.span())
            }
            TokenKind::True => {
                self.bump_fast();
                self.ast.expr_boolean_literal(tok.span(), true)
            }
            TokenKind::False => {
                self.bump_fast();
                self.ast.expr_boolean_literal(tok.span(), false)
            }
            TokenKind::Null => {
                self.bump_fast();
                self.ast.expr_null_literal(tok.span())
            }
            TokenKind::LParen => self.parse_paren_expr(),
            TokenKind::LBracket => self.parse_array_expr(),
            TokenKind::LBrace => self.parse_object_expr(),
            TokenKind::New => self.parse_new_expr(),
            TokenKind::Function => {
                let func = self.parse_function(FunctionType::FunctionExpression, false, false);
                Expr::Function(func)
            }
            _ => self.parse_primary_rare(tok),
        }
    }

    #[cold]
    #[inline(never)]
    fn parse_primary_rare(&mut self, tok: Token) -> Expr {
        match tok.kind {
            TokenKind::Class => {
                let cls = self.parse_class(ClassType::ClassExpression, SubRange::empty(), false);
                Expr::Class(cls)
            }
            TokenKind::Number
            | TokenKind::HexInt
            | TokenKind::OctalInt
            | TokenKind::BinaryInt
            | TokenKind::BigInt => self.parse_numeric_or_bigint_literal(),
            TokenKind::Slash | TokenKind::SlashEq => self.parse_regex_literal(),
            TokenKind::NoSubTemplate | TokenKind::TemplateHead => {
                Expr::TemplateLiteral(self.parse_template_literal())
            }
            TokenKind::Super => {
                self.bump();
                self.ast.expr_super(tok.span())
            }
            TokenKind::Import => self.parse_import_expr_or_meta(),
            TokenKind::PrivateIdent => {
                let name = self.source_utf8(tok.start + 1, tok.end);
                self.bump();
                self.ast.expr_private_identifier(tok.span(), name)
            }
            TokenKind::Lt if self.is_jsx() => {
                if self.is_ts()
                    && let Some(arrow) = self.try_parse_ts_generic_arrow(false, tok.start)
                {
                    return arrow;
                }
                self.parse_jsx_element_or_fragment()
            }
            TokenKind::Lt if self.is_ts() => self.parse_ts_angle_type_assertion(),
            k if k.is_ident_candidate() => {
                let name = self.ident_utf8(tok);
                self.bump();
                self.ast.expr_identifier_reference(tok.span(), name)
            }
            _ => {
                self.report_unexpected();
                self.bump();
                self.ast
                    .expr_identifier_reference(tok.span(), AstUtf8::EMPTY)
            }
        }
    }

    /// Tight postfix loop: `.prop`, `(args)`, `[idx]` inline with direct branches
    /// (zero indirect jump table, zero XMM constant hoisting); rare postfix ops
    /// (`?.`, tagged templates, TS `!`/`<T>`) outlined so this stays tiny in L1i!
    #[inline(never)]
    pub(crate) fn parse_postfix_chain(
        &mut self,
        mut expr: Expr,
        start: u32,
        allow_call: bool,
    ) -> Expr {
        let mut in_chain = false;
        let mut kind = self.cur.kind;

        loop {
            if kind == TokenKind::Dot {
                // Fused `.a.b.c` member chain: bypasses full lexer dispatch
                // and keyword lookup for every consecutive `.ident`!
                if let Some((mut ps, mut pe, mut more_dot)) =
                    self.lexer.try_scan_fused_property_name()
                {
                    loop {
                        expr = self.emit_member_ident(start, expr, ps, pe);
                        if !more_dot {
                            if allow_call && self.lexer.peek_immediate_byte() == b'(' {
                                self.lexer.skip_bytes_unchecked(1);
                                expr = self.parse_call_after_lparen(expr, start, false);
                                kind = self.cur.kind;
                                break;
                            }
                            self.prev_token_end = pe;
                            kind = self.lexer.advance_into(&mut self.cur);
                            break;
                        }
                        if let Some((ns, ne, nm)) = self.lexer.try_scan_fused_property_name() {
                            ps = ns;
                            pe = ne;
                            more_dot = nm;
                        } else {
                            self.cur = Token::new(TokenKind::Dot, pe, pe + 1, 0);
                            self.prev_token_end = pe + 1;
                            kind = TokenKind::Dot;
                            break;
                        }
                    }
                } else {
                    expr = self.parse_dot_member_slow(expr, start);
                    kind = self.cur.kind;
                }
            } else if kind == TokenKind::LParen && allow_call {
                expr = self.parse_call_after_lparen(expr, start, false);
                kind = self.cur.kind;
            } else if kind == TokenKind::LBracket {
                self.bump();
                let prev_ctx = self.ctx;
                self.ctx.insert(Context::IN);
                let index = self.parse_expr();
                self.ctx = prev_ctx;
                let end = self.cur.end;
                self.expect(TokenKind::RBracket);
                expr = self.ast.expr_member_expression(
                    Span::new(start, end),
                    expr,
                    PropertyKey::Expr(index),
                    true,
                    false,
                );
                kind = self.cur.kind;
            } else if kind.can_start_postfix(self.is_ts()) && kind != TokenKind::LParen {
                if let Some((next_expr, chained)) =
                    self.parse_postfix_rare(expr, start, allow_call, kind)
                {
                    expr = next_expr;
                    in_chain |= chained;
                    kind = self.cur.kind;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        if in_chain {
            let span = expr.span(&self.ast);
            expr = self.ast.expr_chain_expression(span, expr);
        }
        expr
    }

    #[cold]
    #[inline(never)]
    fn parse_dot_member_slow(&mut self, expr: Expr, start: u32) -> Expr {
        self.bump_property_name();
        let prop_tok = self.cur;
        let prop = if prop_tok.kind == TokenKind::PrivateIdent {
            let name = self.source_utf8(prop_tok.start + 1, prop_tok.end);
            self.bump();
            self.ast
                .property_key_expr_private_identifier(prop_tok.span(), name)
        } else {
            let name = self.ident_utf8(prop_tok);
            self.bump();
            self.ast.property_key_identifier_name(prop_tok.span(), name)
        };
        self.ast
            .expr_member_expression(Span::new(start, prop_tok.end), expr, prop, false, false)
    }

    #[cold]
    #[inline(never)]
    fn parse_postfix_rare(
        &mut self,
        expr: Expr,
        start: u32,
        allow_call: bool,
        kind: TokenKind,
    ) -> Option<(Expr, bool)> {
        match kind {
            TokenKind::OptionalChain => Some((self.parse_optional_chain_step(expr, start), true)),
            TokenKind::NoSubTemplate | TokenKind::TemplateHead => {
                let quasi = self.parse_template_literal();
                let end = quasi.span(&self.ast).end;
                Some((
                    self.ast.expr_tagged_template_expression(
                        Span::new(start, end),
                        expr,
                        None,
                        quasi,
                    ),
                    false,
                ))
            }
            TokenKind::Bang if self.is_ts() && !self.cur.has_line_break_before() => {
                let end = self.cur.end;
                self.bump();
                Some((
                    self.ast
                        .expr_ts_non_null_expression(Span::new(start, end), expr),
                    false,
                ))
            }
            TokenKind::Lt | TokenKind::LShift if self.is_ts() => self
                .try_parse_ts_postfix_type_args(expr, start, allow_call)
                .map(|e| (e, false)),
            _ => None,
        }
    }

    #[inline(never)]
    fn parse_optional_chain_step(&mut self, expr: Expr, start: u32) -> Expr {
        self.bump(); // `?.`
        match self.cur.kind {
            TokenKind::LParen => {
                let (args, end) = self.parse_call_arguments();
                self.ast
                    .expr_call_expression(Span::new(start, end), expr, None, args, true, false)
            }
            TokenKind::Lt | TokenKind::LShift if self.is_ts() => {
                if let Some(type_args) = self.try_parse_ts_type_args() {
                    if self.at(TokenKind::LParen) {
                        let (args, end) = self.parse_call_arguments();
                        return self.ast.expr_call_expression(
                            Span::new(start, end),
                            expr,
                            Some(type_args),
                            args,
                            true,
                            false,
                        );
                    }
                    let end = type_args.span(&self.ast).end;
                    return self.ast.expr_ts_instantiation_expression(
                        Span::new(start, end),
                        expr,
                        type_args,
                    );
                }
                let tok = self.cur;
                let ident = self.parse_ident_name();
                self.ast.expr_member_expression(
                    Span::new(start, tok.end),
                    expr,
                    PropertyKey::IdentifierName(ident),
                    false,
                    true,
                )
            }
            TokenKind::LBracket => {
                self.bump();
                let prev_ctx = self.ctx;
                self.ctx.insert(Context::IN);
                let index = self.parse_expr();
                self.ctx = prev_ctx;
                let end = self.cur.end;
                self.expect(TokenKind::RBracket);
                self.ast.expr_member_expression(
                    Span::new(start, end),
                    expr,
                    PropertyKey::Expr(index),
                    true,
                    true,
                )
            }
            TokenKind::PrivateIdent => {
                let tok = self.cur;
                let name = self.source_utf8(tok.start + 1, tok.end);
                self.bump();
                let prop = self
                    .ast
                    .property_key_expr_private_identifier(tok.span(), name);
                self.ast
                    .expr_member_expression(Span::new(start, tok.end), expr, prop, false, true)
            }
            _ => {
                let tok = self.cur;
                let ident = self.parse_ident_name();
                self.ast.expr_member_expression(
                    Span::new(start, tok.end),
                    expr,
                    PropertyKey::IdentifierName(ident),
                    false,
                    true,
                )
            }
        }
    }

    /// Compact, L1i-friendly fused call expression parser (~1 KB total!).
    /// Expects `self.lexer.cursor` to point IMMEDIATELY after `(`.
    #[inline(never)]
    pub(crate) fn parse_call_after_lparen(
        &mut self,
        callee: Expr,
        start: u32,
        optional: bool,
    ) -> Expr {
        use core::mem::MaybeUninit;
        // Instant empty call `foo()` — zero `advance_into` for `(`, `)`, AND trailing `;`/`,`/`)`!
        if self.lexer.peek_immediate_byte() == b')' {
            let end = self.lexer.cursor() + 1;
            self.lexer.skip_bytes_unchecked(1);
            self.advance_after_end_fast(end);
            return self.ast.expr_call_expression(
                Span::new(start, end),
                callee,
                None,
                SubRange::empty(),
                optional,
                false,
            );
        }

        let mut kind = self.lexer.advance_into(&mut self.cur);
        if kind == TokenKind::RParen {
            let end = self.cur.end;
            self.bump_fast();
            return self.ast.expr_call_expression(
                Span::new(start, end),
                callee,
                None,
                SubRange::empty(),
                optional,
                false,
            );
        }

        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);

        let mut stack: [MaybeUninit<NodeId>; 8] = [const { MaybeUninit::uninit() }; 8];
        let mut len = 0usize;
        let mut spilled = false;
        let mut scratch_start = 0usize;
        let mut end = 0u32;

        loop {
            if kind == TokenKind::RParen || kind == TokenKind::Eof {
                end = self.cur.end;
                self.expect(TokenKind::RParen);
                break;
            }

            // Compute ONE argument `NodeId` and whether `,` or `)` was ALREADY consumed on bytes!
            // `done_state`: 0 = normal (check `self.cur.kind`), 1 = `,` consumed (continue), 2 = `)` consumed (break).
            let mut done_state: u8 = 0;
            let arg_id: NodeId = if kind == TokenKind::Ident {
                let tok = self.cur;
                let nb = self.lexer.peek_immediate_byte();
                if nb == b',' || nb == b')' {
                    let id = self.emit_ident_ref(tok);
                    self.lexer.skip_bytes_unchecked(1);
                    let p_end = tok.end + 1;
                    if nb == b',' {
                        self.prev_token_end = p_end;
                        kind = self.lexer.advance_into(&mut self.cur);
                        done_state = 1;
                    } else {
                        end = p_end;
                        self.advance_after_end_fast(p_end);
                        done_state = 2;
                    }
                    Argument::Expr(id).node_id()
                } else {
                    let name = self.ident_utf8(tok);
                    let arg = self.parse_call_ident_arg_complex(tok, name, nb);
                    Argument::Expr(arg).node_id()
                }
            } else if kind == TokenKind::Spread {
                self.parse_spread_arg()
            } else {
                let arg = self.parse_assignment_expr();
                Argument::Expr(arg).node_id()
            };

            // Single unified push site (zero macro bloat!).
            if !spilled {
                if len < 8 {
                    stack[len].write(arg_id);
                    len += 1;
                } else {
                    let init_arr = unsafe { &*stack.as_ptr().cast::<[NodeId; 8]>() };
                    scratch_start = self.scratch.spill_stack8(init_arr, arg_id);
                    spilled = true;
                }
            } else {
                self.scratch.items.push(arg_id);
            }

            if done_state == 1 {
                continue;
            }
            if done_state == 2 {
                break;
            }
            if self.cur.kind == TokenKind::Comma {
                kind = self.bump();
                continue;
            }
            end = self.cur.end;
            if self.cur.kind == TokenKind::RParen {
                self.bump_fast();
            } else {
                self.report_expected(TokenKind::RParen);
            }
            break;
        }

        self.ctx = prev_ctx;
        let args = if !spilled {
            let slice =
                unsafe { core::slice::from_raw_parts(stack.as_ptr().cast::<NodeId>(), len) };
            self.add_arg_range(slice)
        } else {
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument)
        };
        self.ast
            .expr_call_expression(Span::new(start, end), callee, None, args, optional, false)
    }

    #[cold]
    #[inline(never)]
    fn parse_spread_arg(&mut self) -> NodeId {
        let sp_start = self.cur.start;
        self.bump();
        let arg = self.parse_assignment_expr();
        let spread = self
            .ast
            .spread_element(Span::new(sp_start, self.prev_token_end), arg);
        Argument::SpreadElement(spread).node_id()
    }

    #[inline(never)]
    fn parse_call_ident_arg_complex(&mut self, tok: Token, name: AstUtf8, nb: u8) -> Expr {
        if nb == b'.' {
            let id = self.ast.expr_identifier_reference(tok.span(), name);
            let (expr, next) = self.finish_immediate_dot(id, tok.start);
            if next == TokenKind::Comma || next == TokenKind::RParen {
                return expr;
            }
            return self.finish_assign_expr_from_primary(expr, tok.start);
        }
        if nb == b'(' {
            let id = self.ast.expr_identifier_reference(tok.span(), name);
            self.lexer.skip_bytes_unchecked(1);
            let call = self.parse_call_after_lparen(id, tok.start, false);
            if self.cur.kind == TokenKind::Comma || self.cur.kind == TokenKind::RParen {
                return call;
            }
            return self.finish_assign_expr_from_primary(call, tok.start);
        }
        let next = self.bump();
        if next == TokenKind::Comma || next == TokenKind::RParen {
            return self.ast.expr_identifier_reference(tok.span(), name);
        }
        self.finish_assign_expr_starting_with_ident(tok, name)
    }

    #[inline(never)]
    pub(crate) fn parse_call_arguments(&mut self) -> (SubRange<Argument>, u32) {
        let mut kind = self.bump(); // `(`
        if kind == TokenKind::RParen {
            let end = self.cur.end;
            self.bump();
            return (SubRange::empty(), end);
        }
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let scratch_start = self.scratch.start();

        loop {
            match kind {
                TokenKind::RParen | TokenKind::Eof => break,
                TokenKind::Spread => {
                    let sp_start = self.cur.start;
                    self.bump();
                    let arg = self.parse_assignment_expr();
                    let sp_end = self.prev_token_end;
                    let spread = self.ast.spread_element(Span::new(sp_start, sp_end), arg);
                    self.scratch.push(Argument::SpreadElement(spread));
                    if self.cur.kind == TokenKind::Comma {
                        kind = self.bump();
                        continue;
                    }
                    break;
                }
                _ => {
                    let arg = self.parse_assignment_expr();
                    self.scratch.push(Argument::Expr(arg));
                    if self.cur.kind == TokenKind::Comma {
                        kind = self.bump();
                        continue;
                    }
                    break;
                }
            }
        }

        self.ctx = prev_ctx;
        let end = self.cur.end;
        self.expect(TokenKind::RParen);
        let args = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument);
        (args, end)
    }

    #[inline(never)]
    fn finish_assign_expr_starting_with_ident(&mut self, tok: Token, name: AstUtf8) -> Expr {
        if self.cur.kind == TokenKind::Arrow && !self.cur.has_line_break_before() {
            return self.finish_single_param_arrow(false, tok.start, tok.span(), name);
        }
        let id = self.ast.expr_identifier_reference(tok.span(), name);
        self.finish_assign_expr_from_primary(id, tok.start)
    }

    #[inline]
    fn finish_assign_expr_from_primary(&mut self, primary: Expr, start: u32) -> Expr {
        let mut lhs = if self.cur.kind.can_start_postfix(self.is_ts()) {
            self.parse_postfix_chain(primary, start, true)
        } else {
            primary
        };
        if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
            && !self.cur.has_line_break_before()
        {
            lhs = self.parse_postfix_update_expr(lhs, start);
        }
        let next_kind = self.cur.kind;
        if next_kind.is_assign_op() {
            self.parse_assignment_rhs(lhs, start, next_kind)
        } else if next_kind.infix_precedence() >= Precedence::Conditional as u8 {
            self.parse_infix_from(lhs, start, Precedence::Conditional as u8)
        } else {
            lhs
        }
    }

    // =========================================================================
    // Literals & Compound Primaries
    // =========================================================================

    #[inline(never)]
    pub(crate) fn parse_numeric_or_bigint_literal(&mut self) -> Expr {
        let tok = self.cur;
        self.bump();
        if tok.kind == TokenKind::BigInt {
            // `BigIntLiteral.value` omits the trailing `n` suffix.
            let val_end = tok.end.saturating_sub(1).max(tok.start);
            let value = self.source_utf8(tok.start, val_end);
            return self.ast.expr_big_int_literal(tok.span(), value);
        }
        let raw = self.source_utf8(tok.start, tok.end);
        let text = self.token_text(tok);
        let value = parse_number_literal(tok.kind, text);
        self.ast.expr_numeric_literal(tok.span(), value, Some(raw))
    }

    #[cold]
    #[inline(never)]
    fn parse_regex_literal(&mut self) -> Expr {
        let start = self.cur.start;
        match self.lexer.rescan_regex(start) {
            Ok(parts) => {
                let pattern = self.source_utf8(parts.pattern.start, parts.pattern.end);
                let flags = self.source_utf8(parts.flags.start, parts.flags.end);
                self.cur = Token::new(TokenKind::Regex, parts.span.start, parts.span.end, 0);
                self.bump();
                self.ast.expr_reg_exp_literal(parts.span, pattern, flags)
            }
            Err((err, pos)) => {
                self.report_lexical_error(err, pos);
                let end = self.cur.end;
                self.bump();
                self.ast
                    .expr_reg_exp_literal(Span::new(start, end), AstUtf8::EMPTY, AstUtf8::EMPTY)
            }
        }
    }

    #[inline(never)]
    pub(crate) fn parse_template_literal(&mut self) -> TemplateLiteral {
        let start = self.cur.start;
        let tok = self.cur;
        if tok.kind == TokenKind::NoSubTemplate {
            let content_start = tok.start + 1;
            let content_end = tok.end.saturating_sub(1).max(content_start);
            let (cooked, raw, is_undef) =
                self.decode_template_quasi(content_start, content_end, tok.flags);
            self.bump();
            let elem = self.ast.template_element(
                Span::new(content_start, content_end),
                cooked,
                raw,
                true,
                is_undef,
            );
            let q_start = self.scratch.start();
            self.scratch.push(elem);
            let quasis =
                crate::parser::finish_scratch!(self.scratch, q_start, self.ast, TemplateElement);
            return self
                .ast
                .template_literal(tok.span(), quasis, SubRange::empty());
        }

        // Template with `${...}` substitutions
        let mut quasis_vec: Vec<TemplateElement> = Vec::with_capacity(4);
        let mut exprs_vec: Vec<Expr> = Vec::with_capacity(4);

        // Head
        let h_start = tok.start + 1;
        let h_end = tok.end.saturating_sub(2).max(h_start);
        let (cooked, raw, is_undef) = self.decode_template_quasi(h_start, h_end, tok.flags);
        quasis_vec.push(self.ast.template_element(
            Span::new(h_start, h_end),
            cooked,
            raw,
            false,
            is_undef,
        ));
        self.bump();

        loop {
            let prev_ctx = self.ctx;
            self.ctx.insert(Context::IN);
            let expr = self.parse_expr();
            self.ctx = prev_ctx;
            exprs_vec.push(expr);

            if self.cur.kind != TokenKind::RBrace {
                self.report_expected(TokenKind::RBrace);
                break;
            }
            let rbrace_start = self.cur.start;
            let next_tok = self.lexer.rescan_template_tail(rbrace_start);
            self.cur = next_tok;

            match next_tok.kind {
                TokenKind::TemplateMiddle => {
                    let m_start = next_tok.start + 1;
                    let m_end = next_tok.end.saturating_sub(2).max(m_start);
                    let (cooked, raw, is_undef) =
                        self.decode_template_quasi(m_start, m_end, next_tok.flags);
                    quasis_vec.push(self.ast.template_element(
                        Span::new(m_start, m_end),
                        cooked,
                        raw,
                        false,
                        is_undef,
                    ));
                    self.bump();
                }
                TokenKind::TemplateTail => {
                    let t_start = next_tok.start + 1;
                    let t_end = next_tok.end.saturating_sub(1).max(t_start);
                    let (cooked, raw, is_undef) =
                        self.decode_template_quasi(t_start, t_end, next_tok.flags);
                    quasis_vec.push(self.ast.template_element(
                        Span::new(t_start, t_end),
                        cooked,
                        raw,
                        true,
                        is_undef,
                    ));
                    self.bump();
                    break;
                }
                _ => {
                    self.handle_lexical_error_token();
                    self.bump();
                    break;
                }
            }
        }

        let end = self.prev_token_end;
        let quasis = self.ast.add_sub_range(quasis_vec);
        let exprs = self.ast.add_sub_range(exprs_vec);
        self.ast
            .template_literal(Span::new(start, end), quasis, exprs)
    }

    #[inline(never)]
    fn parse_array_expr(&mut self) -> Expr {
        let start = self.cur.start;
        self.bump(); // `[`
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let scratch_start = self.scratch.start();

        while !self.at(TokenKind::RBracket) && !self.at(TokenKind::Eof) {
            if self.eat(TokenKind::Comma) {
                self.scratch.push_opt(None::<Argument>);
                continue;
            }
            if self.at(TokenKind::Spread) {
                let sp_start = self.cur.start;
                self.bump();
                let arg = self.parse_assignment_expr_inner();
                let sp_end = arg.span(&self.ast).end;
                let spread = self.ast.spread_element(Span::new(sp_start, sp_end), arg);
                self.scratch.push_opt(Some(Argument::SpreadElement(spread)));
                if self.at(TokenKind::Comma) {
                    let comma_span = self.cur.span();
                    self.bump();
                    if self.at(TokenKind::RBracket) {
                        self.cover
                            .rest_trailing_commas
                            .push((spread.node_id(), comma_span));
                    }
                    continue;
                }
                break;
            }
            let elem = self.parse_assignment_expr_inner();
            self.scratch.push_opt(Some(Argument::Expr(elem)));
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }

        self.ctx = prev_ctx;
        let end = self.cur.end;
        self.expect(TokenKind::RBracket);
        let elements =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Option<Argument>);
        self.ast
            .expr_array_expression(Span::new(start, end), elements)
    }

    #[inline(never)]
    fn parse_object_expr(&mut self) -> Expr {
        use core::mem::MaybeUninit;
        let start = self.cur.start;
        self.bump(); // `{`
        if self.cur.kind == TokenKind::RBrace {
            let end = self.cur.end;
            self.bump();
            return self
                .ast
                .expr_object_expression(Span::new(start, end), SubRange::empty());
        }
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);

        let mut stack: [MaybeUninit<NodeId>; 8] = [const { MaybeUninit::uninit() }; 8];
        let mut len = 0usize;
        let mut spilled = false;
        let mut scratch_start = 0usize;

        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let cur_tok = self.cur;
            let nb = self.lexer.peek_immediate_byte();
            let mut comma_consumed = false;
            let prop_id: NodeId = if cur_tok.kind.is_ident_name() && nb == b':' {
                let name = self.ident_utf8(cur_tok);
                let key = self.ast.property_key_identifier_name(cur_tok.span(), name);
                self.lexer.skip_bytes_unchecked(1);
                self.prev_token_end = cur_tok.end + 1;
                self.lexer.advance_into(&mut self.cur);
                let value = self.parse_assignment_expr_inner();
                let prop = self.ast.object_property(
                    Span::new(cur_tok.start, self.prev_token_end),
                    key,
                    value,
                    PropertyKind::Init,
                    false,
                    false,
                    false,
                );
                ObjectPropertyKind::ObjectProperty(prop).node_id()
            } else if cur_tok.kind == TokenKind::Ident && nb == b',' {
                let name = self.ident_utf8(cur_tok);
                let key = self.ast.property_key_identifier_name(cur_tok.span(), name);
                let val = self.ast.expr_identifier_reference(cur_tok.span(), name);
                let prop = self.ast.object_property(
                    cur_tok.span(),
                    key,
                    val,
                    PropertyKind::Init,
                    false,
                    true,
                    false,
                );
                self.lexer.skip_bytes_unchecked(1);
                self.prev_token_end = cur_tok.end + 1;
                self.lexer.advance_after_semi_into(&mut self.cur);
                comma_consumed = true;
                ObjectPropertyKind::ObjectProperty(prop).node_id()
            } else if cur_tok.kind == TokenKind::Spread {
                let spread = self.parse_object_spread();
                ObjectPropertyKind::SpreadElement(spread).node_id()
            } else {
                let prop = self.parse_object_property();
                ObjectPropertyKind::ObjectProperty(prop).node_id()
            };

            if !spilled {
                if len < 8 {
                    stack[len].write(prop_id);
                    len += 1;
                } else {
                    let init_arr = unsafe { &*stack.as_ptr().cast::<[NodeId; 8]>() };
                    scratch_start = self.scratch.spill_stack8(init_arr, prop_id);
                    spilled = true;
                }
            } else {
                self.scratch.items.push(prop_id);
            }

            if !comma_consumed && !self.eat(TokenKind::Comma) {
                break;
            }
        }

        self.ctx = prev_ctx;
        let end = self.cur.end;
        self.expect(TokenKind::RBrace);
        let props = if !spilled {
            let slice =
                unsafe { core::slice::from_raw_parts(stack.as_ptr().cast::<NodeId>(), len) };
            self.add_prop_range(slice)
        } else {
            crate::parser::finish_scratch!(
                self.scratch,
                scratch_start,
                self.ast,
                ObjectPropertyKind
            )
        };
        self.ast
            .expr_object_expression(Span::new(start, end), props)
    }

    #[cold]
    #[inline(never)]
    fn parse_object_spread(&mut self) -> SpreadElement {
        let sp_start = self.cur.start;
        self.bump();
        let arg = self.parse_assignment_expr_inner();
        let sp_end = self.prev_token_end;
        let spread = self.ast.spread_element(Span::new(sp_start, sp_end), arg);
        if self.at(TokenKind::Comma) {
            let comma_span = self.cur.span();
            let cp = self.lexer.checkpoint();
            let next_tok = self.lexer.next_token();
            self.lexer.restore(cp);
            if next_tok.kind == TokenKind::RBrace {
                self.cover
                    .rest_trailing_commas
                    .push((spread.node_id(), comma_span));
            }
        }
        spread
    }

    #[inline(never)]
    fn parse_object_property(&mut self) -> ObjectProperty {
        let prop_start = self.cur.start;
        let mut is_async = false;
        let mut is_generator = false;
        let mut kind = PropertyKind::Init;

        // Check `async` method / generator `*` / `get` / `set`
        if self.at_kw(TokenKind::Async) {
            let next = self.peek_token();
            if !next.has_line_break_before()
                && !matches!(
                    next.kind,
                    TokenKind::Colon
                        | TokenKind::LParen
                        | TokenKind::Comma
                        | TokenKind::RBrace
                        | TokenKind::Eq
                )
            {
                is_async = true;
                self.bump();
            }
        }
        if self.eat(TokenKind::Star) {
            is_generator = true;
        }
        if !is_async && !is_generator && (self.at_kw(TokenKind::Get) || self.at_kw(TokenKind::Set))
        {
            let next = self.peek_token();
            if !matches!(
                next.kind,
                TokenKind::Colon
                    | TokenKind::LParen
                    | TokenKind::Comma
                    | TokenKind::RBrace
                    | TokenKind::Eq
            ) {
                kind = if self.cur.kind == TokenKind::Get {
                    PropertyKind::Get
                } else {
                    PropertyKind::Set
                };
                self.bump();
            }
        }

        let key_tok = self.cur;
        let (key, computed, is_ident_key) = self.parse_property_key();

        // Method or getter/setter: `foo(...) { ... }`
        if is_async
            || is_generator
            || kind != PropertyKind::Init
            || self.at(TokenKind::LParen)
            || (self.is_ts() && self.at(TokenKind::Lt))
        {
            let func = self.parse_method_function(prop_start, is_async, is_generator);
            let end = func.span(&self.ast).end;
            return self.ast.object_property(
                Span::new(prop_start, end),
                key,
                Expr::Function(func),
                kind,
                kind == PropertyKind::Init,
                false,
                computed,
            );
        }

        // Normal `key: value`
        if self.eat(TokenKind::Colon) {
            let value = self.parse_assignment_expr_inner();
            let end = value.span(&self.ast).end;
            return self.ast.object_property(
                Span::new(prop_start, end),
                key,
                value,
                PropertyKind::Init,
                false,
                false,
                computed,
            );
        }

        // Shorthand `{ a }` or cover-initialized `{ a = 1 }`
        if is_ident_key {
            let name = self.ident_utf8(key_tok);
            let id_ref = self.ast.expr_identifier_reference(key_tok.span(), name);
            if self.eat(TokenKind::Eq) {
                let eq_span = Span::new(self.prev_token_end.saturating_sub(1), self.prev_token_end);
                let init = self.parse_assignment_expr_inner();
                let end = init.span(&self.ast).end;
                let target = self
                    .ast
                    .assignment_target_simple_assignment_target_identifier_reference(
                        key_tok.span(),
                        name,
                    );
                let assign = self.ast.expr_assignment_expression(
                    Span::new(prop_start, end),
                    target,
                    init,
                    AssignmentOperator::Assign,
                );
                let prop = self.ast.object_property(
                    Span::new(prop_start, end),
                    key,
                    assign,
                    PropertyKind::Init,
                    false,
                    true,
                    false,
                );
                self.cover
                    .init_shorthands
                    .push((prop.node_id(), Some(eq_span)));
                return prop;
            }
            return self.ast.object_property(
                key_tok.span(),
                key,
                id_ref,
                PropertyKind::Init,
                false,
                true,
                false,
            );
        }

        self.report_expected(TokenKind::Colon);
        let dummy = self
            .ast
            .expr_identifier_reference(self.cur.span(), AstUtf8::EMPTY);
        self.ast.object_property(
            Span::new(prop_start, self.prev_token_end),
            key,
            dummy,
            PropertyKind::Init,
            false,
            false,
            computed,
        )
    }

    /// Parses a property key (computed `[expr]`, string, number, private `#id`, or ident).
    pub(crate) fn parse_property_key(&mut self) -> (PropertyKey, bool, bool) {
        match self.cur.kind {
            TokenKind::LBracket => {
                self.bump();
                let prev_ctx = self.ctx;
                self.ctx.insert(Context::IN);
                let expr = self.parse_assignment_expr();
                self.ctx = prev_ctx;
                self.expect(TokenKind::RBracket);
                (PropertyKey::Expr(expr), true, false)
            }
            TokenKind::Str => {
                let tok = self.cur;
                let (value, raw) = self.string_value_and_raw(tok);
                self.bump();
                (
                    self.ast
                        .property_key_expr_string_literal(tok.span(), value, raw),
                    false,
                    false,
                )
            }
            k if k.is_numeric_literal() => {
                let expr = self.parse_numeric_or_bigint_literal();
                (PropertyKey::Expr(expr), false, false)
            }
            TokenKind::PrivateIdent => {
                let tok = self.cur;
                let name = self.source_utf8(tok.start + 1, tok.end);
                self.bump();
                (
                    self.ast
                        .property_key_expr_private_identifier(tok.span(), name),
                    false,
                    false,
                )
            }
            _ => {
                let ident = self.parse_ident_name();
                (PropertyKey::IdentifierName(ident), false, true)
            }
        }
    }

    #[inline(never)]
    fn parse_new_expr(&mut self) -> Expr {
        let start = self.cur.start;
        let new_tok = self.cur;
        self.bump(); // `new`

        // `new.target`
        if self.eat(TokenKind::Dot) {
            let prop = self.parse_ident_name();
            let end = prop.span(&self.ast).end;
            let meta = self
                .ast
                .identifier_name(new_tok.span(), self.source_utf8(new_tok.start, new_tok.end));
            return self
                .ast
                .expr_meta_property(Span::new(start, end), meta, prop);
        }

        let callee = if self.at(TokenKind::New) {
            self.parse_new_expr()
        } else {
            let callee_start = self.cur.start;
            let primary = self.parse_primary_expr();
            if self.cur.kind.can_start_postfix(self.is_ts()) {
                self.parse_postfix_chain(primary, callee_start, false)
            } else {
                primary
            }
        };

        let type_args = if self.is_ts() && (self.at(TokenKind::Lt) || self.at(TokenKind::LShift)) {
            self.try_parse_ts_type_args()
        } else {
            None
        };

        let (args, end) = if self.at(TokenKind::LParen) {
            self.parse_call_arguments()
        } else if let Some(ta) = type_args {
            (SubRange::empty(), ta.span(&self.ast).end)
        } else {
            (SubRange::empty(), callee.span(&self.ast).end)
        };
        self.ast
            .expr_new_expression(Span::new(start, end), callee, type_args, args)
    }

    #[inline(never)]
    fn parse_import_expr_or_meta(&mut self) -> Expr {
        let start = self.cur.start;
        let import_tok = self.cur;
        self.bump(); // `import`

        // `import.meta`
        if self.eat(TokenKind::Dot) {
            self.saw_module_syntax = true;
            let prop = self.parse_ident_name();
            let end = prop.span(&self.ast).end;
            let meta = self.ast.identifier_name(
                import_tok.span(),
                self.source_utf8(import_tok.start, import_tok.end),
            );
            return self
                .ast
                .expr_meta_property(Span::new(start, end), meta, prop);
        }

        // Optional phase `import.source(...)` / `import.defer(...)` handled via Dot above or `import(...)`
        self.expect(TokenKind::LParen);
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let source = self.parse_assignment_expr();
        let options = if self.eat(TokenKind::Comma) && !self.at(TokenKind::RParen) {
            let opt = self.parse_assignment_expr();
            self.eat(TokenKind::Comma);
            Some(opt)
        } else {
            None
        };
        self.ctx = prev_ctx;
        let end = self.cur.end;
        self.expect(TokenKind::RParen);
        self.ast
            .expr_import_expression(Span::new(start, end), source, options, None, false)
    }

    // =========================================================================
    // Parenthesized Expressions & Arrow Functions
    // =========================================================================

    fn parse_paren_expr(&mut self) -> Expr {
        let start = self.cur.start;
        self.bump(); // `(`
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let inner = self.parse_expr();
        self.ctx = prev_ctx;
        let end = self.cur.end;
        self.expect(TokenKind::RParen);
        if self.preserve_parens {
            self.ast
                .expr_parenthesized_expression(Span::new(start, end), inner)
        } else {
            inner
        }
    }

    /// Handles `(...) => ...` vs `(expr)` in a single pass using cover parsing!
    #[inline(never)]
    fn try_parse_paren_or_arrow(&mut self) -> Option<Expr> {
        let start = self.cur.start;
        let cp = self.checkpoint();
        self.bump(); // `(`

        // Empty arrow `() => ...`
        if self.at(TokenKind::RParen) {
            let rparen_end = self.cur.end;
            self.bump();
            if self.at(TokenKind::Arrow) && !self.cur.has_line_break_before() {
                let params = self.ast.formal_parameters(
                    Span::new(start, rparen_end),
                    SubRange::empty(),
                    None,
                    FormalParameterKind::ArrowFormalParameters,
                );
                return Some(self.parse_arrow_body(start, false, None, params, None));
            }
            // TS `(): Ret => ...`
            if self.is_ts() && self.at(TokenKind::Colon) {
                let empty_params = self.ast.formal_parameters(
                    Span::new(start, rparen_end),
                    SubRange::empty(),
                    None,
                    FormalParameterKind::ArrowFormalParameters,
                );
                if let Some(arrow) =
                    self.try_parse_ts_arrow_return_type_and_body(start, false, None, empty_params)
                {
                    return Some(arrow);
                }
            }
            self.rewind(cp);
            return None;
        }

        // Fast TS first-pass detection for `(x: T, ...) => ...`, `(x?: T) => ...`,
        // `(...args: T) => ...`, and React destructured props `({ a, b }: Props) => ...` —
        // skips wasted cover-expression parse + error + rewind!
        if self.is_ts() {
            let is_direct_ts_arrow = (self.cur.kind.is_ident_candidate()
                && matches!(self.lexer.peek_immediate_byte(), b':' | b'?'))
                || self.cur.kind == TokenKind::Spread
                || (self.cur.kind == TokenKind::LBrace && self.peek_destructured_param_has_colon());
            if is_direct_ts_arrow {
                self.rewind(cp);
                return self.try_parse_ts_typed_arrow(false, start);
            }
        }

        // Parse parenthesized cover elements (allows `...rest` and trailing comma for arrows!)
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let cover_start = self.cover.init_shorthands.len();
        let scratch_start = self.scratch.start();
        let diag_before = self.diagnostics.len();
        let mut saw_spread = false;
        let mut saw_trailing_comma = false;

        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            if self.at(TokenKind::Spread) {
                saw_spread = true;
                let sp_start = self.cur.start;
                self.bump();
                let arg = self.parse_assignment_expr_inner();
                let sp_end = arg.span(&self.ast).end;
                let spread = self.ast.spread_element(Span::new(sp_start, sp_end), arg);
                self.scratch.push(Argument::SpreadElement(spread));
                if self.at(TokenKind::Comma) {
                    let comma_span = self.cur.span();
                    self.bump();
                    if self.at(TokenKind::RParen) {
                        saw_trailing_comma = true;
                        self.cover
                            .rest_trailing_commas
                            .push((spread.node_id(), comma_span));
                    }
                    continue;
                }
                break;
            }
            let item = self.parse_assignment_expr_inner();
            self.scratch.push(Argument::Expr(item));
            if self.eat(TokenKind::Comma) {
                if self.at(TokenKind::RParen) {
                    saw_trailing_comma = true;
                    break;
                }
                continue;
            }
            break;
        }

        self.ctx = prev_ctx;
        if !self.at(TokenKind::RParen) || (self.is_ts() && self.diagnostics.len() != diag_before) {
            // Might be TS typed parameters like `(x: number) => ...` or `(opts?: T) => ...`!
            self.scratch.truncate(scratch_start);
            self.rewind(cp);
            if self.is_ts() {
                return self.try_parse_ts_typed_arrow(false, start);
            }
            return None;
        }
        let rparen_end = self.cur.end;
        self.bump(); // `)`

        // Case 1: Immediately followed by `=>` on same line -> ArrowFunctionExpression!
        if self.at(TokenKind::Arrow) && !self.cur.has_line_break_before() {
            let args =
                crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument);
            let params = self.args_to_formal_parameters(args, Span::new(start, rparen_end));
            return Some(self.parse_arrow_body(start, false, None, params, None));
        }

        // Case 2: TS return type `(a, b): Ret => ...`
        if self.is_ts() && self.at(TokenKind::Colon) {
            let args =
                crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument);
            let params = self.args_to_formal_parameters(args, Span::new(start, rparen_end));
            if let Some(arrow) =
                self.try_parse_ts_arrow_return_type_and_body(start, false, None, params)
            {
                return Some(arrow);
            }
            self.rewind(cp);
            return None;
        }

        // Case 3: Not an arrow -> ordinary ParenthesizedExpression!
        if saw_spread || saw_trailing_comma {
            self.error(
                Span::new(start, rparen_end),
                "Unexpected spread or trailing comma in parenthesized expression",
            );
        }
        self.commit_cover_errors(cover_start);

        let count = self.scratch.start() - scratch_start;
        let inner = if count == 1 {
            let args =
                crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument);
            match self.ast.argument_data(args.get_node(&self.ast, 0).unwrap()) {
                ArgumentData::Expr(e) => e,
                ArgumentData::SpreadElement(s) => s.argument(&self.ast),
            }
        } else {
            let exprs = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Expr);
            let inner_start = exprs.get_node(&self.ast, 0).unwrap().span(&self.ast).start;
            let inner_end = exprs
                .get_node(&self.ast, count - 1)
                .unwrap()
                .span(&self.ast)
                .end;
            self.ast
                .expr_sequence_expression(Span::new(inner_start, inner_end), exprs)
        };

        let mut expr = if self.preserve_parens {
            self.ast
                .expr_parenthesized_expression(Span::new(start, rparen_end), inner)
        } else {
            inner
        };

        // Finish postfix + binary/assignment/conditional!
        if self.cur.kind.can_start_postfix(self.is_ts()) {
            expr = self.parse_postfix_chain(expr, start, true);
        }
        let expr_start = if self.preserve_parens {
            start
        } else {
            expr.span(&self.ast).start
        };
        if matches!(self.cur.kind, TokenKind::PlusPlus | TokenKind::MinusMinus)
            && !self.cur.has_line_break_before()
        {
            expr = self.parse_postfix_update_expr(expr, expr_start);
        }
        let next_kind = self.cur.kind;
        if next_kind.is_assign_op() {
            return Some(self.parse_assignment_rhs(expr, expr_start, next_kind));
        }
        let prec = next_kind.infix_precedence();
        if prec >= Precedence::Conditional as u8 {
            return Some(self.parse_infix_from(expr, expr_start, Precedence::Conditional as u8));
        }
        Some(expr)
    }

    /// Scans raw bytes from immediately after `{` to its matching `}` to check if `:` (or `?:`)
    /// follows, identifying TS typed destructured arrow parameters like `({ a, b }: Props) => ...`
    /// in ~20ns without parsing the entire object literal twice!
    #[inline(never)]
    fn peek_destructured_param_has_colon(&self) -> bool {
        let bytes = self.source.as_bytes();
        let len = bytes.len();
        let mut p = self.lexer.cursor() as usize;
        let limit = (p + 2048).min(len);
        let mut depth = 1u32;
        while p < limit {
            match bytes[p] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        p += 1;
                        while p < len && matches!(bytes[p], b' ' | b'\t' | b'\n' | b'\r') {
                            p += 1;
                        }
                        return p < len
                            && (bytes[p] == b':'
                                || (bytes[p] == b'?' && p + 1 < len && bytes[p + 1] == b':'));
                    }
                }
                b'"' | b'\'' | b'`' | b'/' => return false,
                _ => {}
            }
            p += 1;
        }
        false
    }

    #[inline(never)]
    fn finish_single_param_arrow(
        &mut self,
        is_async: bool,
        start: u32,
        param_span: Span,
        name: AstUtf8,
    ) -> Expr {
        let id = self.ast.binding_identifier(param_span, name);
        let param = self.ast.formal_parameter_item_formal_parameter(
            param_span,
            SubRange::empty(),
            FormalParameterPattern::BindingIdentifier(id),
            None,
            None,
            false,
        );
        let s = self.scratch.start();
        self.scratch.push(param);
        let items = crate::parser::finish_scratch!(self.scratch, s, self.ast, FormalParameterItem);
        let params = self.ast.formal_parameters(
            param_span,
            items,
            None,
            FormalParameterKind::ArrowFormalParameters,
        );
        self.parse_arrow_body(start, is_async, None, params, None)
    }

    fn parse_single_param_arrow(&mut self, is_async: bool, start: u32) -> Expr {
        let param_tok = self.cur;
        let name = self.ident_utf8(param_tok);
        self.bump();
        self.finish_single_param_arrow(is_async, start, param_tok.span(), name)
    }

    #[inline(never)]
    fn try_parse_async_arrow_or_fn(&mut self) -> Option<Expr> {
        let start = self.cur.start;
        let next = self.peek_token();
        if next.has_line_break_before() {
            return None;
        }
        match next.kind {
            TokenKind::Function if !next.is_escaped() => {
                self.bump(); // `async`
                let func = self.parse_function(FunctionType::FunctionExpression, true, false);
                Some(Expr::Function(func))
            }
            TokenKind::LParen => {
                // Speculatively check `async (...) => ...` vs call `async(...)`!
                let cp = self.checkpoint();
                self.bump(); // `async`
                let params_start = self.cur.start;
                if let Some(arrow) = self.try_parse_async_paren_arrow(start, params_start) {
                    return Some(arrow);
                }
                self.rewind(cp);
                if self.is_ts() {
                    let cp2 = self.checkpoint();
                    self.bump(); // `async`
                    if let Some(arrow) = self.try_parse_ts_typed_arrow(true, start) {
                        return Some(arrow);
                    }
                    self.rewind(cp2);
                }
                None
            }
            TokenKind::Lt if self.is_ts() => {
                let cp = self.checkpoint();
                self.bump(); // `async`
                if let Some(arrow) = self.try_parse_ts_generic_arrow(true, start) {
                    return Some(arrow);
                }
                self.rewind(cp);
                None
            }
            k if k.is_ident_candidate() => {
                let cp = self.checkpoint();
                self.bump(); // `async`
                if self.next_is_arrow_same_line() {
                    return Some(self.parse_single_param_arrow(true, start));
                }
                self.rewind(cp);
                None
            }
            _ => None,
        }
    }

    fn try_parse_async_paren_arrow(&mut self, start: u32, params_start: u32) -> Option<Expr> {
        self.bump(); // `(`
        if self.at(TokenKind::RParen) {
            let rparen_end = self.cur.end;
            self.bump();
            if self.at(TokenKind::Arrow) && !self.cur.has_line_break_before() {
                let params = self.ast.formal_parameters(
                    Span::new(params_start, rparen_end),
                    SubRange::empty(),
                    None,
                    FormalParameterKind::ArrowFormalParameters,
                );
                return Some(self.parse_arrow_body(start, true, None, params, None));
            }
            if self.is_ts() && self.at(TokenKind::Colon) {
                let params = self.ast.formal_parameters(
                    Span::new(params_start, rparen_end),
                    SubRange::empty(),
                    None,
                    FormalParameterKind::ArrowFormalParameters,
                );
                return self.try_parse_ts_arrow_return_type_and_body(start, true, None, params);
            }
            return None;
        }
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let scratch_start = self.scratch.start();
        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            if self.at(TokenKind::Spread) {
                let sp_start = self.cur.start;
                self.bump();
                let arg = self.parse_assignment_expr_inner();
                let sp_end = arg.span(&self.ast).end;
                let spread = self.ast.spread_element(Span::new(sp_start, sp_end), arg);
                self.scratch.push(Argument::SpreadElement(spread));
                if self.eat(TokenKind::Comma) {
                    continue;
                }
                break;
            }
            let item = self.parse_assignment_expr_inner();
            self.scratch.push(Argument::Expr(item));
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.ctx = prev_ctx;
        if !self.at(TokenKind::RParen) {
            self.scratch.truncate(scratch_start);
            return None;
        }
        let rparen_end = self.cur.end;
        self.bump();
        if self.at(TokenKind::Arrow) && !self.cur.has_line_break_before() {
            let args =
                crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument);
            let params = self.args_to_formal_parameters(args, Span::new(params_start, rparen_end));
            return Some(self.parse_arrow_body(start, true, None, params, None));
        }
        if self.is_ts() && self.at(TokenKind::Colon) {
            let args =
                crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, Argument);
            let params = self.args_to_formal_parameters(args, Span::new(params_start, rparen_end));
            return self.try_parse_ts_arrow_return_type_and_body(start, true, None, params);
        }
        self.scratch.truncate(scratch_start);
        None
    }

    pub(crate) fn parse_arrow_body(
        &mut self,
        start: u32,
        is_async: bool,
        type_parameters: Option<TsTypeParameterDeclaration>,
        params: FormalParameters,
        return_type: Option<TsTypeAnnotation>,
    ) -> Expr {
        self.expect(TokenKind::Arrow);
        let prev_ctx = self.ctx;
        let mut body_ctx = prev_ctx;
        body_ctx.remove(Context::YIELD);
        body_ctx.set(Context::AWAIT, is_async);
        body_ctx.insert(Context::RETURN);

        let (body, is_expression, end) = if self.at(TokenKind::LBrace) {
            body_ctx.insert(Context::IN);
            self.ctx = body_ctx;
            let fb = self.parse_function_body();
            let end = fb.span(&self.ast).end;
            (ArrowFunctionBody::FunctionBody(fb), false, end)
        } else {
            self.ctx = body_ctx;
            let expr = self.parse_assignment_expr();
            let end = expr.span(&self.ast).end;
            (ArrowFunctionBody::Expr(expr), true, end)
        };
        self.ctx = prev_ctx;

        self.ast.expr_arrow_function_expression(
            Span::new(start, end),
            is_expression,
            is_async,
            type_parameters,
            params,
            return_type,
            body,
        )
    }
}

#[inline(always)]
fn token_to_assign_op(kind: TokenKind) -> AssignmentOperator {
    match kind {
        TokenKind::Eq => AssignmentOperator::Assign,
        TokenKind::PlusEq => AssignmentOperator::AddAssign,
        TokenKind::MinusEq => AssignmentOperator::SubtractAssign,
        TokenKind::StarEq => AssignmentOperator::MultiplyAssign,
        TokenKind::SlashEq => AssignmentOperator::DivideAssign,
        TokenKind::PercentEq => AssignmentOperator::ModuloAssign,
        TokenKind::StarStarEq => AssignmentOperator::ExponentAssign,
        TokenKind::LShiftEq => AssignmentOperator::LeftShiftAssign,
        TokenKind::RShiftEq => AssignmentOperator::RightShiftAssign,
        TokenKind::URShiftEq => AssignmentOperator::UnsignedRightShiftAssign,
        TokenKind::BitAndEq => AssignmentOperator::BitwiseAndAssign,
        TokenKind::BitOrEq => AssignmentOperator::BitwiseOrAssign,
        TokenKind::BitXorEq => AssignmentOperator::BitwiseXorAssign,
        TokenKind::AndEq => AssignmentOperator::LogicalAndAssign,
        TokenKind::OrEq => AssignmentOperator::LogicalOrAssign,
        TokenKind::NullishEq => AssignmentOperator::NullishAssign,
        _ => AssignmentOperator::Assign,
    }
}

#[inline(always)]
fn token_to_binary_op(kind: TokenKind) -> BinaryOperator {
    match kind {
        TokenKind::EqEq => BinaryOperator::Equal,
        TokenKind::NotEq => BinaryOperator::NotEqual,
        TokenKind::EqEqEq => BinaryOperator::StrictEqual,
        TokenKind::NotEqEq => BinaryOperator::StrictNotEqual,
        TokenKind::Lt => BinaryOperator::LessThan,
        TokenKind::LtEq => BinaryOperator::LessThanOrEqual,
        TokenKind::Gt => BinaryOperator::GreaterThan,
        TokenKind::GtEq => BinaryOperator::GreaterThanOrEqual,
        TokenKind::LShift => BinaryOperator::LeftShift,
        TokenKind::RShift => BinaryOperator::RightShift,
        TokenKind::URShift => BinaryOperator::UnsignedRightShift,
        TokenKind::Plus => BinaryOperator::Add,
        TokenKind::Minus => BinaryOperator::Subtract,
        TokenKind::Star => BinaryOperator::Multiply,
        TokenKind::Slash => BinaryOperator::Divide,
        TokenKind::Percent => BinaryOperator::Modulo,
        TokenKind::BitOr => BinaryOperator::BitwiseOr,
        TokenKind::BitXor => BinaryOperator::BitwiseXor,
        TokenKind::BitAnd => BinaryOperator::BitwiseAnd,
        TokenKind::In => BinaryOperator::In,
        TokenKind::Instanceof => BinaryOperator::Instanceof,
        TokenKind::StarStar => BinaryOperator::Exponent,
        _ => BinaryOperator::Add,
    }
}
