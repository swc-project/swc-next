//! JSX element, fragment, attribute, and child parsing.
//!
//! Kept `#[inline(never)]` so pure JS/TS parsing never loads JSX code into L1i.

use swc_next_ecma_ast::*;

use crate::{config::ParserConfig, token::TokenKind};

use super::{Context, ParserImpl};

#[derive(Clone, Copy, Eq, PartialEq)]
enum JsxAfterMode {
    Normal,
    Child,
    Tag,
}

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    #[inline(always)]
    fn bump_jsx_tag(&mut self) -> TokenKind {
        self.prev_token_end = self.cur.end;
        self.lexer.next_jsx_tag_token_into(&mut self.cur)
    }

    #[inline(always)]
    fn bump_jsx_child(&mut self) -> TokenKind {
        self.prev_token_end = self.cur.end;
        self.lexer.next_jsx_child_token_into(&mut self.cur)
    }

    #[inline(always)]
    fn bump_after_jsx(&mut self, mode: JsxAfterMode) {
        match mode {
            JsxAfterMode::Normal => {
                self.bump();
            }
            JsxAfterMode::Child => {
                self.bump_jsx_child();
            }
            JsxAfterMode::Tag => {
                self.bump_jsx_tag();
            }
        }
    }

    /// Entry point from primary expression when `self.is_jsx()` and `cur == <`.
    #[inline(never)]
    pub(crate) fn parse_jsx_element_or_fragment(&mut self) -> Expr {
        match self.parse_jsx_node(JsxAfterMode::Normal) {
            JsxNode::Element(el) => Expr::JsxElement(el),
            JsxNode::Fragment(fr) => Expr::JsxFragment(fr),
        }
    }

    fn parse_jsx_node(&mut self, after: JsxAfterMode) -> JsxNode {
        let start = self.cur.start;
        // Currently at `<`. Advance in JSX tag mode!
        self.bump_jsx_tag();

        // Fragment `<>...</>`
        if self.cur.kind == TokenKind::Gt {
            let open_end = self.cur.end;
            let opening = self.ast.jsx_opening_fragment(Span::new(start, open_end));
            self.bump_jsx_child();
            let (children, closing_frag) = self.parse_jsx_children_until_fragment_close(after);
            let end = closing_frag.span(&self.ast).end;
            return JsxNode::Fragment(self.ast.jsx_fragment(
                Span::new(start, end),
                opening,
                children,
                closing_frag,
            ));
        }

        // Opening element `<Name<T> attr={v} ...>` or `<Name />`
        let name = self.parse_jsx_element_name();

        // Optional TypeScript generic type arguments `<Comp<Foo> />`
        let type_args = if self.is_ts() && self.cur.kind == TokenKind::Lt {
            self.try_parse_jsx_type_arguments()
        } else {
            None
        };

        let attr_start = self.scratch.start();
        while !matches!(
            self.cur.kind,
            TokenKind::Gt | TokenKind::Slash | TokenKind::Eof
        ) {
            let attr = self.parse_jsx_attribute_item();
            self.scratch.push(attr);
        }
        let attributes =
            crate::parser::finish_scratch!(self.scratch, attr_start, self.ast, JsxAttributeItem);

        let self_closing = if self.cur.kind == TokenKind::Slash {
            self.bump_jsx_tag();
            true
        } else {
            false
        };

        let open_end = self.cur.end;
        if self.cur.kind != TokenKind::Gt {
            self.report_expected(TokenKind::Gt);
        }
        let opening = self.ast.jsx_opening_element(
            Span::new(start, open_end),
            name,
            type_args,
            attributes,
            self_closing,
        );

        if self_closing {
            self.bump_after_jsx(after);
            return JsxNode::Element(self.ast.jsx_element(
                Span::new(start, open_end),
                opening,
                SubRange::empty(),
                None,
            ));
        }

        // Advance into children mode after `>`
        self.bump_jsx_child();
        let (children, closing) = self.parse_jsx_children_until_element_close(after);
        let end = closing.map_or(open_end, |c| c.span(&self.ast).end);
        JsxNode::Element(
            self.ast
                .jsx_element(Span::new(start, end), opening, children, closing),
        )
    }

    fn parse_jsx_element_name(&mut self) -> JsxElementName {
        let tok = self.cur;
        let first_name = self.source_utf8(tok.start, tok.end);
        let first_span = tok.span();
        // Fast path for `<div>` and `</div>`: immediately followed by `>` (no whitespace) —
        // synthesizes `TokenKind::Gt` in 3 instructions without calling `next_jsx_tag_token`!
        if !C::COLLECT_TOKENS && self.lexer.peek_immediate_byte() == b'>' {
            let gt_start = self.lexer.cursor();
            self.lexer.skip_bytes_unchecked(1);
            self.prev_token_end = tok.end;
            self.cur = crate::token::Token::new(TokenKind::Gt, gt_start, gt_start + 1, 0);
            return self
                .ast
                .jsx_element_name_jsx_identifier(first_span, first_name);
        }
        self.bump_jsx_tag();

        // Namespaced name `svg:path`
        if self.cur.kind == TokenKind::Colon {
            self.bump_jsx_tag();
            let local_tok = self.cur;
            let local_name = self.source_utf8(local_tok.start, local_tok.end);
            let ns = self.ast.jsx_identifier(first_span, first_name);
            let local = self.ast.jsx_identifier(local_tok.span(), local_name);
            self.bump_jsx_tag();
            return self.ast.jsx_element_name_jsx_namespaced_name(
                Span::new(first_span.start, local_tok.end),
                ns,
                local,
            );
        }

        // Member expression `Foo.Bar.Baz`
        if self.cur.kind == TokenKind::Dot {
            let mut obj = self
                .ast
                .jsx_member_expression_object_jsx_identifier(first_span, first_name);
            let mut last_member = None;
            while self.cur.kind == TokenKind::Dot {
                self.bump_jsx_tag();
                let prop_tok = self.cur;
                let prop_name = self.source_utf8(prop_tok.start, prop_tok.end);
                let prop = self.ast.jsx_identifier(prop_tok.span(), prop_name);
                self.bump_jsx_tag();
                let span = Span::new(first_span.start, prop_tok.end);
                let mem = self.ast.jsx_member_expression(span, obj, prop);
                last_member = Some(mem);
                obj = JsxMemberExpressionObject::JsxMemberExpression(mem);
            }
            return JsxElementName::JsxMemberExpression(last_member.unwrap());
        }

        self.ast
            .jsx_element_name_jsx_identifier(first_span, first_name)
    }

    #[inline(never)]
    fn parse_jsx_attribute_item(&mut self) -> JsxAttributeItem {
        let start = self.cur.start;
        // Spread attribute `{...expr}`
        if self.cur.kind == TokenKind::LBrace {
            self.bump(); // enter JS expr mode
            self.expect(TokenKind::Spread);
            let prev_ctx = self.ctx;
            self.ctx.insert(Context::IN);
            let arg = self.parse_assignment_expr();
            self.ctx = prev_ctx;
            let end = self.cur.end;
            if self.cur.kind != TokenKind::RBrace {
                self.report_expected(TokenKind::RBrace);
            }
            self.bump_jsx_tag();
            return self
                .ast
                .jsx_attribute_item_jsx_spread_attribute(Span::new(start, end), arg);
        }

        // Named attribute `foo`, `foo="bar"`, `foo={expr}`, `foo=<Bar />`, `xml:lang="en"`
        let name_tok = self.cur;
        let name_str = self.source_utf8(name_tok.start, name_tok.end);
        let nb = self.lexer.peek_immediate_byte();

        // Ultra-fast direct byte fusion for `foo={expr}` and `foo="bar"` (95%+ of JSX attrs!):
        // skips TWO `next_jsx_tag_token` calls (`=` AND `{`/string)!
        if nb == b'=' {
            let attr_name = self
                .ast
                .jsx_attribute_name_jsx_identifier(name_tok.span(), name_str);
            self.lexer.skip_bytes_unchecked(1); // skip `=`
            let vb = self.lexer.peek_immediate_byte();
            if vb == b'{' {
                let c_start = self.lexer.cursor();
                self.lexer.skip_bytes_unchecked(1); // skip `{`
                self.prev_token_end = c_start + 1;
                self.lexer.advance_into(&mut self.cur);
                let expr = if self.cur.kind == TokenKind::RBrace {
                    self.ast
                        .jsx_expression_jsx_empty_expression(Span::new(c_start + 1, self.cur.start))
                } else {
                    let prev_ctx = self.ctx;
                    self.ctx.insert(Context::IN);
                    let e = self.parse_expr();
                    self.ctx = prev_ctx;
                    JsxExpression::Expr(e)
                };
                let c_end = self.cur.end;
                if self.cur.kind != TokenKind::RBrace {
                    self.report_expected(TokenKind::RBrace);
                }
                self.bump_jsx_tag();
                let v = self
                    .ast
                    .jsx_attribute_value_jsx_expression_container(Span::new(c_start, c_end), expr);
                return self.ast.jsx_attribute_item_jsx_attribute(
                    Span::new(start, c_end),
                    attr_name,
                    Some(v),
                );
            }
            if vb == b'"' || vb == b'\'' {
                self.bump_jsx_tag(); // scan string token
                if self.cur.kind == TokenKind::Str {
                    let s_tok = self.cur;
                    let raw = self.source_utf8(s_tok.start, s_tok.end);
                    let inner_start = (s_tok.start + 1).min(s_tok.end);
                    let inner_end = s_tok.end.saturating_sub(1).max(inner_start);
                    let val = self.source_wtf8(inner_start, inner_end);
                    self.bump_jsx_tag();
                    let v = self
                        .ast
                        .jsx_attribute_value_string_literal(s_tok.span(), val, raw);
                    return self.ast.jsx_attribute_item_jsx_attribute(
                        Span::new(start, s_tok.end),
                        attr_name,
                        Some(v),
                    );
                }
                // Fall through if unterminated/invalid
                self.report_unexpected();
                return self.ast.jsx_attribute_item_jsx_attribute(
                    Span::new(start, name_tok.end),
                    attr_name,
                    None,
                );
            }
            // Rare `foo=<Bar />` or `foo= "bar"`
            self.bump_jsx_tag();
            let (value, end) = match self.cur.kind {
                TokenKind::Str => {
                    let s_tok = self.cur;
                    let raw = self.source_utf8(s_tok.start, s_tok.end);
                    let inner_start = (s_tok.start + 1).min(s_tok.end);
                    let inner_end = s_tok.end.saturating_sub(1).max(inner_start);
                    let val = self.source_wtf8(inner_start, inner_end);
                    self.bump_jsx_tag();
                    let v = self
                        .ast
                        .jsx_attribute_value_string_literal(s_tok.span(), val, raw);
                    (Some(v), s_tok.end)
                }
                TokenKind::LBrace => {
                    let c_start = self.cur.start;
                    self.bump();
                    let expr = if self.cur.kind == TokenKind::RBrace {
                        self.ast.jsx_expression_jsx_empty_expression(Span::new(
                            c_start + 1,
                            self.cur.start,
                        ))
                    } else {
                        let prev_ctx = self.ctx;
                        self.ctx.insert(Context::IN);
                        let e = self.parse_expr();
                        self.ctx = prev_ctx;
                        JsxExpression::Expr(e)
                    };
                    let c_end = self.cur.end;
                    if self.cur.kind != TokenKind::RBrace {
                        self.report_expected(TokenKind::RBrace);
                    }
                    self.bump_jsx_tag();
                    let v = self.ast.jsx_attribute_value_jsx_expression_container(
                        Span::new(c_start, c_end),
                        expr,
                    );
                    (Some(v), c_end)
                }
                TokenKind::Lt => match self.parse_jsx_node(JsxAfterMode::Tag) {
                    JsxNode::Element(el) => {
                        let e = el.span(&self.ast).end;
                        (Some(JsxAttributeValue::JsxElement(el)), e)
                    }
                    JsxNode::Fragment(fr) => {
                        let e = fr.span(&self.ast).end;
                        (Some(JsxAttributeValue::JsxFragment(fr)), e)
                    }
                },
                _ => {
                    self.report_unexpected();
                    (None, name_tok.end)
                }
            };
            return self.ast.jsx_attribute_item_jsx_attribute(
                Span::new(start, end),
                attr_name,
                value,
            );
        }

        self.bump_jsx_tag();

        let (attr_name, name_end) = if self.cur.kind == TokenKind::Colon {
            self.bump_jsx_tag();
            let local_tok = self.cur;
            let local_str = self.source_utf8(local_tok.start, local_tok.end);
            let ns = self.ast.jsx_identifier(name_tok.span(), name_str);
            let local = self.ast.jsx_identifier(local_tok.span(), local_str);
            self.bump_jsx_tag();
            (
                self.ast.jsx_attribute_name_jsx_namespaced_name(
                    Span::new(start, local_tok.end),
                    ns,
                    local,
                ),
                local_tok.end,
            )
        } else {
            (
                self.ast
                    .jsx_attribute_name_jsx_identifier(name_tok.span(), name_str),
                name_tok.end,
            )
        };

        let (value, end) = if self.cur.kind == TokenKind::Eq {
            self.bump_jsx_tag();
            match self.cur.kind {
                TokenKind::Str => {
                    let s_tok = self.cur;
                    let raw = self.source_utf8(s_tok.start, s_tok.end);
                    let inner_start = (s_tok.start + 1).min(s_tok.end);
                    let inner_end = s_tok.end.saturating_sub(1).max(inner_start);
                    let val = self.source_wtf8(inner_start, inner_end);
                    self.bump_jsx_tag();
                    let v = self
                        .ast
                        .jsx_attribute_value_string_literal(s_tok.span(), val, raw);
                    (Some(v), s_tok.end)
                }
                TokenKind::LBrace => {
                    let c_start = self.cur.start;
                    self.bump(); // enter JS expr mode
                    let expr = if self.cur.kind == TokenKind::RBrace {
                        self.ast.jsx_expression_jsx_empty_expression(Span::new(
                            c_start + 1,
                            self.cur.start,
                        ))
                    } else {
                        let prev_ctx = self.ctx;
                        self.ctx.insert(Context::IN);
                        let e = self.parse_expr();
                        self.ctx = prev_ctx;
                        JsxExpression::Expr(e)
                    };
                    let c_end = self.cur.end;
                    if self.cur.kind != TokenKind::RBrace {
                        self.report_expected(TokenKind::RBrace);
                    }
                    self.bump_jsx_tag();
                    let v = self.ast.jsx_attribute_value_jsx_expression_container(
                        Span::new(c_start, c_end),
                        expr,
                    );
                    (Some(v), c_end)
                }
                TokenKind::Lt => match self.parse_jsx_node(JsxAfterMode::Tag) {
                    JsxNode::Element(el) => {
                        let e = el.span(&self.ast).end;
                        (Some(JsxAttributeValue::JsxElement(el)), e)
                    }
                    JsxNode::Fragment(fr) => {
                        let e = fr.span(&self.ast).end;
                        (Some(JsxAttributeValue::JsxFragment(fr)), e)
                    }
                },
                _ => {
                    self.report_unexpected();
                    (None, name_end)
                }
            }
        } else {
            (None, name_end)
        };

        self.ast
            .jsx_attribute_item_jsx_attribute(Span::new(start, end), attr_name, value)
    }

    #[inline(never)]
    fn parse_jsx_children_until_fragment_close(
        &mut self,
        after: JsxAfterMode,
    ) -> (SubRange<JsxChild>, JsxClosingFragment) {
        let scratch_start = self.scratch.start();
        loop {
            match self.cur.kind {
                TokenKind::Eof => {
                    let pos = self.cur.start;
                    self.error(Span::new(pos, pos), "Unterminated JSX fragment");
                    let closing = self.ast.jsx_closing_fragment(Span::new(pos, pos));
                    let children = crate::parser::finish_scratch!(
                        self.scratch,
                        scratch_start,
                        self.ast,
                        JsxChild
                    );
                    return (children, closing);
                }
                TokenKind::JsxText => {
                    let tok = self.cur;
                    let text = self.source_utf8(tok.start, tok.end);
                    let child = self.ast.jsx_child_jsx_text(tok.span(), text);
                    self.scratch.push(child);
                    self.bump_jsx_child();
                }
                TokenKind::LBrace => {
                    let child = self.parse_jsx_child_expr();
                    self.scratch.push(child);
                }
                TokenKind::Lt => {
                    let lt_start = self.cur.start;
                    if self.lexer_next_non_ws_is_slash() {
                        if self.lexer.peek_immediate_byte() == b'/' {
                            self.lexer.skip_bytes_unchecked(1);
                            self.bump_jsx_tag(); // now at `>`
                        } else {
                            self.bump_jsx_tag(); // consume `<`, now at `/`
                            self.bump_jsx_tag(); // consume `/`, now at `>`
                        }
                        let end = self.cur.end;
                        if self.cur.kind != TokenKind::Gt {
                            self.report_expected(TokenKind::Gt);
                        }
                        self.bump_after_jsx(after);
                        let closing = self.ast.jsx_closing_fragment(Span::new(lt_start, end));
                        let children = crate::parser::finish_scratch!(
                            self.scratch,
                            scratch_start,
                            self.ast,
                            JsxChild
                        );
                        return (children, closing);
                    }
                    match self.parse_jsx_node(JsxAfterMode::Child) {
                        JsxNode::Element(el) => self.scratch.push(JsxChild::JsxElement(el)),
                        JsxNode::Fragment(fr) => self.scratch.push(JsxChild::JsxFragment(fr)),
                    }
                }
                _ => {
                    self.report_unexpected();
                    self.bump_jsx_child();
                }
            }
        }
    }

    fn parse_jsx_children_until_element_close(
        &mut self,
        after: JsxAfterMode,
    ) -> (SubRange<JsxChild>, Option<JsxClosingElement>) {
        let scratch_start = self.scratch.start();
        loop {
            match self.cur.kind {
                TokenKind::Eof => {
                    self.error(self.cur.span(), "Unterminated JSX element");
                    let children = crate::parser::finish_scratch!(
                        self.scratch,
                        scratch_start,
                        self.ast,
                        JsxChild
                    );
                    return (children, None);
                }
                TokenKind::JsxText => {
                    let tok = self.cur;
                    let text = self.source_utf8(tok.start, tok.end);
                    let child = self.ast.jsx_child_jsx_text(tok.span(), text);
                    self.scratch.push(child);
                    self.bump_jsx_child();
                }
                TokenKind::LBrace => {
                    let child = self.parse_jsx_child_expr();
                    self.scratch.push(child);
                }
                TokenKind::Lt => {
                    let lt_start = self.cur.start;
                    if self.lexer_next_non_ws_is_slash() {
                        if self.lexer.peek_immediate_byte() == b'/' {
                            self.lexer.skip_bytes_unchecked(1);
                            self.bump_jsx_tag(); // now at closing tag name
                        } else {
                            self.bump_jsx_tag(); // consume `<`, now at `/`
                            self.bump_jsx_tag(); // consume `/`, now at closing tag name
                        }
                        let close_name = self.parse_jsx_element_name();
                        let end = self.cur.end;
                        if self.cur.kind != TokenKind::Gt {
                            self.report_expected(TokenKind::Gt);
                        }
                        self.bump_after_jsx(after);
                        let closing = self
                            .ast
                            .jsx_closing_element(Span::new(lt_start, end), close_name);
                        let children = crate::parser::finish_scratch!(
                            self.scratch,
                            scratch_start,
                            self.ast,
                            JsxChild
                        );
                        return (children, Some(closing));
                    }
                    match self.parse_jsx_node(JsxAfterMode::Child) {
                        JsxNode::Element(el) => self.scratch.push(JsxChild::JsxElement(el)),
                        JsxNode::Fragment(fr) => self.scratch.push(JsxChild::JsxFragment(fr)),
                    }
                }
                _ => {
                    self.report_unexpected();
                    self.bump_jsx_child();
                }
            }
        }
    }

    #[inline(never)]
    fn parse_jsx_child_expr(&mut self) -> JsxChild {
        let start = self.cur.start;
        self.bump(); // consume `{` in normal JS expression mode!

        if self.cur.kind == TokenKind::RBrace {
            let end = self.cur.end;
            let empty = self
                .ast
                .jsx_expression_jsx_empty_expression(Span::new(start + 1, self.cur.start));
            self.bump_jsx_child();
            return self
                .ast
                .jsx_child_jsx_expression_container(Span::new(start, end), empty);
        }

        if self.cur.kind == TokenKind::Spread {
            self.bump();
            let prev_ctx = self.ctx;
            self.ctx.insert(Context::IN);
            let expr = self.parse_expr();
            self.ctx = prev_ctx;
            let end = self.cur.end;
            if self.cur.kind != TokenKind::RBrace {
                self.report_expected(TokenKind::RBrace);
            }
            self.bump_jsx_child();
            return self
                .ast
                .jsx_child_jsx_spread_child(Span::new(start, end), expr);
        }

        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let expr = self.parse_expr();
        self.ctx = prev_ctx;
        let end = self.cur.end;
        if self.cur.kind != TokenKind::RBrace {
            self.report_expected(TokenKind::RBrace);
        }
        self.bump_jsx_child();
        self.ast
            .jsx_child_jsx_expression_container(Span::new(start, end), JsxExpression::Expr(expr))
    }

    /// Checks whether the next token in JSX tag mode after `<` is `/` (closing tag).
    /// Zero-checkpoint fast path for 99.99% of tags (`<Div>`, `<div>`, `<>`, `</Div>`).
    #[inline(always)]
    fn lexer_next_non_ws_is_slash(&mut self) -> bool {
        let src = self.source.as_bytes();
        let pos = self.lexer.cursor() as usize;
        if pos < src.len() {
            let b = unsafe { *src.as_ptr().add(pos) };
            if b == b'/' {
                return true;
            }
            if b > b' ' && b < 0x80 {
                return false;
            }
        }
        let cp = self.lexer.checkpoint();
        let next = self.lexer.next_jsx_tag_token();
        self.lexer.restore(cp);
        next.kind == TokenKind::Slash
    }

    /// Parses optional `<T, U>` type arguments on a JSX opening element `<Comp<T> />`.
    fn try_parse_jsx_type_arguments(&mut self) -> Option<TsTypeParameterInstantiation> {
        let cp = self.checkpoint();
        let type_args = self.parse_ts_type_arguments_in_jsx();
        if let Some(args) = type_args {
            Some(args)
        } else {
            self.rewind(cp);
            None
        }
    }
}

enum JsxNode {
    Element(JsxElement),
    Fragment(JsxFragment),
}
