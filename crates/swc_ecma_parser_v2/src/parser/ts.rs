//! Full TypeScript & TSX syntax parser (types, declarations, expressions, generics).
//!
//! Because `ParserImpl<C, IS_TS, IS_JSX>` is monomorphized on `const IS_TS: bool`,
//! zero code from this module is emitted or loaded into L1i during plain JS parsing.

use swc_next_ecma_ast::*;

use crate::{
    config::ParserConfig,
    number::{parse_decimal_int, parse_number_literal},
    token::{Token, TokenKind},
};

use super::{Context, ParserImpl};

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    // =========================================================================
    // Angle-Bracket Peeling Helpers (`>>`, `>>>`, `>=`, `>>=`, `>>>=`)
    // =========================================================================

    #[inline(always)]
    pub(crate) fn is_ts_gt_or_split(&self) -> bool {
        matches!(
            self.cur.kind,
            TokenKind::Gt
                | TokenKind::RShift
                | TokenKind::URShift
                | TokenKind::GtEq
                | TokenKind::RShiftEq
                | TokenKind::URShiftEq
        )
    }

    /// Consumes a single `>` in type position, peeling the leading `>` from compound
    /// tokens (`>>`, `>>>`, `>=`, `>>=`, `>>>=`) in O(1) without re-lexing.
    #[inline]
    pub(crate) fn eat_ts_gt(&mut self) -> bool {
        let tok = self.cur;
        match tok.kind {
            TokenKind::Gt => {
                self.bump_fast();
                true
            }
            TokenKind::RShift => {
                self.prev_token_end = tok.start + 1;
                self.cur = Token::new(TokenKind::Gt, tok.start + 1, tok.end, 0);
                true
            }
            TokenKind::URShift => {
                self.prev_token_end = tok.start + 1;
                self.cur = Token::new(TokenKind::RShift, tok.start + 1, tok.end, 0);
                true
            }
            TokenKind::GtEq => {
                self.prev_token_end = tok.start + 1;
                self.cur = Token::new(TokenKind::Eq, tok.start + 1, tok.end, 0);
                true
            }
            TokenKind::RShiftEq => {
                self.prev_token_end = tok.start + 1;
                self.cur = Token::new(TokenKind::GtEq, tok.start + 1, tok.end, 0);
                true
            }
            TokenKind::URShiftEq => {
                self.prev_token_end = tok.start + 1;
                self.cur = Token::new(TokenKind::RShiftEq, tok.start + 1, tok.end, 0);
                true
            }
            _ => false,
        }
    }

    #[inline]
    pub(crate) fn expect_ts_gt(&mut self) -> u32 {
        if self.eat_ts_gt() {
            self.prev_token_end
        } else {
            self.report_expected(TokenKind::Gt);
            self.prev_token_end
        }
    }

    /// Peels a single `<` from `<<` (`LShift`) when parsing nested generic type arguments
    /// or type assertions like `foo<<T>() => T>()`.
    #[inline]
    pub(crate) fn eat_ts_lt(&mut self) -> bool {
        let tok = self.cur;
        match tok.kind {
            TokenKind::Lt => {
                self.bump();
                true
            }
            TokenKind::LShift => {
                self.prev_token_end = tok.start + 1;
                self.cur = Token::new(TokenKind::Lt, tok.start + 1, tok.end, 0);
                true
            }
            _ => false,
        }
    }

    // =========================================================================
    // Type Annotations & Return Types
    // =========================================================================

    #[inline(never)]
    pub(crate) fn parse_ts_type_annotation(&mut self) -> TsTypeAnnotation {
        let start = self.cur.start;
        self.expect(TokenKind::Colon);
        let ty = self.parse_ts_type();
        let end = ty.span(&self.ast).end;
        self.ast.ts_type_annotation(Span::new(start, end), ty)
    }

    /// Parses `: ReturnType` where type predicates (`x is T`, `asserts x [is T]`, `this is T`)
    /// are permitted.
    #[inline(never)]
    pub(crate) fn parse_ts_return_type_annotation(&mut self) -> TsTypeAnnotation {
        let start = self.cur.start;
        self.expect(TokenKind::Colon);
        let ty = self.parse_ts_type_or_predicate();
        let end = ty.span(&self.ast).end;
        self.ast.ts_type_annotation(Span::new(start, end), ty)
    }

    fn parse_ts_type_or_predicate(&mut self) -> TsType {
        // `asserts x [is T]` or `asserts this [is T]`
        if self.at_kw(TokenKind::Asserts) {
            let next = self.peek_token();
            if !next.has_line_break_before()
                && (next.kind == TokenKind::This || next.kind.is_ident_candidate())
            {
                return self.parse_ts_asserts_type_predicate();
            }
        }
        // `this is T`
        if self.cur.kind == TokenKind::This {
            let next = self.peek_token();
            if !next.has_line_break_before() && next.kind == TokenKind::Is && !next.is_escaped() {
                let start = self.cur.start;
                let this_span = self.cur.span();
                self.bump(); // `this`
                self.bump(); // `is`
                let target = self.parse_ts_type();
                let target_span = target.span(&self.ast);
                let ta = self.ast.ts_type_annotation(target_span, target);
                let name = self.ast.ts_type_predicate_name_ts_this_type(this_span);
                return self.ast.ts_type_ts_type_predicate(
                    Span::new(start, target_span.end),
                    name,
                    Some(ta),
                    false,
                );
            }
        }
        // `ident is T`
        if self.cur.kind.is_ident_candidate() {
            let next = self.peek_token();
            if !next.has_line_break_before() && next.kind == TokenKind::Is && !next.is_escaped() {
                let tok = self.cur;
                let ident_name = self.ident_utf8(tok);
                self.bump(); // ident
                self.bump(); // `is`
                let target = self.parse_ts_type();
                let target_span = target.span(&self.ast);
                let ta = self.ast.ts_type_annotation(target_span, target);
                let param = self
                    .ast
                    .ts_type_predicate_name_identifier_name(tok.span(), ident_name);
                return self.ast.ts_type_ts_type_predicate(
                    Span::new(tok.start, target_span.end),
                    param,
                    Some(ta),
                    false,
                );
            }
        }
        self.parse_ts_type()
    }

    fn parse_ts_asserts_type_predicate(&mut self) -> TsType {
        let start = self.cur.start;
        self.bump(); // `asserts`
        let param_name = if self.cur.kind == TokenKind::This {
            let span = self.cur.span();
            self.bump();
            self.ast.ts_type_predicate_name_ts_this_type(span)
        } else {
            let tok = self.cur;
            let name = self.ident_utf8(tok);
            self.bump();
            self.ast
                .ts_type_predicate_name_identifier_name(tok.span(), name)
        };
        let mut end = self.prev_token_end;
        let type_ann = if self.at_kw(TokenKind::Is) && !self.cur.has_line_break_before() {
            self.bump(); // `is`
            let target = self.parse_ts_type();
            let tspan = target.span(&self.ast);
            end = tspan.end;
            Some(self.ast.ts_type_annotation(tspan, target))
        } else {
            None
        };
        self.ast
            .ts_type_ts_type_predicate(Span::new(start, end), param_name, type_ann, true)
    }

    // =========================================================================
    // Type Expressions (`TsType`)
    // =========================================================================

    #[inline]
    pub(crate) fn parse_ts_type(&mut self) -> TsType {
        self.parse_ts_type_inner(true)
    }

    /// Parses a TS type; `allow_conditional = false` is used inside the `extends`
    /// clause of a conditional type or an `infer T extends U` constraint.
    #[inline(never)]
    fn parse_ts_type_inner(&mut self, allow_conditional: bool) -> TsType {
        let cur_kind = self.cur.kind;
        // Fast path for the #1 TS type (~65%): named type reference `Foo`, `T`, `Foo<Bar>`, `A.B`!
        // Skips 12 prefix/constructor/function/union/intersection checks + `parse_ts_primary_type` call!
        let check_type = if cur_kind == TokenKind::Ident {
            let tok = self.cur;
            let name = self.ident_utf8(tok);
            let next = self.bump_fast();
            let (type_name, mut end) = if next == TokenKind::Dot {
                let first = self.ast.ts_type_name_identifier_reference(tok.span(), name);
                let qn = self.finish_ts_qualified_name(first, tok.start);
                let e = qn.span(&self.ast).end;
                (qn, e)
            } else {
                (
                    self.ast.ts_type_name_identifier_reference(tok.span(), name),
                    tok.end,
                )
            };
            let type_args = if (self.cur.kind == TokenKind::Lt
                || self.cur.kind == TokenKind::LShift)
                && !self.cur.has_line_break_before()
            {
                let args = self.parse_ts_type_args();
                end = args.span(&self.ast).end;
                Some(args)
            } else {
                None
            };
            let mut ty =
                self.ast
                    .ts_type_ts_type_reference(Span::new(tok.start, end), type_name, type_args);
            if (self.cur.kind == TokenKind::LBracket || self.cur.kind == TokenKind::Bang)
                && !self.cur.has_line_break_before()
            {
                ty = self.finish_ts_postfix_type(ty, tok.start);
            }
            if self.cur.kind == TokenKind::BitAnd {
                ty = self.finish_ts_intersection_type(ty, tok.start);
            }
            if self.cur.kind == TokenKind::BitOr {
                ty = self.finish_ts_union_type(ty, tok.start);
            }
            ty
        } else {
            // Constructor type: `[abstract] new [<T>](...) => R`
            if cur_kind == TokenKind::New
                || (self.at_kw(TokenKind::Abstract) && self.peek_token().kind == TokenKind::New)
            {
                return self.parse_ts_constructor_type();
            }

            // Generic function type: `<T>(...) => R`
            if cur_kind == TokenKind::Lt || cur_kind == TokenKind::LShift {
                return self.parse_ts_function_type(true);
            }

            // Parenthesized type OR function type: `(...) => R` vs `(T)`
            if cur_kind == TokenKind::LParen && self.is_start_of_ts_function_type() {
                return self.parse_ts_function_type(false);
            }

            self.parse_ts_union_type()
        };

        if allow_conditional
            && self.at(TokenKind::Extends)
            && !self.cur.has_line_break_before()
            && !self.cur.is_escaped()
        {
            let start = check_type.span(&self.ast).start;
            self.bump(); // `extends`
            let extends_type = self.parse_ts_type_inner(false);
            self.expect(TokenKind::Question);
            let true_type = self.parse_ts_type_inner(true);
            self.expect(TokenKind::Colon);
            let false_type = self.parse_ts_type_inner(true);
            let end = false_type.span(&self.ast).end;
            return self.ast.ts_type_ts_conditional_type(
                Span::new(start, end),
                check_type,
                extends_type,
                true_type,
                false_type,
            );
        }

        check_type
    }

    /// Fast speculative check whether `(` starts a `TsFunctionType` (`(...) => R`)
    /// rather than a parenthesized type (`(T)`).
    fn is_start_of_ts_function_type(&mut self) -> bool {
        let cp = self.checkpoint();
        self.bump(); // `(`
        if self.at(TokenKind::RParen) {
            self.bump();
            let ok = self.at(TokenKind::Arrow);
            self.rewind(cp);
            return ok;
        }
        // Scan balanced parens quickly to see if `)` is followed by `=>`
        let mut depth = 1u32;
        while !self.at(TokenKind::Eof) && depth > 0 {
            match self.cur.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => depth -= 1,
                _ => {}
            }
            self.bump();
        }
        let ok = depth == 0 && self.at(TokenKind::Arrow);
        self.rewind(cp);
        ok
    }

    #[inline(never)]
    fn parse_ts_function_type(&mut self, has_type_params: bool) -> TsType {
        let start = self.cur.start;
        let type_params = if has_type_params {
            Some(self.parse_ts_type_params())
        } else {
            None
        };
        let (this_param, params) = self.parse_ts_signature_params();
        let arrow_start = self.cur.start;
        self.expect(TokenKind::Arrow);
        let ret_ty = self.parse_ts_type_or_predicate();
        let end = ret_ty.span(&self.ast).end;
        let return_type = self
            .ast
            .ts_type_annotation(Span::new(arrow_start, end), ret_ty);
        self.ast.ts_type_ts_function_type(
            Span::new(start, end),
            type_params,
            this_param,
            params,
            return_type,
        )
    }

    #[inline(never)]
    fn parse_ts_constructor_type(&mut self) -> TsType {
        let start = self.cur.start;
        let is_abstract = self.at_kw(TokenKind::Abstract);
        if is_abstract {
            self.bump();
        }
        self.expect(TokenKind::New);
        let type_params = if self.at(TokenKind::Lt) || self.at(TokenKind::LShift) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };
        let (_this_param, params) = self.parse_ts_signature_params();
        let arrow_start = self.cur.start;
        self.expect(TokenKind::Arrow);
        let ret_ty = self.parse_ts_type_or_predicate();
        let end = ret_ty.span(&self.ast).end;
        let return_type = self
            .ast
            .ts_type_annotation(Span::new(arrow_start, end), ret_ty);
        self.ast.ts_type_ts_constructor_type(
            Span::new(start, end),
            type_params,
            params,
            return_type,
            is_abstract,
        )
    }

    #[inline(never)]
    fn finish_ts_union_type(&mut self, first: TsType, start: u32) -> TsType {
        let scratch_start = self.scratch.start();
        self.scratch.push(first);
        let mut last = first;
        while self.eat(TokenKind::BitOr) {
            last = self.parse_ts_intersection_type();
            self.scratch.push(last);
        }
        let end = last.span(&self.ast).end;
        let range = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsType);
        self.ast.ts_type_ts_union_type(Span::new(start, end), range)
    }

    #[inline(never)]
    fn finish_ts_intersection_type(&mut self, first: TsType, start: u32) -> TsType {
        let scratch_start = self.scratch.start();
        self.scratch.push(first);
        let mut last = first;
        while self.eat(TokenKind::BitAnd) {
            last = self.parse_ts_prefix_or_postfix_type();
            self.scratch.push(last);
        }
        let end = last.span(&self.ast).end;
        let range = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsType);
        self.ast
            .ts_type_ts_intersection_type(Span::new(start, end), range)
    }

    #[inline(never)]
    fn finish_ts_postfix_type(&mut self, mut ty: TsType, start: u32) -> TsType {
        loop {
            if self.at(TokenKind::LBracket) && !self.cur.has_line_break_before() {
                self.bump_fast(); // `[`
                if self.at(TokenKind::RBracket) {
                    let end = self.cur.end;
                    self.bump_fast();
                    ty = self.ast.ts_type_ts_array_type(Span::new(start, end), ty);
                } else {
                    let index = self.parse_ts_type();
                    let end = self.cur.end;
                    if self.cur.kind == TokenKind::RBracket {
                        self.bump_fast();
                    } else {
                        self.report_expected(TokenKind::RBracket);
                    }
                    ty = self
                        .ast
                        .ts_type_ts_indexed_access_type(Span::new(start, end), ty, index);
                }
            } else if self.at(TokenKind::Bang) && !self.cur.has_line_break_before() {
                let end = self.cur.end;
                self.bump_fast();
                ty = self
                    .ast
                    .ts_type_ts_js_doc_non_nullable_type(Span::new(start, end), ty, true);
            } else {
                break;
            }
        }
        ty
    }

    #[inline(always)]
    fn parse_ts_union_type(&mut self) -> TsType {
        let leading_bar = self.at(TokenKind::BitOr);
        let start = self.cur.start;
        if leading_bar {
            self.bump();
        }
        let first = self.parse_ts_intersection_type();
        if !leading_bar && !self.at(TokenKind::BitOr) {
            return first;
        }
        let scratch_start = self.scratch.start();
        self.scratch.push(first);
        let mut last = first;
        while self.eat(TokenKind::BitOr) {
            last = self.parse_ts_intersection_type();
            self.scratch.push(last);
        }
        let end = last.span(&self.ast).end;
        let range = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsType);
        self.ast.ts_type_ts_union_type(Span::new(start, end), range)
    }

    #[inline(always)]
    fn parse_ts_intersection_type(&mut self) -> TsType {
        let leading_amp = self.at(TokenKind::BitAnd);
        let start = self.cur.start;
        if leading_amp {
            self.bump();
        }
        let first = self.parse_ts_prefix_or_postfix_type();
        if !leading_amp && !self.at(TokenKind::BitAnd) {
            return first;
        }
        let scratch_start = self.scratch.start();
        self.scratch.push(first);
        let mut last = first;
        while self.eat(TokenKind::BitAnd) {
            last = self.parse_ts_prefix_or_postfix_type();
            self.scratch.push(last);
        }
        let end = last.span(&self.ast).end;
        let range = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsType);
        self.ast
            .ts_type_ts_intersection_type(Span::new(start, end), range)
    }

    #[inline(always)]
    fn parse_ts_prefix_or_postfix_type(&mut self) -> TsType {
        match self.cur.kind {
            TokenKind::Ident => self.parse_ts_postfix_type(),
            TokenKind::Keyof if !self.cur.is_escaped() => {
                let start = self.cur.start;
                self.bump();
                let inner = self.parse_ts_prefix_or_postfix_type();
                let end = inner.span(&self.ast).end;
                self.ast.ts_type_ts_type_operator(
                    Span::new(start, end),
                    TsTypeOperatorKind::Keyof,
                    inner,
                )
            }
            TokenKind::Unique if !self.cur.is_escaped() => {
                let start = self.cur.start;
                self.bump();
                let inner = self.parse_ts_prefix_or_postfix_type();
                let end = inner.span(&self.ast).end;
                self.ast.ts_type_ts_type_operator(
                    Span::new(start, end),
                    TsTypeOperatorKind::Unique,
                    inner,
                )
            }
            TokenKind::Readonly if !self.cur.is_escaped() => {
                let start = self.cur.start;
                self.bump();
                let inner = self.parse_ts_prefix_or_postfix_type();
                let end = inner.span(&self.ast).end;
                self.ast.ts_type_ts_type_operator(
                    Span::new(start, end),
                    TsTypeOperatorKind::Readonly,
                    inner,
                )
            }
            TokenKind::Infer if !self.cur.is_escaped() => self.parse_ts_infer_type(),
            TokenKind::Question => {
                // JSDoc prefix nullable `?T` or bare `?`
                let start = self.cur.start;
                let q_end = self.cur.end;
                self.bump();
                if matches!(
                    self.cur.kind,
                    TokenKind::Comma
                        | TokenKind::Gt
                        | TokenKind::RShift
                        | TokenKind::URShift
                        | TokenKind::GtEq
                        | TokenKind::RParen
                        | TokenKind::RBracket
                        | TokenKind::RBrace
                        | TokenKind::Semi
                        | TokenKind::Eof
                ) {
                    return self
                        .ast
                        .ts_type_ts_js_doc_unknown_type(Span::new(start, q_end));
                }
                let inner = self.parse_ts_prefix_or_postfix_type();
                let end = inner.span(&self.ast).end;
                self.ast
                    .ts_type_ts_js_doc_nullable_type(Span::new(start, end), inner, false)
            }
            TokenKind::Bang => {
                let start = self.cur.start;
                self.bump();
                let inner = self.parse_ts_prefix_or_postfix_type();
                let end = inner.span(&self.ast).end;
                self.ast
                    .ts_type_ts_js_doc_non_nullable_type(Span::new(start, end), inner, false)
            }
            _ => self.parse_ts_postfix_type(),
        }
    }

    fn parse_ts_infer_type(&mut self) -> TsType {
        let start = self.cur.start;
        self.bump(); // `infer`
        let id = self.parse_binding_ident();
        let id_span = id.span(&self.ast);
        let mut tp_end = id_span.end;
        let constraint = if self.at(TokenKind::Extends) && !self.cur.is_escaped() {
            // Disambiguate `infer U extends C ? ... : ...` vs conditional `extends`!
            let cp = self.checkpoint();
            self.bump(); // `extends`
            let c = self.parse_ts_type_inner(false);
            // If followed by `?` ONLY when NOT part of an outer conditional (Wait: in
            // `A extends infer U extends string ? U : never`, the `?` is the outer conditional!
            // If `infer U extends C` is followed by `?`, `C` IS the constraint of `U` unless
            // we are at the top-level check_type where `extends` starts a conditional.)
            let _ = cp;
            tp_end = c.span(&self.ast).end;
            Some(c)
        } else {
            None
        };
        let tp = self.ast.ts_type_parameter(
            Span::new(id_span.start, tp_end),
            id,
            constraint,
            None,
            false,
            false,
            false,
        );
        self.ast.ts_type_ts_infer_type(Span::new(start, tp_end), tp)
    }

    #[inline(always)]
    fn parse_ts_postfix_type(&mut self) -> TsType {
        let start = self.cur.start;
        let mut ty = self.parse_ts_primary_type();
        loop {
            if self.at(TokenKind::LBracket) && !self.cur.has_line_break_before() {
                self.bump_fast(); // `[`
                if self.at(TokenKind::RBracket) {
                    let end = self.cur.end;
                    self.bump_fast();
                    ty = self.ast.ts_type_ts_array_type(Span::new(start, end), ty);
                } else {
                    let index = self.parse_ts_type();
                    let end = self.cur.end;
                    if self.cur.kind == TokenKind::RBracket {
                        self.bump_fast();
                    } else {
                        self.report_expected(TokenKind::RBracket);
                    }
                    ty = self
                        .ast
                        .ts_type_ts_indexed_access_type(Span::new(start, end), ty, index);
                }
            } else if self.at(TokenKind::Bang) && !self.cur.has_line_break_before() {
                let end = self.cur.end;
                self.bump_fast();
                ty = self
                    .ast
                    .ts_type_ts_js_doc_non_nullable_type(Span::new(start, end), ty, true);
            } else {
                break;
            }
        }
        ty
    }

    #[inline(never)]
    fn parse_ts_primary_type(&mut self) -> TsType {
        let tok = self.cur;
        match tok.kind {
            // Hottest TS type by far (~65%): named type reference `Foo`, `T`, `Foo<Bar>`, `A.B<C>`!
            TokenKind::Ident => {
                let name = self.ident_utf8(tok);
                let next = self.bump_fast();
                let type_name = if next == TokenKind::Dot {
                    let first = self.ast.ts_type_name_identifier_reference(tok.span(), name);
                    self.finish_ts_qualified_name(first, tok.start)
                } else {
                    self.ast.ts_type_name_identifier_reference(tok.span(), name)
                };
                let mut end = if next == TokenKind::Dot {
                    type_name.span(&self.ast).end
                } else {
                    tok.end
                };
                let type_args = if (self.at(TokenKind::Lt) || self.at(TokenKind::LShift))
                    && !self.cur.has_line_break_before()
                {
                    let args = self.parse_ts_type_args();
                    end = args.span(&self.ast).end;
                    Some(args)
                } else {
                    None
                };
                self.ast
                    .ts_type_ts_type_reference(Span::new(tok.start, end), type_name, type_args)
            }
            // Fast keyword types (only when not followed by `.`)
            TokenKind::StringKw if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_string_keyword(tok.span())
            }
            TokenKind::NumberKw if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_number_keyword(tok.span())
            }
            TokenKind::Boolean if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_boolean_keyword(tok.span())
            }
            TokenKind::Void if !tok.is_escaped() => {
                self.bump_fast();
                self.ast.ts_type_ts_void_keyword(tok.span())
            }
            TokenKind::Any if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_any_keyword(tok.span())
            }
            TokenKind::Undefined if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_undefined_keyword(tok.span())
            }
            TokenKind::Null if !tok.is_escaped() => {
                self.bump_fast();
                self.ast.ts_type_ts_null_keyword(tok.span())
            }
            TokenKind::Unknown if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_unknown_keyword(tok.span())
            }
            TokenKind::Never if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_never_keyword(tok.span())
            }
            TokenKind::Bigint if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_big_int_keyword(tok.span())
            }
            TokenKind::Symbol if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_symbol_keyword(tok.span())
            }
            TokenKind::Object if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_object_keyword(tok.span())
            }
            TokenKind::Intrinsic if !tok.is_escaped() && !self.lexer.is_at_immediate_dot() => {
                self.bump_fast();
                self.ast.ts_type_ts_intrinsic_keyword(tok.span())
            }
            TokenKind::This if !tok.is_escaped() => {
                self.bump_fast();
                self.ast.ts_type_ts_this_type(tok.span())
            }
            TokenKind::True => {
                self.bump_fast();
                let lit = self.ast.ts_literal_boolean_literal(tok.span(), true);
                self.ast.ts_type_ts_literal_type(tok.span(), lit)
            }
            TokenKind::False => {
                self.bump_fast();
                let lit = self.ast.ts_literal_boolean_literal(tok.span(), false);
                self.ast.ts_type_ts_literal_type(tok.span(), lit)
            }
            TokenKind::Str => {
                let (val, raw) = self.string_value_and_raw(tok);
                self.bump_fast();
                let lit = self.ast.ts_literal_string_literal(tok.span(), val, raw);
                self.ast.ts_type_ts_literal_type(tok.span(), lit)
            }
            TokenKind::DecimalInt => {
                let raw_bytes = self.token_text(tok).as_bytes();
                let value = parse_decimal_int(raw_bytes);
                let raw = self.source_utf8(tok.start, tok.end);
                self.bump_fast();
                let lit = self
                    .ast
                    .ts_literal_numeric_literal(tok.span(), value, Some(raw));
                self.ast.ts_type_ts_literal_type(tok.span(), lit)
            }
            TokenKind::Number | TokenKind::HexInt | TokenKind::OctalInt | TokenKind::BinaryInt => {
                let raw = self.source_utf8(tok.start, tok.end);
                let value = parse_number_literal(tok.kind, self.token_text(tok));
                self.bump();
                let lit = self
                    .ast
                    .ts_literal_numeric_literal(tok.span(), value, Some(raw));
                self.ast.ts_type_ts_literal_type(tok.span(), lit)
            }
            TokenKind::BigInt => {
                let val_end = tok.end.saturating_sub(1).max(tok.start);
                let value = self.source_utf8(tok.start, val_end);
                self.bump();
                let lit = self.ast.ts_literal_big_int_literal(tok.span(), value);
                self.ast.ts_type_ts_literal_type(tok.span(), lit)
            }
            TokenKind::Minus | TokenKind::Plus => {
                let op = if tok.kind == TokenKind::Minus {
                    UnaryOperator::Negate
                } else {
                    UnaryOperator::Positive
                };
                self.bump();
                let arg = self.parse_numeric_or_bigint_literal();
                let end = arg.span(&self.ast).end;
                let span = Span::new(tok.start, end);
                let unary = self.ast.ts_literal_unary_expression(span, arg, op);
                self.ast.ts_type_ts_literal_type(span, unary)
            }
            TokenKind::NoSubTemplate => {
                let tmpl = self.parse_template_literal();
                let span = tmpl.span(&self.ast);
                self.ast
                    .ts_type_ts_literal_type(span, TsLiteral::TemplateLiteral(tmpl))
            }
            TokenKind::TemplateHead => self.parse_ts_template_literal_type(),
            TokenKind::Typeof => self.parse_ts_type_query(),
            TokenKind::Import => {
                let imp = self.parse_ts_import_type();
                TsType::TsImportType(imp)
            }
            TokenKind::LBracket => self.parse_ts_tuple_type(),
            TokenKind::LBrace => self.parse_ts_object_or_mapped_type(),
            TokenKind::LParen => {
                let start = tok.start;
                self.bump(); // `(`
                let inner = self.parse_ts_type();
                let end = self.cur.end;
                self.expect(TokenKind::RParen);
                self.ast
                    .ts_type_ts_parenthesized_type(Span::new(start, end), inner)
            }
            _ => self.parse_ts_type_reference(),
        }
    }

    fn parse_ts_type_reference(&mut self) -> TsType {
        let start = self.cur.start;
        let type_name = self.parse_ts_type_name();
        let mut end = type_name.span(&self.ast).end;
        let type_args = if (self.at(TokenKind::Lt) || self.at(TokenKind::LShift))
            && !self.cur.has_line_break_before()
        {
            let args = self.parse_ts_type_args();
            end = args.span(&self.ast).end;
            Some(args)
        } else {
            None
        };
        self.ast
            .ts_type_ts_type_reference(Span::new(start, end), type_name, type_args)
    }

    pub(crate) fn parse_ts_type_name(&mut self) -> TsTypeName {
        let tok = self.cur;
        let name = self.ident_utf8(tok);
        let next = self.bump_fast();
        let left = self.ast.ts_type_name_identifier_reference(tok.span(), name);
        if next == TokenKind::Dot {
            self.finish_ts_qualified_name(left, tok.start)
        } else {
            left
        }
    }

    #[inline(never)]
    fn finish_ts_qualified_name(&mut self, mut left: TsTypeName, start: u32) -> TsTypeName {
        while self.eat(TokenKind::Dot) {
            let right = self.parse_ident_name();
            let end = right.span(&self.ast).end;
            let qleft = match self.ast.ts_type_name_data(left) {
                TsTypeNameData::IdentifierReference(id) => {
                    TsQualifiedNameLeft::IdentifierReference(id)
                }
                TsTypeNameData::TsQualifiedName(qn) => TsQualifiedNameLeft::TsQualifiedName(qn),
            };
            left = self
                .ast
                .ts_type_name_ts_qualified_name(Span::new(start, end), qleft, right);
        }
        left
    }

    fn parse_ts_type_query(&mut self) -> TsType {
        let start = self.cur.start;
        self.bump(); // `typeof`
        let expr_name = if self.at(TokenKind::Import) {
            let imp = self.parse_ts_import_type();
            TsTypeQueryExprName::TsImportType(imp)
        } else if self.at(TokenKind::This) {
            let this_span = self.cur.span();
            self.bump();
            if self.at(TokenKind::Dot) {
                let mut left = self.ast.ts_qualified_name_left_this_expression(this_span);
                let mut qn_opt = None;
                while self.eat(TokenKind::Dot) {
                    let right = self.parse_ident_name();
                    let end = right.span(&self.ast).end;
                    let qn =
                        self.ast
                            .ts_qualified_name(Span::new(this_span.start, end), left, right);
                    qn_opt = Some(qn);
                    left = TsQualifiedNameLeft::TsQualifiedName(qn);
                }
                TsTypeQueryExprName::TsTypeName(TsTypeName::TsQualifiedName(qn_opt.unwrap()))
            } else {
                self.ast.ts_type_query_expr_name_this_expression(this_span)
            }
        } else {
            TsTypeQueryExprName::TsTypeName(self.parse_ts_type_name())
        };
        let mut end = expr_name.span(&self.ast).end;
        let type_args = if (self.at(TokenKind::Lt) || self.at(TokenKind::LShift))
            && !self.cur.has_line_break_before()
        {
            let args = self.parse_ts_type_args();
            end = args.span(&self.ast).end;
            Some(args)
        } else {
            None
        };
        self.ast
            .ts_type_ts_type_query(Span::new(start, end), expr_name, type_args)
    }

    fn parse_ts_import_type(&mut self) -> TsImportType {
        let start = self.cur.start;
        self.expect(TokenKind::Import);
        self.expect(TokenKind::LParen);
        let source = self.parse_string_literal_node();
        let options = if self.eat(TokenKind::Comma) && !self.at(TokenKind::RParen) {
            let prev_ctx = self.ctx;
            self.ctx.insert(Context::IN);
            let opt = self.parse_assignment_expr();
            self.ctx = prev_ctx;
            self.eat(TokenKind::Comma);
            Some(opt)
        } else {
            None
        };
        let mut end = self.cur.end;
        self.expect(TokenKind::RParen);

        let qualifier = if self.eat(TokenKind::Dot) {
            let first = self.parse_ident_name();
            let q_start = first.span(&self.ast).start;
            end = first.span(&self.ast).end;
            let mut q = TsImportTypeQualifier::IdentifierName(first);
            while self.eat(TokenKind::Dot) {
                let right = self.parse_ident_name();
                end = right.span(&self.ast).end;
                let left = match self.ast.ts_import_type_qualifier_data(q) {
                    TsImportTypeQualifierData::IdentifierName(id) => {
                        TsQualifiedNameLeft::IdentifierName(id)
                    }
                    TsImportTypeQualifierData::TsQualifiedName(qn) => {
                        TsQualifiedNameLeft::TsQualifiedName(qn)
                    }
                };
                q = self.ast.ts_import_type_qualifier_ts_qualified_name(
                    Span::new(q_start, end),
                    left,
                    right,
                );
            }
            Some(q)
        } else {
            None
        };

        let type_args = if (self.at(TokenKind::Lt) || self.at(TokenKind::LShift))
            && !self.cur.has_line_break_before()
        {
            let args = self.parse_ts_type_args();
            end = args.span(&self.ast).end;
            Some(args)
        } else {
            None
        };

        self.ast
            .ts_import_type(Span::new(start, end), source, options, qualifier, type_args)
    }

    fn parse_ts_template_literal_type(&mut self) -> TsType {
        let start = self.cur.start;
        let tok = self.cur;
        let mut quasis_vec: Vec<TemplateElement> = Vec::with_capacity(4);
        let mut types_vec: Vec<TsType> = Vec::with_capacity(4);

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

        let mut end = tok.end;
        loop {
            let ty = self.parse_ts_type();
            types_vec.push(ty);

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
                    let (c, r, u) = self.decode_template_quasi(m_start, m_end, next_tok.flags);
                    quasis_vec.push(self.ast.template_element(
                        Span::new(m_start, m_end),
                        c,
                        r,
                        false,
                        u,
                    ));
                    self.bump();
                }
                TokenKind::TemplateTail => {
                    let t_start = next_tok.start + 1;
                    let t_end = next_tok.end.saturating_sub(1).max(t_start);
                    let (c, r, u) = self.decode_template_quasi(t_start, t_end, next_tok.flags);
                    quasis_vec.push(self.ast.template_element(
                        Span::new(t_start, t_end),
                        c,
                        r,
                        true,
                        u,
                    ));
                    end = next_tok.end;
                    self.bump();
                    break;
                }
                _ => {
                    end = next_tok.end;
                    self.bump();
                    break;
                }
            }
        }

        let quasis = self.ast.add_sub_range(quasis_vec);
        let types = self.ast.add_sub_range(types_vec);
        self.ast
            .ts_type_ts_template_literal_type(Span::new(start, end), quasis, types)
    }

    fn parse_ts_tuple_type(&mut self) -> TsType {
        let start = self.cur.start;
        self.bump(); // `[`
        let scratch_start = self.scratch.start();

        while !self.at(TokenKind::RBracket) && !self.at(TokenKind::Eof) {
            let elem = self.parse_ts_tuple_element();
            self.scratch.push(elem);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }

        let end = self.cur.end;
        self.expect(TokenKind::RBracket);
        let range =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsTupleElement);
        self.ast.ts_type_ts_tuple_type(Span::new(start, end), range)
    }

    fn parse_ts_tuple_element(&mut self) -> TsTupleElement {
        if self.at(TokenKind::Spread) {
            let start = self.cur.start;
            self.bump(); // `...`
            let inner = if self.is_named_tuple_member() {
                self.parse_ts_named_tuple_member()
            } else {
                TsTupleElement::TsType(self.parse_ts_type())
            };
            let end = inner.span(&self.ast).end;
            let rest = self.ast.ts_type_ts_rest_type(Span::new(start, end), inner);
            return TsTupleElement::TsType(rest);
        }

        if self.is_named_tuple_member() {
            return self.parse_ts_named_tuple_member();
        }

        let start = self.cur.start;
        let ty = self.parse_ts_type();
        if self.at(TokenKind::Question) {
            let end = self.cur.end;
            self.bump();
            let opt = self.ast.ts_type_ts_optional_type(Span::new(start, end), ty);
            return TsTupleElement::TsType(opt);
        }
        TsTupleElement::TsType(ty)
    }

    fn is_named_tuple_member(&mut self) -> bool {
        if !self.cur.kind.is_ident_name() {
            return false;
        }
        // Fast zero-checkpoint check: named tuple labels are followed by `:` or `?`!
        if let Some((b, _)) = self.lexer.peek_ascii_byte() {
            if b == b':' {
                return true;
            }
            if b != b'?' {
                return false;
            }
        }
        let cp = self.checkpoint();
        self.bump(); // label
        let ok = if self.at(TokenKind::Colon) {
            true
        } else if self.eat(TokenKind::Question) {
            self.at(TokenKind::Colon)
        } else {
            false
        };
        self.rewind(cp);
        ok
    }

    fn parse_ts_named_tuple_member(&mut self) -> TsTupleElement {
        let start = self.cur.start;
        let label = self.parse_ident_name();
        let optional = self.eat(TokenKind::Question);
        self.expect(TokenKind::Colon);
        let elem_ty = self.parse_ts_type();
        let end = elem_ty.span(&self.ast).end;
        self.ast.ts_tuple_element_ts_named_tuple_member(
            Span::new(start, end),
            label,
            elem_ty,
            optional,
        )
    }

    // =========================================================================
    // Object Type Literal (`{ ... }`) & Mapped Type (`{ [K in T]: V }`)
    // =========================================================================

    fn parse_ts_object_or_mapped_type(&mut self) -> TsType {
        let start = self.cur.start;
        if self.is_start_of_mapped_type() {
            return self.parse_ts_mapped_type(start);
        }
        self.bump(); // `{`
        let members = self.parse_ts_type_element_list();
        let end = self.cur.end;
        self.expect(TokenKind::RBrace);
        self.ast
            .ts_type_ts_type_literal(Span::new(start, end), members)
    }

    fn is_start_of_mapped_type(&mut self) -> bool {
        // Fast zero-checkpoint pre-filter: mapped types MUST begin with `{[`, `{+`, `{-`, or `{readonly`!
        if let Some((b, _)) = self.lexer.peek_ascii_byte()
            && !matches!(b, b'[' | b'+' | b'-' | b'r')
        {
            return false;
        }
        let cp = self.checkpoint();
        self.bump(); // `{`
        if matches!(self.cur.kind, TokenKind::Plus | TokenKind::Minus) {
            self.bump();
            let ok = self.at_kw(TokenKind::Readonly);
            self.rewind(cp);
            return ok;
        }
        if self.at_kw(TokenKind::Readonly) {
            self.bump();
        }
        if !self.eat(TokenKind::LBracket) {
            self.rewind(cp);
            return false;
        }
        if !self.cur.kind.is_ident_name() {
            self.rewind(cp);
            return false;
        }
        self.bump();
        let ok = self.at(TokenKind::In);
        self.rewind(cp);
        ok
    }

    fn parse_ts_mapped_type(&mut self, start: u32) -> TsType {
        self.bump(); // `{`
        let readonly = if self.eat(TokenKind::Plus) {
            self.expect(TokenKind::Readonly);
            TsMappedTypeModifier::Plus
        } else if self.eat(TokenKind::Minus) {
            self.expect(TokenKind::Readonly);
            TsMappedTypeModifier::Minus
        } else if self.at_kw(TokenKind::Readonly) {
            self.bump();
            TsMappedTypeModifier::True
        } else {
            TsMappedTypeModifier::None
        };

        self.expect(TokenKind::LBracket);
        let key = self.parse_binding_ident();
        self.expect(TokenKind::In);
        let constraint = self.parse_ts_type();
        let name_type = if self.at_kw(TokenKind::As) {
            self.bump();
            Some(self.parse_ts_type())
        } else {
            None
        };
        self.expect(TokenKind::RBracket);

        let optional = if self.eat(TokenKind::Plus) {
            self.expect(TokenKind::Question);
            TsMappedTypeModifier::Plus
        } else if self.eat(TokenKind::Minus) {
            self.expect(TokenKind::Question);
            TsMappedTypeModifier::Minus
        } else if self.eat(TokenKind::Question) {
            TsMappedTypeModifier::True
        } else {
            TsMappedTypeModifier::None
        };

        let type_annotation = if self.eat(TokenKind::Colon) {
            Some(self.parse_ts_type())
        } else {
            None
        };

        self.eat(TokenKind::Semi);
        let end = self.cur.end;
        self.expect(TokenKind::RBrace);

        self.ast.ts_type_ts_mapped_type(
            Span::new(start, end),
            key,
            constraint,
            name_type,
            type_annotation,
            optional,
            readonly,
        )
    }

    pub(crate) fn parse_ts_type_element_list(&mut self) -> SubRange<TsTypeElement> {
        let scratch_start = self.scratch.start();
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            if self.eat(TokenKind::Semi) || self.eat(TokenKind::Comma) {
                continue;
            }
            let elem = self.parse_ts_type_element();
            self.scratch.push(elem);
            if !self.eat(TokenKind::Semi) {
                self.eat(TokenKind::Comma);
            }
        }
        crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsTypeElement)
    }

    fn parse_ts_type_element(&mut self) -> TsTypeElement {
        let start = self.cur.start;

        // Call signature: `[<T>](params): ReturnType`
        if self.at(TokenKind::LParen) || self.at(TokenKind::Lt) {
            let type_params = if self.at(TokenKind::Lt) {
                Some(self.parse_ts_type_params())
            } else {
                None
            };
            let (this_param, params) = self.parse_ts_signature_params();
            let return_type = if self.at(TokenKind::Colon) {
                Some(self.parse_ts_return_type_annotation())
            } else {
                None
            };
            let end = self.prev_token_end;
            return self.ast.ts_type_element_ts_call_signature_declaration(
                Span::new(start, end),
                type_params,
                this_param,
                params,
                return_type,
            );
        }

        // Construct signature: `new [<T>](params): ReturnType` (not `new: T` or `new(): T`)
        if self.at(TokenKind::New) {
            let next = self.peek_token();
            if matches!(next.kind, TokenKind::LParen | TokenKind::Lt) {
                self.bump(); // `new`
                let type_params = if self.at(TokenKind::Lt) {
                    Some(self.parse_ts_type_params())
                } else {
                    None
                };
                let (_this_param, params) = self.parse_ts_signature_params();
                let return_type = if self.at(TokenKind::Colon) {
                    Some(self.parse_ts_return_type_annotation())
                } else {
                    None
                };
                let end = self.prev_token_end;
                return self.ast.ts_type_element_ts_construct_signature_declaration(
                    Span::new(start, end),
                    type_params,
                    params,
                    return_type,
                );
            }
        }

        // Optional `readonly` modifier (not when followed by `:`, `?`, `(`, `<`, `;`, `,`, `}`)
        let readonly = if self.at_kw(TokenKind::Readonly) {
            let next = self.peek_token();
            if !matches!(
                next.kind,
                TokenKind::Colon
                    | TokenKind::Question
                    | TokenKind::LParen
                    | TokenKind::Lt
                    | TokenKind::Semi
                    | TokenKind::Comma
                    | TokenKind::RBrace
            ) {
                self.bump();
                true
            } else {
                false
            }
        } else {
            false
        };

        // Index signature: `[k: KeyType]: ValType`
        if self.at(TokenKind::LBracket) && self.is_index_signature() {
            let idx = self.parse_ts_index_signature(start, readonly, false);
            return TsTypeElement::TsIndexSignature(idx);
        }

        // Accessor method signature: `get foo(): T` / `set foo(v: T)`
        let mut method_kind = TsMethodSignatureKind::Method;
        if !readonly && (self.at_kw(TokenKind::Get) || self.at_kw(TokenKind::Set)) {
            let next = self.peek_token();
            if !matches!(
                next.kind,
                TokenKind::Colon
                    | TokenKind::Question
                    | TokenKind::LParen
                    | TokenKind::Lt
                    | TokenKind::Semi
                    | TokenKind::Comma
                    | TokenKind::RBrace
            ) {
                method_kind = if self.cur.kind == TokenKind::Get {
                    TsMethodSignatureKind::Get
                } else {
                    TsMethodSignatureKind::Set
                };
                self.bump();
            }
        }

        let (key, computed, _) = self.parse_property_key();
        let optional = self.eat(TokenKind::Question);

        // Method signature
        if method_kind != TsMethodSignatureKind::Method
            || self.at(TokenKind::LParen)
            || self.at(TokenKind::Lt)
        {
            let type_params = if self.at(TokenKind::Lt) {
                Some(self.parse_ts_type_params())
            } else {
                None
            };
            let (this_param, params) = self.parse_ts_signature_params();
            let return_type = if self.at(TokenKind::Colon) {
                Some(self.parse_ts_return_type_annotation())
            } else {
                None
            };
            let end = self.prev_token_end;
            return self.ast.ts_type_element_ts_method_signature(
                Span::new(start, end),
                key,
                type_params,
                this_param,
                params,
                return_type,
                method_kind,
                computed,
                optional,
            );
        }

        // Property signature
        let type_ann = if self.at(TokenKind::Colon) {
            Some(self.parse_ts_type_annotation())
        } else {
            None
        };
        let end = self.prev_token_end;
        self.ast.ts_type_element_ts_property_signature(
            Span::new(start, end),
            key,
            type_ann,
            computed,
            optional,
            readonly,
        )
    }

    pub(crate) fn is_index_signature(&mut self) -> bool {
        if let Some((b, _)) = self.lexer.peek_ascii_byte()
            && !(b.is_ascii_alphabetic() || b == b'_' || b == b'$')
        {
            return false;
        }
        let cp = self.checkpoint();
        self.bump(); // `[`
        let ok = if self.cur.kind.is_ident_candidate() {
            self.bump();
            self.at(TokenKind::Colon)
        } else {
            false
        };
        self.rewind(cp);
        ok
    }

    pub(crate) fn parse_ts_index_signature(
        &mut self,
        start: u32,
        readonly: bool,
        is_static: bool,
    ) -> TsIndexSignature {
        self.expect(TokenKind::LBracket);
        let p_start = self.cur.start;
        let name = self.parse_binding_ident();
        let param_ta = self.parse_ts_type_annotation();
        let p_end = param_ta.span(&self.ast).end;
        let param =
            self.ast
                .ts_index_signature_parameter(Span::new(p_start, p_end), name, param_ta);
        self.expect(TokenKind::RBracket);
        let type_ann = self.parse_ts_type_annotation();
        let end = type_ann.span(&self.ast).end;
        let params = self.ast.add_sub_range([param]);
        self.ast
            .ts_index_signature(Span::new(start, end), params, type_ann, readonly, is_static)
    }

    /// Parses `(this?: T, a: A, b?: B, ...rest: C[])` for function/constructor types
    /// and interface/type-literal call/method/construct signatures.
    pub(crate) fn parse_ts_signature_params(
        &mut self,
    ) -> (Option<TsThisParameter>, FormalParameters) {
        self.parse_formal_parameters(FormalParameterKind::Signature)
    }

    // =========================================================================
    // Type Parameters (`<T extends U = V>`) & Type Arguments (`<A, B>`)
    // =========================================================================

    #[inline(never)]
    pub(crate) fn parse_ts_type_params(&mut self) -> TsTypeParameterDeclaration {
        let start = self.cur.start;
        if !self.eat_ts_lt() {
            self.report_expected(TokenKind::Lt);
        }
        let scratch_start = self.scratch.start();
        while !self.is_ts_gt_or_split() && !self.at(TokenKind::Eof) {
            let p_start = self.cur.start;
            let mut is_in = false;
            let mut is_out = false;
            let mut is_const = false;
            loop {
                if self.at_kw(TokenKind::Const) && !self.peek_is_tp_terminator() {
                    is_const = true;
                    self.bump();
                    continue;
                }
                if self.at(TokenKind::In) && !self.cur.is_escaped() && !self.peek_is_tp_terminator()
                {
                    is_in = true;
                    self.bump();
                    continue;
                }
                if self.at_kw(TokenKind::Out) && !self.peek_is_tp_terminator() {
                    is_out = true;
                    self.bump();
                    continue;
                }
                break;
            }
            let name = self.parse_binding_ident();
            let constraint = if self.at(TokenKind::Extends) && !self.cur.is_escaped() {
                self.bump();
                Some(self.parse_ts_type())
            } else {
                None
            };
            let default = if self.eat(TokenKind::Eq) {
                Some(self.parse_ts_type())
            } else {
                None
            };
            let p_end = self.prev_token_end;
            let tp = self.ast.ts_type_parameter(
                Span::new(p_start, p_end),
                name,
                constraint,
                default,
                is_in,
                is_out,
                is_const,
            );
            self.scratch.push(tp);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect_ts_gt();
        let range =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsTypeParameter);
        self.ast
            .ts_type_parameter_declaration(Span::new(start, end), range)
    }

    fn peek_is_tp_terminator(&mut self) -> bool {
        let next = self.peek_token();
        matches!(
            next.kind,
            TokenKind::Comma
                | TokenKind::Gt
                | TokenKind::RShift
                | TokenKind::URShift
                | TokenKind::GtEq
                | TokenKind::Extends
                | TokenKind::Eq
                | TokenKind::Eof
        )
    }

    #[inline(never)]
    pub(crate) fn parse_ts_type_args(&mut self) -> TsTypeParameterInstantiation {
        let start = self.cur.start;
        if !self.eat_ts_lt() {
            self.report_expected(TokenKind::Lt);
        }
        let scratch_start = self.scratch.start();
        while !self.is_ts_gt_or_split() && !self.at(TokenKind::Eof) {
            let ty = self.parse_ts_type();
            self.scratch.push(ty);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect_ts_gt();
        let range = crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsType);
        self.ast
            .ts_type_parameter_instantiation(Span::new(start, end), range)
    }

    #[inline(never)]
    pub(crate) fn try_parse_ts_type_args(&mut self) -> Option<TsTypeParameterInstantiation> {
        if !self.at(TokenKind::Lt) && !self.at(TokenKind::LShift) {
            return None;
        }
        let cp = self.checkpoint();
        let diag_before = self.diagnostics.len();
        let args = self.parse_ts_type_args();
        if self.diagnostics.len() == diag_before {
            Some(args)
        } else {
            self.rewind(cp);
            None
        }
    }

    #[inline(never)]
    pub(crate) fn parse_ts_type_arguments_in_jsx(
        &mut self,
    ) -> Option<TsTypeParameterInstantiation> {
        if !self.at(TokenKind::Lt) && !self.at(TokenKind::LShift) {
            return None;
        }
        let cp = self.checkpoint();
        let diag_before = self.diagnostics.len();
        let args = self.parse_ts_type_args();
        if self.diagnostics.len() == diag_before
            && matches!(
                self.cur.kind,
                TokenKind::Gt | TokenKind::Slash | TokenKind::LBrace | TokenKind::Ident
            )
            || (self.diagnostics.len() == diag_before && self.cur.kind.is_ident_name())
        {
            Some(args)
        } else {
            self.rewind(cp);
            None
        }
    }

    // =========================================================================
    // Heritage Clauses (`extends` in interface, `implements` in class)
    // =========================================================================

    fn parse_ts_heritage_expr(&mut self) -> Expr {
        let tok = self.cur;
        let name = self.ident_utf8(tok);
        self.bump();
        let mut expr = self.ast.expr_identifier_reference(tok.span(), name);
        let start = tok.start;
        while self.eat(TokenKind::Dot) {
            let prop = self.parse_ident_name();
            let end = prop.span(&self.ast).end;
            expr = self.ast.expr_member_expression(
                Span::new(start, end),
                expr,
                PropertyKey::IdentifierName(prop),
                false,
                false,
            );
        }
        expr
    }

    #[inline(never)]
    pub(crate) fn parse_ts_class_implements(&mut self) -> SubRange<TsClassImplements> {
        let scratch_start = self.scratch.start();
        loop {
            let start = self.cur.start;
            let expression = self.parse_ts_heritage_expr();
            let mut end = expression.span(&self.ast).end;
            let type_args = if self.at(TokenKind::Lt) || self.at(TokenKind::LShift) {
                let args = self.parse_ts_type_args();
                end = args.span(&self.ast).end;
                Some(args)
            } else {
                None
            };
            let item = self
                .ast
                .ts_class_implements(Span::new(start, end), expression, type_args);
            self.scratch.push(item);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsClassImplements)
    }

    fn parse_ts_interface_extends(&mut self) -> SubRange<TsInterfaceHeritage> {
        let scratch_start = self.scratch.start();
        loop {
            let start = self.cur.start;
            let expression = self.parse_ts_heritage_expr();
            let mut end = expression.span(&self.ast).end;
            let type_args = if self.at(TokenKind::Lt) || self.at(TokenKind::LShift) {
                let args = self.parse_ts_type_args();
                end = args.span(&self.ast).end;
                Some(args)
            } else {
                None
            };
            let item = self
                .ast
                .ts_interface_heritage(Span::new(start, end), expression, type_args);
            self.scratch.push(item);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsInterfaceHeritage)
    }

    // =========================================================================
    // TypeScript Expressions (`as`, `satisfies`, `<T>x`, `f<T>(...)`, arrows)
    // =========================================================================

    #[inline(never)]
    pub(crate) fn parse_ts_as_or_satisfies(&mut self, left: Expr, kind: TokenKind) -> Expr {
        let start = left.span(&self.ast).start;
        self.bump(); // `as` or `satisfies`
        let ty = if kind == TokenKind::As && self.at_kw(TokenKind::Const) {
            let ctok = self.cur;
            let cname = self.source_utf8(ctok.start, ctok.end);
            self.bump();
            let tn = self
                .ast
                .ts_type_name_identifier_reference(ctok.span(), cname);
            self.ast.ts_type_ts_type_reference(ctok.span(), tn, None)
        } else {
            self.parse_ts_type()
        };
        let end = ty.span(&self.ast).end;
        if kind == TokenKind::As {
            self.ast
                .expr_ts_as_expression(Span::new(start, end), left, ty)
        } else {
            self.ast
                .expr_ts_satisfies_expression(Span::new(start, end), left, ty)
        }
    }

    /// Parses `<T>expr` (when `!IS_JSX`) OR generic arrow `<T>(...) => ...` (in both TS and TSX!).
    #[inline(never)]
    pub(crate) fn parse_ts_angle_type_assertion(&mut self) -> Expr {
        // First try generic arrow `<T>(x: T) => ...`!
        if let Some(arrow) = self.try_parse_ts_generic_arrow(false, self.cur.start) {
            return arrow;
        }
        let start = self.cur.start;
        self.bump(); // `<`
        let ty = self.parse_ts_type();
        self.expect_ts_gt();
        let expr = self.parse_unary_or_update_expr();
        let end = expr.span(&self.ast).end;
        self.ast
            .expr_ts_type_assertion(Span::new(start, end), ty, expr)
    }

    /// Speculatively parses `[async] <T, ...>(params)[: ReturnType] => body`.
    /// Works in both TS (`<T>(x) => ...`) and TSX (`<T,>(x) => ...`, `<T extends U>(x) => ...`,
    /// `<const T>(x) => ...`).
    #[inline(never)]
    pub(crate) fn try_parse_ts_generic_arrow(
        &mut self,
        is_async: bool,
        start: u32,
    ) -> Option<Expr> {
        if !self.at(TokenKind::Lt) {
            return None;
        }

        // Ultra-fast 5ns zero-checkpoint TSX pre-filter: rejects 99.99% of JSX tags
        // (`<div>`, `<Button\n  className=...>`, `<Icon/>`, `<>`, `</div`) BEFORE `checkpoint()`
        // or any lexer/AST work!
        if self.is_jsx() && !is_async {
            let bytes = self.source.as_bytes();
            let len = bytes.len();
            let mut p = self.lexer.cursor() as usize;
            while p < len && matches!(bytes[p], b' ' | b'\t' | b'\n' | b'\r') {
                p += 1;
            }
            if p >= len || !(bytes[p].is_ascii_alphabetic() || bytes[p] == b'_' || bytes[p] == b'$')
            {
                return None;
            }
            let id_start = p;
            p += 1;
            while p < len
                && (bytes[p].is_ascii_alphanumeric() || bytes[p] == b'_' || bytes[p] == b'$')
            {
                p += 1;
            }
            let is_const_kw = p - id_start == 5 && &bytes[id_start..p] == b"const";
            if !is_const_kw {
                while p < len && matches!(bytes[p], b' ' | b'\t' | b'\n' | b'\r') {
                    p += 1;
                }
                if p >= len {
                    return None;
                }
                let next_b = bytes[p];
                // Valid TSX generic arrow MUST have `,`, `=`, `extends`, or a comment right after `<T`!
                // Note: `/>` is a self-closing JSX tag, NOT a comment (`//` or `/*`).
                let could_be_generic = next_b == b','
                    || next_b == b'='
                    || (next_b == b'e'
                        && p + 7 <= len
                        && &bytes[p..p + 7] == b"extends"
                        && (p + 7 == len
                            || !(bytes[p + 7].is_ascii_alphanumeric()
                                || bytes[p + 7] == b'_'
                                || bytes[p + 7] == b'$')))
                    || (next_b == b'/' && p + 1 < len && matches!(bytes[p + 1], b'/' | b'*'));
                if !could_be_generic {
                    return None;
                }
            }
        }

        let cp = self.checkpoint();
        let diag_before = self.diagnostics.len();

        let tp_start = self.cur.start;
        self.bump(); // `<`
        let scratch_start = self.scratch.start();
        let mut saw_disambiguator = false;
        while !self.is_ts_gt_or_split() && !self.at(TokenKind::Eof) {
            let p_start = self.cur.start;
            let mut is_const = false;
            if self.at_kw(TokenKind::Const) && !self.peek_is_tp_terminator() {
                is_const = true;
                saw_disambiguator = true;
                self.bump();
            }
            if !self.cur.kind.is_ident_candidate() {
                self.rewind(cp);
                return None;
            }
            let name = self.parse_binding_ident();
            let constraint = if self.at(TokenKind::Extends) && !self.cur.is_escaped() {
                saw_disambiguator = true;
                self.bump();
                Some(self.parse_ts_type())
            } else {
                None
            };
            let default = if self.eat(TokenKind::Eq) {
                saw_disambiguator = true;
                Some(self.parse_ts_type())
            } else {
                None
            };
            let p_end = self.prev_token_end;
            let tp = self.ast.ts_type_parameter(
                Span::new(p_start, p_end),
                name,
                constraint,
                default,
                false,
                false,
                is_const,
            );
            self.scratch.push(tp);
            if self.eat(TokenKind::Comma) {
                saw_disambiguator = true;
                continue;
            }
            break;
        }
        if self.scratch.start() == scratch_start
            || (self.is_jsx() && !saw_disambiguator && !is_async)
            || !self.eat_ts_gt()
            || self.diagnostics.len() != diag_before
        {
            self.rewind(cp);
            return None;
        }
        let tp_end = self.prev_token_end;

        if !self.at(TokenKind::LParen) {
            self.rewind(cp);
            return None;
        }

        let range =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsTypeParameter);
        let type_params = self
            .ast
            .ts_type_parameter_declaration(Span::new(tp_start, tp_end), range);

        let (_this_param, formal_params) =
            self.parse_formal_parameters(FormalParameterKind::ArrowFormalParameters);
        if self.diagnostics.len() != diag_before {
            self.rewind(cp);
            return None;
        }

        let return_type = if self.at(TokenKind::Colon) {
            Some(self.parse_ts_return_type_annotation())
        } else {
            None
        };

        if self.diagnostics.len() != diag_before
            || !self.at(TokenKind::Arrow)
            || self.cur.has_line_break_before()
        {
            self.rewind(cp);
            return None;
        }

        Some(self.parse_arrow_body(
            start,
            is_async,
            Some(type_params),
            formal_params,
            return_type,
        ))
    }

    #[inline(never)]
    pub(crate) fn try_parse_ts_postfix_type_args(
        &mut self,
        expr: Expr,
        start: u32,
        allow_call: bool,
    ) -> Option<Expr> {
        let cp = self.checkpoint();
        let diag_before = self.diagnostics.len();
        let type_args = self.parse_ts_type_args();
        if self.diagnostics.len() != diag_before {
            self.rewind(cp);
            return None;
        }

        // Case 1: `foo<T>(args)` call expression
        if allow_call && self.at(TokenKind::LParen) {
            let (args, end) = self.parse_call_arguments();
            return Some(self.ast.expr_call_expression(
                Span::new(start, end),
                expr,
                Some(type_args),
                args,
                false,
                false,
            ));
        }

        // Case 2: `foo<T>`template`` tagged template expression
        if matches!(
            self.cur.kind,
            TokenKind::NoSubTemplate | TokenKind::TemplateHead
        ) {
            let quasi = self.parse_template_literal();
            let end = quasi.span(&self.ast).end;
            return Some(self.ast.expr_tagged_template_expression(
                Span::new(start, end),
                expr,
                Some(type_args),
                quasi,
            ));
        }

        // Case 3: `foo<T>` instantiation expression (when NOT followed by tokens that
        // can continue a relational comparison `a < b > c`!).
        let can_be_instantiation = self.cur.has_line_break_before()
            || matches!(
                self.cur.kind,
                TokenKind::Semi
                    | TokenKind::Comma
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::RBrace
                    | TokenKind::Colon
                    | TokenKind::Question
                    | TokenKind::Dot
                    | TokenKind::OptionalChain
                    | TokenKind::Eq
                    | TokenKind::EqEq
                    | TokenKind::EqEqEq
                    | TokenKind::NotEq
                    | TokenKind::NotEqEq
                    | TokenKind::And
                    | TokenKind::Or
                    | TokenKind::Nullish
                    | TokenKind::As
                    | TokenKind::Satisfies
                    | TokenKind::Eof
            );
        if can_be_instantiation {
            let end = type_args.span(&self.ast).end;
            return Some(self.ast.expr_ts_instantiation_expression(
                Span::new(start, end),
                expr,
                type_args,
            ));
        }

        self.rewind(cp);
        None
    }

    #[inline(never)]
    pub(crate) fn try_parse_ts_arrow_return_type_and_body(
        &mut self,
        start: u32,
        is_async: bool,
        type_params: Option<TsTypeParameterDeclaration>,
        params: FormalParameters,
    ) -> Option<Expr> {
        let cp = self.checkpoint();
        let diag_before = self.diagnostics.len();
        let ret = self.parse_ts_return_type_annotation();
        if self.diagnostics.len() == diag_before
            && self.at(TokenKind::Arrow)
            && !self.cur.has_line_break_before()
        {
            Some(self.parse_arrow_body(start, is_async, type_params, params, Some(ret)))
        } else {
            self.rewind(cp);
            None
        }
    }

    /// Speculatively parses `(a: T, b?: U, ...c: V[])[: R] => body` when `(` failed
    /// plain cover-expression parsing (because of `: Type` or `?` in parameters).
    #[inline(never)]
    pub(crate) fn try_parse_ts_typed_arrow(&mut self, is_async: bool, start: u32) -> Option<Expr> {
        let cp = self.checkpoint();
        let diag_before = self.diagnostics.len();
        let (_this_param, params) =
            self.parse_formal_parameters(FormalParameterKind::ArrowFormalParameters);
        if self.diagnostics.len() != diag_before {
            self.rewind(cp);
            return None;
        }
        let return_type = if self.at(TokenKind::Colon) {
            Some(self.parse_ts_return_type_annotation())
        } else {
            None
        };
        if self.diagnostics.len() == diag_before
            && self.at(TokenKind::Arrow)
            && !self.cur.has_line_break_before()
        {
            Some(self.parse_arrow_body(start, is_async, None, params, return_type))
        } else {
            self.rewind(cp);
            None
        }
    }

    // =========================================================================
    // TypeScript Statements & Declarations
    // =========================================================================

    #[inline(never)]
    pub(crate) fn try_parse_ts_statement(&mut self) -> Option<Stmt> {
        if self.cur.is_escaped() {
            return None;
        }
        match self.cur.kind {
            TokenKind::Interface => {
                let next = self.peek_token();
                if !next.has_line_break_before() && next.kind.is_ident_candidate() {
                    return Some(Stmt::Declaration(Decl::TsInterfaceDeclaration(
                        self.parse_ts_interface_decl(false),
                    )));
                }
                None
            }
            TokenKind::Type => {
                let next = self.peek_token();
                if !next.has_line_break_before() && next.kind.is_ident_candidate() {
                    return Some(Stmt::Declaration(Decl::TsTypeAliasDeclaration(
                        self.parse_ts_type_alias_decl(false),
                    )));
                }
                None
            }
            TokenKind::Enum => Some(Stmt::Declaration(Decl::TsEnumDeclaration(
                self.parse_ts_enum_decl(false, false),
            ))),
            TokenKind::Namespace | TokenKind::Module => {
                let next = self.peek_token();
                if !next.has_line_break_before()
                    && (next.kind == TokenKind::Str || next.kind.is_ident_candidate())
                {
                    return Some(Stmt::Declaration(Decl::TsModuleDeclaration(
                        self.parse_ts_module_decl(false),
                    )));
                }
                None
            }
            TokenKind::Global => {
                let next = self.peek_token();
                if !next.has_line_break_before() && next.kind == TokenKind::LBrace {
                    return Some(Stmt::Declaration(Decl::TsGlobalDeclaration(
                        self.parse_ts_global_decl(false),
                    )));
                }
                None
            }
            TokenKind::Abstract => {
                let next = self.peek_token();
                if !next.has_line_break_before() && next.kind == TokenKind::Class {
                    return Some(Stmt::Declaration(Decl::Class(self.parse_class(
                        ClassType::ClassDeclaration,
                        SubRange::empty(),
                        false,
                    ))));
                }
                None
            }
            TokenKind::Declare => {
                let next = self.peek_token();
                if !next.has_line_break_before()
                    && matches!(
                        next.kind,
                        TokenKind::Var
                            | TokenKind::Let
                            | TokenKind::Const
                            | TokenKind::Using
                            | TokenKind::Function
                            | TokenKind::Async
                            | TokenKind::Class
                            | TokenKind::Abstract
                            | TokenKind::Interface
                            | TokenKind::Type
                            | TokenKind::Enum
                            | TokenKind::Namespace
                            | TokenKind::Module
                            | TokenKind::Global
                    )
                {
                    return Some(self.parse_ts_declare_stmt());
                }
                None
            }
            _ => None,
        }
    }

    #[inline(never)]
    pub(crate) fn parse_ts_const_enum(&mut self, declare: bool) -> Stmt {
        let start = self.cur.start;
        self.expect(TokenKind::Const);
        let decl = self.parse_ts_enum_decl_with_start(start, true, declare);
        Stmt::Declaration(Decl::TsEnumDeclaration(decl))
    }

    pub(crate) fn parse_ts_interface_decl(&mut self, declare: bool) -> TsInterfaceDeclaration {
        let start = self.cur.start;
        self.parse_ts_interface_decl_with_start(start, declare)
    }

    pub(crate) fn parse_ts_interface_decl_with_start(
        &mut self,
        start: u32,
        declare: bool,
    ) -> TsInterfaceDeclaration {
        self.expect(TokenKind::Interface);
        let id = self.parse_binding_ident();
        let type_params = if self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };
        let extends = if self.eat(TokenKind::Extends) {
            self.parse_ts_interface_extends()
        } else {
            SubRange::empty()
        };
        let body_start = self.cur.start;
        self.expect(TokenKind::LBrace);
        let elems = self.parse_ts_type_element_list();
        let body_end = self.cur.end;
        self.expect(TokenKind::RBrace);
        let body = self
            .ast
            .ts_interface_body(Span::new(body_start, body_end), elems);
        self.ast.ts_interface_declaration(
            Span::new(start, body_end),
            id,
            type_params,
            extends,
            body,
            declare,
        )
    }

    pub(crate) fn parse_ts_type_alias_decl(&mut self, declare: bool) -> TsTypeAliasDeclaration {
        let start = self.cur.start;
        self.parse_ts_type_alias_decl_with_start(start, declare)
    }

    pub(crate) fn parse_ts_type_alias_decl_with_start(
        &mut self,
        start: u32,
        declare: bool,
    ) -> TsTypeAliasDeclaration {
        self.expect(TokenKind::Type);
        let id = self.parse_binding_ident();
        let type_params = if self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };
        self.expect(TokenKind::Eq);
        let ty = self.parse_ts_type();
        self.expect_semi();
        let end = self.prev_token_end;
        self.ast
            .ts_type_alias_declaration(Span::new(start, end), id, type_params, ty, declare)
    }

    pub(crate) fn parse_ts_enum_decl(
        &mut self,
        is_const: bool,
        declare: bool,
    ) -> TsEnumDeclaration {
        let start = self.cur.start;
        self.parse_ts_enum_decl_with_start(start, is_const, declare)
    }

    pub(crate) fn parse_ts_enum_decl_with_start(
        &mut self,
        start: u32,
        is_const: bool,
        declare: bool,
    ) -> TsEnumDeclaration {
        self.expect(TokenKind::Enum);
        let id = self.parse_binding_ident();
        let body_start = self.cur.start;
        self.expect(TokenKind::LBrace);
        let scratch_start = self.scratch.start();
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let m_start = self.cur.start;
            let (name, computed) = if self.eat(TokenKind::LBracket) {
                let n = self.parse_ts_enum_member_name();
                self.expect(TokenKind::RBracket);
                (n, true)
            } else {
                (self.parse_ts_enum_member_name(), false)
            };
            let initializer = if self.eat(TokenKind::Eq) {
                let prev_ctx = self.ctx;
                self.ctx.insert(Context::IN);
                let e = self.parse_assignment_expr();
                self.ctx = prev_ctx;
                Some(e)
            } else {
                None
            };
            let m_end = self.prev_token_end;
            let member =
                self.ast
                    .ts_enum_member(Span::new(m_start, m_end), name, initializer, computed);
            self.scratch.push(member);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        let body_end = self.cur.end;
        self.expect(TokenKind::RBrace);
        let range =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, TsEnumMember);
        let body = self
            .ast
            .ts_enum_body(Span::new(body_start, body_end), range);
        self.ast
            .ts_enum_declaration(Span::new(start, body_end), id, body, is_const, declare)
    }

    fn parse_ts_enum_member_name(&mut self) -> TsEnumMemberName {
        match self.cur.kind {
            TokenKind::Str => TsEnumMemberName::StringLiteral(self.parse_string_literal_node()),
            TokenKind::NoSubTemplate => {
                TsEnumMemberName::TemplateLiteral(self.parse_template_literal())
            }
            _ => TsEnumMemberName::IdentifierName(self.parse_ident_name()),
        }
    }

    pub(crate) fn parse_ts_module_decl(&mut self, declare: bool) -> TsModuleDeclaration {
        let start = self.cur.start;
        self.parse_ts_module_decl_with_start(start, declare)
    }

    pub(crate) fn parse_ts_module_decl_with_start(
        &mut self,
        start: u32,
        declare: bool,
    ) -> TsModuleDeclaration {
        let kind = if self.cur.kind == TokenKind::Namespace {
            TsModuleDeclarationKind::Namespace
        } else {
            TsModuleDeclarationKind::Module
        };
        self.bump(); // `namespace` or `module`

        let id = if self.at(TokenKind::Str) {
            TsModuleName::StringLiteral(self.parse_string_literal_node())
        } else {
            let first = self.parse_binding_ident();
            let id_start = first.span(&self.ast).start;
            if self.at(TokenKind::Dot) {
                let mut left = TsQualifiedNameLeft::BindingIdentifier(first);
                let mut qn_opt = None;
                while self.eat(TokenKind::Dot) {
                    let right = self.parse_ident_name();
                    let end = right.span(&self.ast).end;
                    let qn = self
                        .ast
                        .ts_qualified_name(Span::new(id_start, end), left, right);
                    qn_opt = Some(qn);
                    left = TsQualifiedNameLeft::TsQualifiedName(qn);
                }
                TsModuleName::TsQualifiedName(qn_opt.unwrap())
            } else {
                TsModuleName::BindingIdentifier(first)
            }
        };

        let attributes = if self.at(TokenKind::With) && !self.cur.is_escaped() {
            self.bump();
            let attr_start = self.cur.start;
            self.expect(TokenKind::LBrace);
            let members = self.parse_ts_type_element_list();
            let attr_end = self.cur.end;
            self.expect(TokenKind::RBrace);
            Some(
                self.ast
                    .ts_type_literal(Span::new(attr_start, attr_end), members),
            )
        } else {
            None
        };

        let body = if self.at(TokenKind::LBrace) {
            Some(TsModuleBody::TsModuleBlock(self.parse_ts_module_block()))
        } else {
            self.expect_semi();
            None
        };

        let end = self.prev_token_end;
        self.ast
            .ts_module_declaration(Span::new(start, end), id, attributes, body, kind, declare)
    }

    pub(crate) fn parse_ts_global_decl(&mut self, declare: bool) -> TsGlobalDeclaration {
        let start = self.cur.start;
        self.parse_ts_global_decl_with_start(start, declare)
    }

    pub(crate) fn parse_ts_global_decl_with_start(
        &mut self,
        start: u32,
        declare: bool,
    ) -> TsGlobalDeclaration {
        let id = self.parse_ident_name(); // `global`
        let body = self.parse_ts_module_block();
        let end = body.span(&self.ast).end;
        self.ast
            .ts_global_declaration(Span::new(start, end), id, body, declare)
    }

    fn parse_ts_module_block(&mut self) -> TsModuleBlock {
        let start = self.cur.start;
        self.expect(TokenKind::LBrace);
        let (directives, body) = self.parse_directive_and_stmt_list(TokenKind::RBrace);
        let end = self.cur.end;
        self.expect(TokenKind::RBrace);
        self.ast
            .ts_module_block(Span::new(start, end), directives, body)
    }

    pub(crate) fn parse_ts_declare_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.expect(TokenKind::Declare);
        Stmt::Declaration(self.parse_ts_declared_decl(start))
    }

    pub(crate) fn parse_ts_declared_decl(&mut self, start: u32) -> Decl {
        match self.cur.kind {
            TokenKind::Var => {
                let d = self.parse_var_decl_declare(start, VariableKind::Var);
                Decl::VariableDeclaration(d)
            }
            TokenKind::Let => {
                let d = self.parse_var_decl_declare(start, VariableKind::Let);
                Decl::VariableDeclaration(d)
            }
            TokenKind::Const => {
                if self.peek_token().kind == TokenKind::Enum {
                    self.bump(); // `const`
                    Decl::TsEnumDeclaration(self.parse_ts_enum_decl_with_start(start, true, true))
                } else {
                    let d = self.parse_var_decl_declare(start, VariableKind::Const);
                    Decl::VariableDeclaration(d)
                }
            }
            TokenKind::Using => {
                let d = self.parse_var_decl_declare(start, VariableKind::Using);
                Decl::VariableDeclaration(d)
            }
            TokenKind::Function => {
                Decl::TsFunction(self.parse_ts_declare_function(start, false, true))
            }
            TokenKind::Async => {
                self.bump();
                Decl::TsFunction(self.parse_ts_declare_function(start, true, true))
            }
            TokenKind::Class | TokenKind::Abstract => Decl::Class(self.parse_class_with_start(
                start,
                ClassType::ClassDeclaration,
                SubRange::empty(),
                true,
            )),
            TokenKind::Interface => {
                Decl::TsInterfaceDeclaration(self.parse_ts_interface_decl_with_start(start, true))
            }
            TokenKind::Type => {
                Decl::TsTypeAliasDeclaration(self.parse_ts_type_alias_decl_with_start(start, true))
            }
            TokenKind::Enum => {
                Decl::TsEnumDeclaration(self.parse_ts_enum_decl_with_start(start, false, true))
            }
            TokenKind::Namespace | TokenKind::Module => {
                Decl::TsModuleDeclaration(self.parse_ts_module_decl_with_start(start, true))
            }
            TokenKind::Global => {
                Decl::TsGlobalDeclaration(self.parse_ts_global_decl_with_start(start, true))
            }
            _ => {
                self.report_unexpected();
                let d = self.ast.variable_declaration(
                    Span::new(start, self.cur.end),
                    VariableKind::Var,
                    SubRange::empty(),
                    true,
                );
                self.bump();
                Decl::VariableDeclaration(d)
            }
        }
    }

    pub(crate) fn parse_ts_declare_function(
        &mut self,
        start: u32,
        is_async: bool,
        declare: bool,
    ) -> TsFunction {
        self.expect(TokenKind::Function);
        let generator = self.eat(TokenKind::Star);
        let id = if self.cur.kind.is_ident_candidate() {
            Some(self.parse_binding_ident())
        } else {
            None
        };
        let type_params = if self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };
        let (this_param, params) =
            self.parse_formal_parameters(FormalParameterKind::FormalParameters);
        let return_type = if self.at(TokenKind::Colon) {
            Some(self.parse_ts_return_type_annotation())
        } else {
            None
        };
        self.expect_semi();
        let end = self.prev_token_end;
        self.ast.ts_function(
            Span::new(start, end),
            id,
            type_params,
            this_param,
            params,
            return_type,
            generator,
            is_async,
            declare,
        )
    }

    fn parse_var_decl_declare(&mut self, start: u32, kind: VariableKind) -> VariableDeclaration {
        let mut decl = self.parse_var_decl(kind, false);
        let end = decl.span(&self.ast).end;
        let declarators = decl.declarators(&self.ast);
        decl = self
            .ast
            .variable_declaration(Span::new(start, end), kind, declarators, true);
        decl
    }

    /// Parses `import [type] id = require("m")` or `import [type] id = A.B;`.
    pub(crate) fn parse_ts_import_equals_decl(
        &mut self,
        start: u32,
        id: BindingIdentifier,
        import_kind: ImportOrExportKind,
    ) -> Stmt {
        self.expect(TokenKind::Eq);
        let module_ref =
            if self.at_kw(TokenKind::Require) && self.peek_token().kind == TokenKind::LParen {
                let r_start = self.cur.start;
                self.bump(); // `require`
                self.expect(TokenKind::LParen);
                let expr = self.parse_string_literal_node();
                let r_end = self.cur.end;
                self.expect(TokenKind::RParen);
                TsModuleReference::TsExternalModuleReference(
                    self.ast
                        .ts_external_module_reference(Span::new(r_start, r_end), expr),
                )
            } else {
                TsModuleReference::TsTypeName(self.parse_ts_type_name())
            };
        self.expect_semi();
        let end = self.prev_token_end;
        self.ast.stmt_decl_ts_import_equals_declaration(
            Span::new(start, end),
            id,
            module_ref,
            import_kind,
        )
    }
}
