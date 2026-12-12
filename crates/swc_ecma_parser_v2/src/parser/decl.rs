//! Declarations: variables, functions, classes, decorators, imports, and exports.

use swc_next_ecma_ast::*;

use crate::{config::ParserConfig, token::TokenKind};

use super::{Context, ParserImpl};

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    #[inline(never)]
    pub(crate) fn parse_var_decl(
        &mut self,
        kind: VariableKind,
        in_for: bool,
    ) -> VariableDeclaration {
        let start = self.cur.start;

        if !self.is_ts()
            && let Some((id_s, id_e, next_b)) = self.lexer.try_scan_raw_ident()
        {
            let name = self.source_utf8(id_s, id_e);
            let id = self
                .ast
                .binding_pattern_binding_identifier(Span::new(id_s, id_e), name);

            let src = self.source.as_bytes();
            let mut p = id_e as usize;
            if next_b == b' ' {
                p += 1;
            }
            let init = if p < src.len()
                && unsafe { *src.as_ptr().add(p) } == b'='
                && (p + 1 >= src.len()
                    || !matches!(unsafe { *src.as_ptr().add(p + 1) }, b'=' | b'>'))
            {
                let eq_end = (p + 1) as u32;
                self.lexer.cursor = eq_end;
                self.prev_token_end = eq_end;
                self.lexer.advance_into(&mut self.cur);
                Some(self.parse_assignment_expr())
            } else if !in_for && next_b == b';' {
                let semi_end = id_e + 1;
                let decl =
                    self.ast
                        .variable_declarator(Span::new(id_s, id_e), id, None, None, false);
                self.lexer.cursor = semi_end;
                self.prev_token_end = semi_end;
                self.lexer.advance_after_semi_into(&mut self.cur);
                let declarators = self.add_var_decl_range(&[decl.node_id()]);
                return self.ast.variable_declaration(
                    Span::new(start, semi_end),
                    kind,
                    declarators,
                    false,
                );
            } else {
                self.prev_token_end = id_e;
                self.lexer.advance_into(&mut self.cur);
                if self.eat(TokenKind::Eq) {
                    Some(self.parse_assignment_expr())
                } else {
                    None
                }
            };

            let d_end = if init.is_some() {
                self.prev_token_end
            } else {
                id_e
            };
            let first_decl =
                self.ast
                    .variable_declarator(Span::new(id_s, d_end), id, None, init, false);

            if !self.eat(TokenKind::Comma) {
                if !in_for {
                    self.expect_semi();
                }
                let declarators = self.add_var_decl_range(&[first_decl.node_id()]);
                return self.ast.variable_declaration(
                    Span::new(start, self.prev_token_end),
                    kind,
                    declarators,
                    false,
                );
            }

            return self.parse_var_decl_tail(start, kind, in_for, first_decl);
        }

        self.parse_var_decl_slow(start, kind, in_for)
    }

    #[cold]
    #[inline(never)]
    fn parse_var_decl_tail(
        &mut self,
        start: u32,
        kind: VariableKind,
        in_for: bool,
        first_decl: VariableDeclarator,
    ) -> VariableDeclaration {
        let scratch_start = self.scratch.start();
        self.scratch.push(first_decl);
        loop {
            let d_start = self.cur.start;
            let id = self.parse_binding_pattern();
            let init = if self.eat(TokenKind::Eq) {
                Some(self.parse_assignment_expr())
            } else {
                None
            };
            let d_end = self.prev_token_end;
            let decl =
                self.ast
                    .variable_declarator(Span::new(d_start, d_end), id, None, init, false);
            self.scratch.push(decl);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        if !in_for {
            self.expect_semi();
        }
        let end = self.prev_token_end;
        let declarators = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            VariableDeclarator
        );
        self.ast
            .variable_declaration(Span::new(start, end), kind, declarators, false)
    }

    #[inline(never)]
    fn parse_var_decl_slow(
        &mut self,
        start: u32,
        kind: VariableKind,
        in_for: bool,
    ) -> VariableDeclaration {
        self.bump(); // keyword (`var`, `let`, `const`, `using`)
        let scratch_start = self.scratch.start();

        loop {
            let d_start = self.cur.start;
            let id = self.parse_binding_pattern();
            let definite = self.is_ts() && self.eat(TokenKind::Bang);
            let type_ann = if self.is_ts() && self.at(TokenKind::Colon) {
                Some(self.parse_ts_type_annotation())
            } else {
                None
            };
            let init = if self.eat(TokenKind::Eq) {
                Some(self.parse_assignment_expr())
            } else {
                None
            };
            let d_end = self.prev_token_end;
            let decl = self.ast.variable_declarator(
                Span::new(d_start, d_end),
                id,
                type_ann,
                init,
                definite,
            );
            self.scratch.push(decl);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }

        if !in_for {
            self.expect_semi();
        }
        let end = self.prev_token_end;
        let declarators = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            VariableDeclarator
        );
        self.ast
            .variable_declaration(Span::new(start, end), kind, declarators, false)
    }

    #[inline(never)]
    pub(crate) fn parse_function(
        &mut self,
        func_type: FunctionType,
        is_async: bool,
        is_default_export: bool,
    ) -> Function {
        let start = if is_async {
            self.prev_token_end.saturating_sub(5)
        } else {
            self.cur.start
        };

        // Fast JS path: bypass `advance_into` + `KEYWORD_TABLE` for name, `(`, simple params, `)`, `{`!
        if !self.is_ts() && self.cur.kind == TokenKind::Function {
            let immediate = self.lexer.peek_immediate_byte();
            if immediate == b'(' {
                // Anonymous `function(a, b) { ... }`
                if func_type == FunctionType::FunctionDeclaration && !is_default_export {
                    self.error(
                        Span::new(self.lexer.cursor(), self.lexer.cursor() + 1),
                        "Function declaration requires a name",
                    );
                }
                let p_start = self.lexer.cursor();
                self.lexer.skip_bytes_unchecked(1);
                return self.finish_function_fast_after_lparen(
                    start, func_type, None, p_start, false, is_async,
                );
            }
            if immediate == b' ' {
                let save_cursor = self.lexer.cursor();
                if let Some((ns, ne, nb)) = self.lexer.try_scan_raw_ident() {
                    if nb == b'(' {
                        let name = self.source_utf8(ns, ne);
                        let id = Some(self.ast.binding_identifier(Span::new(ns, ne), name));
                        self.lexer.skip_bytes_unchecked(1); // consume `(`
                        return self.finish_function_fast_after_lparen(
                            start, func_type, id, ne, false, is_async,
                        );
                    }
                    // Restore cursor if followed by whitespace/comment/newline before `(`
                    self.lexer.cursor = save_cursor;
                } else {
                    self.lexer.cursor = save_cursor;
                }
            }
        }

        self.expect(TokenKind::Function);
        let generator = self.eat(TokenKind::Star);

        let id = if self.cur.kind.is_ident_candidate() {
            Some(self.parse_binding_ident())
        } else {
            if func_type == FunctionType::FunctionDeclaration && !is_default_export {
                self.error(self.cur.span(), "Function declaration requires a name");
            }
            None
        };

        let type_params = if self.is_ts() && self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };

        let prev_ctx = self.ctx;
        let mut fn_ctx = prev_ctx;
        fn_ctx.set(Context::YIELD, generator);
        fn_ctx.set(Context::AWAIT, is_async);
        fn_ctx.insert(Context::RETURN | Context::IN | Context::ALLOW_NEW_TGT);
        self.ctx = fn_ctx;

        let (this_param, params) =
            self.parse_formal_parameters(FormalParameterKind::FormalParameters);
        let return_type = if self.is_ts() && self.at(TokenKind::Colon) {
            Some(self.parse_ts_return_type_annotation())
        } else {
            None
        };
        let body = self.parse_function_body();
        self.ctx = prev_ctx;

        let end = self.prev_token_end;
        self.ast.function(
            Span::new(start, end),
            func_type,
            id,
            type_params,
            this_param,
            params,
            return_type,
            body,
            generator,
            is_async,
        )
    }

    /// Direct byte-level JS function parameter + body fast path after `(` was consumed!
    #[inline(never)]
    fn finish_function_fast_after_lparen(
        &mut self,
        start: u32,
        func_type: FunctionType,
        id: Option<BindingIdentifier>,
        p_start: u32,
        generator: bool,
        is_async: bool,
    ) -> Function {
        let prev_ctx = self.ctx;
        let mut fn_ctx = prev_ctx;
        fn_ctx.set(Context::YIELD, generator);
        fn_ctx.set(Context::AWAIT, is_async);
        fn_ctx.insert(Context::RETURN | Context::IN | Context::ALLOW_NEW_TGT);
        self.ctx = fn_ctx;

        let params = self.parse_formal_parameters_js_after_lparen(
            p_start,
            FormalParameterKind::FormalParameters,
        );

        // Fast-consume ` {` directly on bytes without `advance_into` for `{`!
        let body = if let Some(lb_end) = self.lexer.try_eat_expected_byte(b'{') {
            let b_start = lb_end - 1;
            self.prev_token_end = lb_end;
            self.lexer.advance_after_semi_into(&mut self.cur);
            let prev_strict = self.ctx.contains(Context::STRICT);
            let (directives, stmts) = self.parse_directive_and_stmt_list(TokenKind::RBrace);
            let b_end = self.cur.end;
            if self.cur.kind == TokenKind::RBrace {
                self.bump_after_semi();
            } else {
                self.report_expected(TokenKind::RBrace);
            }
            self.ctx.set(Context::STRICT, prev_strict);
            self.ast
                .function_body(Span::new(b_start, b_end), directives, stmts)
        } else {
            self.lexer.advance_into(&mut self.cur);
            self.parse_function_body()
        };

        self.ctx = prev_ctx;
        let end = self.prev_token_end;
        self.ast.function(
            Span::new(start, end),
            func_type,
            id,
            None,
            None,
            params,
            None,
            body,
            generator,
            is_async,
        )
    }

    #[inline(never)]
    fn parse_formal_parameters_js_after_lparen(
        &mut self,
        p_start: u32,
        kind: FormalParameterKind,
    ) -> FormalParameters {
        use core::mem::MaybeUninit;
        if self.lexer.peek_immediate_byte() == b')' {
            let p_end = self.lexer.cursor() + 1;
            self.lexer.skip_bytes_unchecked(1);
            self.prev_token_end = p_end;
            return self.ast.formal_parameters(
                Span::new(p_start, p_end),
                SubRange::empty(),
                None,
                kind,
            );
        }

        let mut stack: [MaybeUninit<NodeId>; 8] = [const { MaybeUninit::uninit() }; 8];
        let mut len = 0usize;
        let mut spilled = false;
        let mut scratch_start = 0usize;

        loop {
            let save = self.lexer.cursor();
            if let Some((ps, pe, nb)) = self.lexer.try_scan_raw_ident()
                && (nb == b',' || nb == b')')
            {
                let name = self.source_utf8(ps, pe);
                let fp = self
                    .ast
                    .formal_parameter_pattern_binding_identifier(Span::new(ps, pe), name);
                let param = self.ast.formal_parameter_item_formal_parameter(
                    Span::new(ps, pe),
                    SubRange::empty(),
                    fp,
                    None,
                    None,
                    false,
                );
                let pid = param.node_id();
                if !spilled {
                    if len < 8 {
                        stack[len].write(pid);
                        len += 1;
                    } else {
                        let init_arr = unsafe { &*stack.as_ptr().cast::<[NodeId; 8]>() };
                        scratch_start = self.scratch.spill_stack8(init_arr, pid);
                        spilled = true;
                    }
                } else {
                    self.scratch.items.push(pid);
                }
                self.lexer.skip_bytes_unchecked(1);
                if nb == b')' {
                    let p_end = pe + 1;
                    self.prev_token_end = p_end;
                    let items = if !spilled {
                        let slice = unsafe {
                            core::slice::from_raw_parts(stack.as_ptr().cast::<NodeId>(), len)
                        };
                        self.add_param_range(slice)
                    } else {
                        crate::parser::finish_scratch!(
                            self.scratch,
                            scratch_start,
                            self.ast,
                            FormalParameterItem
                        )
                    };
                    return self.ast.formal_parameters(
                        Span::new(p_start, p_end),
                        items,
                        None,
                        kind,
                    );
                }
                continue;
            }

            let slice =
                unsafe { core::slice::from_raw_parts(stack.as_ptr().cast::<NodeId>(), len) };
            return self.parse_formal_parameters_js_fallback(
                p_start,
                kind,
                save,
                spilled,
                scratch_start,
                slice,
            );
        }
    }

    #[cold]
    #[inline(never)]
    fn parse_formal_parameters_js_fallback(
        &mut self,
        p_start: u32,
        kind: FormalParameterKind,
        save: u32,
        spilled: bool,
        mut scratch_start: usize,
        prefix: &[NodeId],
    ) -> FormalParameters {
        self.lexer.cursor = save;
        self.lexer.advance_into(&mut self.cur);
        if !spilled {
            scratch_start = self.scratch.start();
            self.scratch.items.extend_from_slice(prefix);
        }
        let mut rest = None;
        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            if self.at(TokenKind::Spread) {
                let r_start = self.cur.start;
                self.bump();
                let pat = self.parse_binding_pattern();
                let (fp, _) = self.split_formal_param_pattern(pat);
                let r_end = self.prev_token_end;
                rest = Some(self.ast.formal_parameter_rest(
                    Span::new(r_start, r_end),
                    SubRange::empty(),
                    fp,
                    None,
                ));
                self.eat(TokenKind::Comma);
                break;
            }
            let param_start = self.cur.start;
            let pat = self.parse_binding_pattern();
            let (fp, _) = self.split_formal_param_pattern(pat);
            let init = if self.eat(TokenKind::Eq) {
                Some(self.parse_assignment_expr())
            } else {
                None
            };
            let param_end = self.prev_token_end;
            let param = self.ast.formal_parameter_item_formal_parameter(
                Span::new(param_start, param_end),
                SubRange::empty(),
                fp,
                None,
                init,
                false,
            );
            self.scratch.push(param);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        let p_end = self.cur.end;
        if self.cur.kind == TokenKind::RParen {
            self.prev_token_end = p_end;
        } else {
            self.report_expected(TokenKind::RParen);
        }
        let items = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            FormalParameterItem
        );
        self.ast
            .formal_parameters(Span::new(p_start, p_end), items, rest, kind)
    }

    /// Parses a function declaration or TypeScript body-less function overload (`Decl::TsFunction`).
    #[inline(never)]
    pub(crate) fn parse_function_decl_or_ts_overload(
        &mut self,
        start: u32,
        is_async: bool,
        is_default_export: bool,
    ) -> Decl {
        self.expect(TokenKind::Function);
        let generator = self.eat(TokenKind::Star);
        let id = if self.cur.kind.is_ident_candidate() {
            Some(self.parse_binding_ident())
        } else {
            if !is_default_export {
                self.error(self.cur.span(), "Function declaration requires a name");
            }
            None
        };
        let type_params = if self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };

        let prev_ctx = self.ctx;
        let mut fn_ctx = prev_ctx;
        fn_ctx.set(Context::YIELD, generator);
        fn_ctx.set(Context::AWAIT, is_async);
        fn_ctx.insert(Context::RETURN | Context::IN | Context::ALLOW_NEW_TGT);
        self.ctx = fn_ctx;

        let (this_param, params) =
            self.parse_formal_parameters(FormalParameterKind::FormalParameters);
        let return_type = if self.at(TokenKind::Colon) {
            Some(self.parse_ts_return_type_annotation())
        } else {
            None
        };

        if !self.at(TokenKind::LBrace) {
            self.ctx = prev_ctx;
            self.expect_semi();
            let end = self.prev_token_end;
            return Decl::TsFunction(self.ast.ts_function(
                Span::new(start, end),
                id,
                type_params,
                this_param,
                params,
                return_type,
                generator,
                is_async,
                false,
            ));
        }

        let body = self.parse_function_body();
        self.ctx = prev_ctx;
        let end = self.prev_token_end;
        Decl::Function(self.ast.function(
            Span::new(start, end),
            FunctionType::FunctionDeclaration,
            id,
            type_params,
            this_param,
            params,
            return_type,
            body,
            generator,
            is_async,
        ))
    }

    /// Parses a method/getter/setter function body (starting at `(` or `<`).
    #[inline(never)]
    pub(crate) fn parse_method_function(
        &mut self,
        start: u32,
        is_async: bool,
        generator: bool,
    ) -> Function {
        let type_params = if self.is_ts() && self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };

        let prev_ctx = self.ctx;
        let mut fn_ctx = prev_ctx;
        fn_ctx.set(Context::YIELD, generator);
        fn_ctx.set(Context::AWAIT, is_async);
        fn_ctx.insert(Context::RETURN | Context::IN | Context::ALLOW_NEW_TGT);
        self.ctx = fn_ctx;

        let (this_param, params) =
            self.parse_formal_parameters(FormalParameterKind::FormalParameters);
        let return_type = if self.is_ts() && self.at(TokenKind::Colon) {
            Some(self.parse_ts_return_type_annotation())
        } else {
            None
        };
        let body = self.parse_function_body();
        self.ctx = prev_ctx;

        let end = body.span(&self.ast).end;
        self.ast.function(
            Span::new(start, end),
            FunctionType::FunctionExpression,
            None,
            type_params,
            this_param,
            params,
            return_type,
            body,
            generator,
            is_async,
        )
    }

    #[inline(never)]
    pub(crate) fn parse_formal_parameters(
        &mut self,
        kind: FormalParameterKind,
    ) -> (Option<TsThisParameter>, FormalParameters) {
        let start = self.cur.start;
        self.expect(TokenKind::LParen);
        if self.cur.kind == TokenKind::RParen {
            let end = self.cur.end;
            self.bump();
            return (
                None,
                self.ast
                    .formal_parameters(Span::new(start, end), SubRange::empty(), None, kind),
            );
        }

        let mut this_param = None;
        let scratch_start = self.scratch.start();
        let mut rest = None;
        let mut first = true;

        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            // TypeScript `this: Type` parameter
            if first && self.is_ts() && self.at(TokenKind::This) {
                let t_start = self.cur.start;
                let this_span = self.cur.span();
                self.bump();
                let ta = if self.at(TokenKind::Colon) {
                    Some(self.parse_ts_type_annotation())
                } else {
                    None
                };
                let t_end = ta.map_or(this_span.end, |t| t.span(&self.ast).end);
                this_param = Some(self.ast.ts_this_parameter(Span::new(t_start, t_end), ta));
                first = false;
                if !self.eat(TokenKind::Comma) {
                    break;
                }
                continue;
            }
            first = false;

            let decorators = if self.at(TokenKind::At) {
                self.parse_decorators()
            } else {
                SubRange::empty()
            };

            if self.at(TokenKind::Spread) {
                let r_start = self.cur.start;
                self.bump();
                let pat = self.parse_binding_pattern();
                let (fp, _) = self.split_formal_param_pattern(pat);
                if self.is_ts() {
                    self.eat(TokenKind::Question);
                }
                let ta = if self.is_ts() && self.at(TokenKind::Colon) {
                    Some(self.parse_ts_type_annotation())
                } else {
                    None
                };
                let r_end = ta
                    .map(|t| t.span(&self.ast).end)
                    .unwrap_or_else(|| fp.span(&self.ast).end);
                rest = Some(self.ast.formal_parameter_rest(
                    Span::new(r_start, r_end),
                    decorators,
                    fp,
                    ta,
                ));
                self.eat(TokenKind::Comma);
                break;
            }

            let p_start = self.cur.start;
            let mut accessibility = Accessibility::None;
            let mut is_readonly = false;
            let mut is_override = false;
            if self.is_ts() {
                loop {
                    match self.cur.kind {
                        TokenKind::Public | TokenKind::Private | TokenKind::Protected
                            if !self.cur.is_escaped() =>
                        {
                            let next = self.peek_token();
                            if !matches!(
                                next.kind,
                                TokenKind::Colon
                                    | TokenKind::Comma
                                    | TokenKind::RParen
                                    | TokenKind::Eq
                                    | TokenKind::Question
                            ) {
                                accessibility = match self.cur.kind {
                                    TokenKind::Public => Accessibility::Public,
                                    TokenKind::Private => Accessibility::Private,
                                    TokenKind::Protected => Accessibility::Protected,
                                    _ => Accessibility::None,
                                };
                                self.bump();
                                continue;
                            }
                            break;
                        }
                        TokenKind::Readonly | TokenKind::Override if !self.cur.is_escaped() => {
                            let next = self.peek_token();
                            if !matches!(
                                next.kind,
                                TokenKind::Colon
                                    | TokenKind::Comma
                                    | TokenKind::RParen
                                    | TokenKind::Eq
                                    | TokenKind::Question
                            ) {
                                if self.cur.kind == TokenKind::Readonly {
                                    is_readonly = true;
                                } else {
                                    is_override = true;
                                }
                                self.bump();
                                continue;
                            }
                            break;
                        }
                        _ => break,
                    }
                }
            }
            let inner_start = self.cur.start;
            let pat = self.parse_binding_pattern();
            let (fp, _) = self.split_formal_param_pattern(pat);
            let optional = self.is_ts() && self.eat(TokenKind::Question);
            let ta = if self.is_ts() && self.at(TokenKind::Colon) {
                Some(self.parse_ts_type_annotation())
            } else {
                None
            };
            let init = if self.eat(TokenKind::Eq) {
                Some(self.parse_assignment_expr())
            } else {
                None
            };
            let p_end = init
                .map(|e| e.span(&self.ast).end)
                .or_else(|| ta.map(|t| t.span(&self.ast).end))
                .unwrap_or(self.prev_token_end);
            let param = if self.is_ts()
                && (accessibility != Accessibility::None || is_readonly || is_override)
            {
                let inner_param = self.ast.formal_parameter(
                    Span::new(inner_start, p_end),
                    SubRange::empty(),
                    fp,
                    ta,
                    init,
                    optional,
                );
                self.ast.formal_parameter_item_ts_parameter_property(
                    Span::new(p_start, p_end),
                    decorators,
                    inner_param,
                    is_override,
                    is_readonly,
                    accessibility,
                )
            } else {
                self.ast.formal_parameter_item_formal_parameter(
                    Span::new(p_start, p_end),
                    decorators,
                    fp,
                    ta,
                    init,
                    optional,
                )
            };
            self.scratch.push(param);

            if !self.eat(TokenKind::Comma) {
                break;
            }
        }

        let end = self.cur.end;
        self.expect(TokenKind::RParen);
        let items = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            FormalParameterItem
        );
        (
            this_param,
            self.ast
                .formal_parameters(Span::new(start, end), items, rest, kind),
        )
    }

    // =========================================================================
    // Classes & Decorators
    // =========================================================================

    pub(crate) fn parse_decorators(&mut self) -> SubRange<Decorator> {
        let mut decs: Vec<Decorator> = Vec::new();
        while self.at(TokenKind::At) {
            let start = self.cur.start;
            self.bump();
            let expr = self.parse_lhs_expr();
            let end = expr.span(&self.ast).end;
            decs.push(self.ast.decorator(Span::new(start, end), expr));
        }
        self.ast.add_sub_range(decs)
    }

    #[inline(never)]
    pub(crate) fn parse_decorated_decl(&mut self) -> Stmt {
        let decorators = self.parse_decorators();
        if self.at(TokenKind::Export) {
            // `@dec export class ...`
            return self.parse_export_decl_with_decorators(decorators);
        }
        let is_abstract = self.is_ts() && self.eat(TokenKind::Abstract);
        let cls = self.parse_class(ClassType::ClassDeclaration, decorators, is_abstract);
        Stmt::Declaration(Decl::Class(cls))
    }

    #[inline(never)]
    pub(crate) fn parse_class(
        &mut self,
        class_type: ClassType,
        decorators: SubRange<Decorator>,
        is_abstract: bool,
    ) -> Class {
        let start = self.cur.start;
        let is_abs = is_abstract || (self.is_ts() && self.eat(TokenKind::Abstract));
        self.parse_class_inner(start, class_type, decorators, is_abs, false)
    }

    pub(crate) fn parse_class_with_start(
        &mut self,
        start: u32,
        class_type: ClassType,
        decorators: SubRange<Decorator>,
        declare: bool,
    ) -> Class {
        let is_abs = self.is_ts() && self.eat(TokenKind::Abstract);
        self.parse_class_inner(start, class_type, decorators, is_abs, declare)
    }

    fn parse_class_inner(
        &mut self,
        start: u32,
        class_type: ClassType,
        decorators: SubRange<Decorator>,
        is_abstract: bool,
        declare: bool,
    ) -> Class {
        self.expect(TokenKind::Class);

        let prev_strict = self.ctx.contains(Context::STRICT);
        self.ctx.insert(Context::STRICT);

        let id = if self.cur.kind.is_ident_candidate()
            && !self.at(TokenKind::Extends)
            && !self.at(TokenKind::Implements)
        {
            Some(self.parse_binding_ident())
        } else {
            None
        };

        let type_params = if self.is_ts() && self.at(TokenKind::Lt) {
            Some(self.parse_ts_type_params())
        } else {
            None
        };

        let (super_class, super_type_args) = if self.eat(TokenKind::Extends) {
            let sc = self.parse_lhs_expr();
            let sta = if self.is_ts() && (self.at(TokenKind::Lt) || self.at(TokenKind::LShift)) {
                self.try_parse_ts_type_args()
            } else {
                None
            };
            (Some(sc), sta)
        } else {
            (None, None)
        };

        let implements = if self.is_ts() && self.eat(TokenKind::Implements) {
            self.parse_ts_class_implements()
        } else {
            SubRange::empty()
        };

        let body = self.parse_class_body();
        self.ctx.set(Context::STRICT, prev_strict);
        let end = body.span(&self.ast).end;

        self.ast.class(
            Span::new(start, end),
            class_type,
            decorators,
            id,
            type_params,
            super_class,
            super_type_args,
            implements,
            body,
            is_abstract,
            declare,
        )
    }

    fn parse_class_body(&mut self) -> ClassBody {
        let start = self.cur.start;
        self.expect(TokenKind::LBrace);
        let scratch_start = self.scratch.start();

        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            if self.eat(TokenKind::Semi) {
                continue;
            }
            let elem = self.parse_class_element();
            self.scratch.push(elem);
        }

        let end = self.cur.end;
        self.expect(TokenKind::RBrace);
        let elems =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, ClassElement);
        self.ast.class_body(Span::new(start, end), elems)
    }

    fn parse_class_element(&mut self) -> ClassElement {
        let start = self.cur.start;
        let decorators = if self.at(TokenKind::At) {
            self.parse_decorators()
        } else {
            SubRange::empty()
        };

        let mut is_static = false;
        let mut is_async = false;
        let mut is_generator = false;
        let mut is_accessor = false;
        let mut is_readonly = false;
        let mut is_override = false;
        let mut is_abstract = false;
        let mut is_declare = false;
        let mut accessibility = Accessibility::None;
        let mut kind = MethodDefinitionKind::Method;

        // Parse modifiers (`static`, `async`, `accessor`, `get`, `set`, TS modifiers)
        loop {
            match self.cur.kind {
                TokenKind::Static if !self.cur.is_escaped() => {
                    let next = self.peek_token();
                    if next.kind == TokenKind::LBrace {
                        // `static { ... }` static initialization block!
                        self.bump(); // `static`
                        self.bump(); // `{`
                        let prev_ctx = self.ctx;
                        self.ctx.insert(Context::IN_CLASS_INIT | Context::IN);
                        self.ctx
                            .remove(Context::RETURN | Context::AWAIT | Context::YIELD);
                        let st = self.scratch_stmts.start();
                        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                            let s = self.parse_stmt_list_item();
                            self.scratch_stmts.push(s);
                        }
                        let end = self.cur.end;
                        self.expect(TokenKind::RBrace);
                        self.ctx = prev_ctx;
                        let stmts =
                            crate::parser::finish_scratch!(self.scratch_stmts, st, self.ast, Stmt);
                        return self
                            .ast
                            .class_element_static_block(Span::new(start, end), stmts);
                    }
                    if !matches!(
                        next.kind,
                        TokenKind::LParen
                            | TokenKind::Lt
                            | TokenKind::Eq
                            | TokenKind::Semi
                            | TokenKind::RBrace
                            | TokenKind::Colon
                            | TokenKind::Question
                            | TokenKind::Bang
                    ) {
                        is_static = true;
                        self.bump();
                        continue;
                    }
                    break;
                }
                TokenKind::Async if !self.cur.is_escaped() => {
                    let next = self.peek_token();
                    if !next.has_line_break_before()
                        && !matches!(
                            next.kind,
                            TokenKind::LParen
                                | TokenKind::Eq
                                | TokenKind::Semi
                                | TokenKind::RBrace
                                | TokenKind::Colon
                                | TokenKind::Question
                                | TokenKind::Bang
                        )
                    {
                        is_async = true;
                        self.bump();
                        continue;
                    }
                    break;
                }
                TokenKind::Accessor if !self.cur.is_escaped() => {
                    let next = self.peek_token();
                    if !next.has_line_break_before()
                        && !matches!(
                            next.kind,
                            TokenKind::LParen
                                | TokenKind::Eq
                                | TokenKind::Semi
                                | TokenKind::RBrace
                                | TokenKind::Colon
                                | TokenKind::Question
                                | TokenKind::Bang
                        )
                    {
                        is_accessor = true;
                        self.bump();
                        continue;
                    }
                    break;
                }
                TokenKind::Get | TokenKind::Set if !self.cur.is_escaped() => {
                    let next = self.peek_token();
                    if !matches!(
                        next.kind,
                        TokenKind::LParen
                            | TokenKind::Lt
                            | TokenKind::Eq
                            | TokenKind::Semi
                            | TokenKind::RBrace
                            | TokenKind::Colon
                            | TokenKind::Question
                            | TokenKind::Bang
                    ) {
                        kind = if self.cur.kind == TokenKind::Get {
                            MethodDefinitionKind::Get
                        } else {
                            MethodDefinitionKind::Set
                        };
                        self.bump();
                    }
                    break;
                }
                TokenKind::Public | TokenKind::Private | TokenKind::Protected
                    if self.is_ts() && !self.cur.is_escaped() =>
                {
                    let next = self.peek_token();
                    if !matches!(
                        next.kind,
                        TokenKind::LParen
                            | TokenKind::Lt
                            | TokenKind::Eq
                            | TokenKind::Semi
                            | TokenKind::RBrace
                            | TokenKind::Colon
                            | TokenKind::Question
                            | TokenKind::Bang
                    ) {
                        accessibility = match self.cur.kind {
                            TokenKind::Public => Accessibility::Public,
                            TokenKind::Private => Accessibility::Private,
                            TokenKind::Protected => Accessibility::Protected,
                            _ => Accessibility::None,
                        };
                        self.bump();
                        continue;
                    }
                    break;
                }
                TokenKind::Readonly
                | TokenKind::Override
                | TokenKind::Abstract
                | TokenKind::Declare
                    if self.is_ts() && !self.cur.is_escaped() =>
                {
                    let next = self.peek_token();
                    if !matches!(
                        next.kind,
                        TokenKind::LParen
                            | TokenKind::Lt
                            | TokenKind::Eq
                            | TokenKind::Semi
                            | TokenKind::RBrace
                            | TokenKind::Colon
                            | TokenKind::Question
                            | TokenKind::Bang
                    ) {
                        match self.cur.kind {
                            TokenKind::Readonly => is_readonly = true,
                            TokenKind::Override => is_override = true,
                            TokenKind::Abstract => is_abstract = true,
                            TokenKind::Declare => is_declare = true,
                            _ => {}
                        }
                        self.bump();
                        continue;
                    }
                    break;
                }
                _ => break,
            }
        }

        // TypeScript class index signature: `[static] [readonly] [k: T]: V;`
        if self.is_ts()
            && !is_async
            && !is_accessor
            && kind == MethodDefinitionKind::Method
            && self.at(TokenKind::LBracket)
            && self.is_index_signature()
        {
            let idx = self.parse_ts_index_signature(start, is_readonly, is_static);
            self.expect_semi();
            return ClassElement::TsIndexSignature(idx);
        }

        if self.eat(TokenKind::Star) {
            is_generator = true;
        }

        let key_tok = self.cur;
        let (key, computed, _) = self.parse_property_key();
        let optional = self.is_ts() && self.eat(TokenKind::Question);

        // Method definition (or TypeScript body-less method/abstract/overload signature)
        if is_async
            || is_generator
            || kind != MethodDefinitionKind::Method
            || self.at(TokenKind::LParen)
            || (self.is_ts() && self.at(TokenKind::Lt))
        {
            if !is_static
                && kind == MethodDefinitionKind::Method
                && !computed
                && !is_async
                && !is_generator
                && self.token_text(key_tok) == "constructor"
            {
                kind = MethodDefinitionKind::Constructor;
            }
            if self.is_ts() {
                let fn_start = self.cur.start;
                let type_params = if self.at(TokenKind::Lt) {
                    Some(self.parse_ts_type_params())
                } else {
                    None
                };
                let prev_ctx = self.ctx;
                let mut fn_ctx = prev_ctx;
                fn_ctx.set(Context::YIELD, is_generator);
                fn_ctx.set(Context::AWAIT, is_async);
                fn_ctx.insert(Context::RETURN | Context::IN | Context::ALLOW_NEW_TGT);
                self.ctx = fn_ctx;
                let (this_param, params) =
                    self.parse_formal_parameters(FormalParameterKind::FormalParameters);
                let return_type = if self.at(TokenKind::Colon) {
                    Some(self.parse_ts_return_type_annotation())
                } else {
                    None
                };
                if !self.at(TokenKind::LBrace) {
                    self.ctx = prev_ctx;
                    self.expect_semi();
                    let end = self.prev_token_end;
                    let ts_fn = self.ast.ts_function(
                        Span::new(fn_start, end),
                        None,
                        type_params,
                        this_param,
                        params,
                        return_type,
                        is_generator,
                        is_async,
                        false,
                    );
                    return self.ast.class_element_ts_method_definition(
                        Span::new(start, end),
                        decorators,
                        key,
                        ts_fn,
                        kind,
                        computed,
                        is_static,
                        is_override,
                        optional,
                        is_abstract,
                        accessibility,
                    );
                }
                let body = self.parse_function_body();
                self.ctx = prev_ctx;
                let end = body.span(&self.ast).end;
                let func = self.ast.function(
                    Span::new(fn_start, end),
                    FunctionType::FunctionExpression,
                    None,
                    type_params,
                    this_param,
                    params,
                    return_type,
                    body,
                    is_generator,
                    is_async,
                );
                return self.ast.class_element_method_definition(
                    Span::new(start, end),
                    decorators,
                    key,
                    func,
                    kind,
                    computed,
                    is_static,
                    is_override,
                    optional,
                    is_abstract,
                    accessibility,
                );
            }
            let func = self.parse_method_function(start, is_async, is_generator);
            let end = func.span(&self.ast).end;
            return self.ast.class_element_method_definition(
                Span::new(start, end),
                decorators,
                key,
                func,
                kind,
                computed,
                is_static,
                is_override,
                optional,
                is_abstract,
                accessibility,
            );
        }

        // Property / field definition
        let definite = self.is_ts() && self.eat(TokenKind::Bang);
        let type_ann = if self.is_ts() && self.at(TokenKind::Colon) {
            Some(self.parse_ts_type_annotation())
        } else {
            None
        };
        let value = if self.eat(TokenKind::Eq) {
            let prev_ctx = self.ctx;
            self.ctx.insert(Context::IN | Context::IN_CLASS_INIT);
            let v = self.parse_assignment_expr();
            self.ctx = prev_ctx;
            Some(v)
        } else {
            None
        };
        self.expect_semi();
        let end = self.prev_token_end;
        self.ast.class_element_property_definition(
            Span::new(start, end),
            decorators,
            key,
            type_ann,
            value,
            computed,
            is_static,
            is_accessor,
            is_declare,
            is_override,
            optional,
            definite,
            is_readonly,
            is_abstract,
            accessibility,
        )
    }

    // =========================================================================
    // ES Modules (`import` / `export`)
    // =========================================================================

    #[inline(never)]
    pub(crate) fn parse_import_decl(&mut self) -> Stmt {
        self.saw_module_syntax = true;
        let start = self.cur.start;
        self.bump(); // `import`

        let mut import_kind = ImportOrExportKind::Value;
        if self.is_ts() && self.at_kw(TokenKind::Type) {
            let next = self.peek_token();
            if !matches!(
                next.kind,
                TokenKind::From | TokenKind::Comma | TokenKind::Eq
            ) {
                import_kind = ImportOrExportKind::Type;
                self.bump();
            }
        }

        // Side-effect import: `import "mod";`
        if self.at(TokenKind::Str) {
            let source = self.parse_string_literal_node();
            let attrs = self.parse_import_attributes();
            self.expect_semi();
            return self.ast.stmt_import_declaration(
                Span::new(start, self.prev_token_end),
                SubRange::empty(),
                source,
                attrs,
                None,
                import_kind,
            );
        }

        let mut specifiers: Vec<ImportDeclarationSpecifier> = Vec::new();

        // Default import OR TypeScript `import [type] id = ...`
        if self.cur.kind.is_ident_candidate() {
            let tok = self.cur;
            let local = self.parse_binding_ident();
            if self.is_ts() && self.at(TokenKind::Eq) {
                return self.parse_ts_import_equals_decl(start, local, import_kind);
            }
            specifiers.push(ImportDeclarationSpecifier::ImportDefaultSpecifier(
                self.ast.import_default_specifier(tok.span(), local),
            ));
            if self.eat(TokenKind::Comma) {
                self.parse_import_named_or_ns(&mut specifiers);
            }
        } else {
            self.parse_import_named_or_ns(&mut specifiers);
        }

        self.expect(TokenKind::From);
        let source = self.parse_string_literal_node();
        let attrs = self.parse_import_attributes();
        self.expect_semi();

        let specs = self.ast.add_sub_range(specifiers);
        self.ast.stmt_import_declaration(
            Span::new(start, self.prev_token_end),
            specs,
            source,
            attrs,
            None,
            import_kind,
        )
    }

    fn parse_import_named_or_ns(&mut self, specifiers: &mut Vec<ImportDeclarationSpecifier>) {
        if self.at(TokenKind::Star) {
            let start = self.cur.start;
            self.bump();
            self.expect(TokenKind::As);
            let local = self.parse_binding_ident();
            let end = local.span(&self.ast).end;
            specifiers.push(ImportDeclarationSpecifier::ImportNamespaceSpecifier(
                self.ast
                    .import_namespace_specifier(Span::new(start, end), local),
            ));
        } else if self.eat(TokenKind::LBrace) {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let sp_start = self.cur.start;
                let mut sp_kind = ImportOrExportKind::Value;
                if self.is_ts() && self.at_kw(TokenKind::Type) {
                    let next = self.peek_token();
                    if !matches!(
                        next.kind,
                        TokenKind::Comma | TokenKind::RBrace | TokenKind::As
                    ) {
                        sp_kind = ImportOrExportKind::Type;
                        self.bump();
                    }
                }
                let imported = self.parse_module_export_name();
                let local = if self.eat(TokenKind::As) {
                    self.parse_binding_ident()
                } else {
                    match self.ast.module_export_name_data(imported) {
                        ModuleExportNameData::IdentifierName(id) => self
                            .ast
                            .binding_identifier(id.span(&self.ast), id.name(&self.ast)),
                        _ => {
                            self.error(
                                imported.span(&self.ast),
                                "String import specifier requires 'as <ident>'",
                            );
                            self.ast
                                .binding_identifier(imported.span(&self.ast), AstUtf8::EMPTY)
                        }
                    }
                };
                let sp_end = local.span(&self.ast).end;
                specifiers.push(ImportDeclarationSpecifier::ImportSpecifier(
                    self.ast.import_specifier(
                        Span::new(sp_start, sp_end),
                        imported,
                        local,
                        sp_kind,
                    ),
                ));
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RBrace);
        }
    }

    #[inline(never)]
    pub(crate) fn parse_export_decl(&mut self) -> Stmt {
        self.parse_export_decl_with_decorators(SubRange::empty())
    }

    pub(crate) fn parse_export_decl_with_decorators(
        &mut self,
        decorators: SubRange<Decorator>,
    ) -> Stmt {
        self.saw_module_syntax = true;
        let start = self.cur.start;
        self.bump(); // `export`

        // TypeScript `export = expr;` and `export as namespace Foo;`
        if self.is_ts() {
            if self.eat(TokenKind::Eq) {
                let prev_ctx = self.ctx;
                self.ctx.insert(Context::IN);
                let expr = self.parse_assignment_expr();
                self.ctx = prev_ctx;
                self.expect_semi();
                return self
                    .ast
                    .stmt_ts_export_assignment(Span::new(start, self.prev_token_end), expr);
            }
            if self.at_kw(TokenKind::As) && self.peek_token().kind == TokenKind::Namespace {
                self.bump(); // `as`
                self.bump(); // `namespace`
                let id = self.parse_ident_name();
                self.expect_semi();
                return self.ast.stmt_ts_namespace_export_declaration(
                    Span::new(start, self.prev_token_end),
                    id,
                );
            }
        }

        // `export default ...`
        if self.eat(TokenKind::Default) {
            let kind = self.cur.kind;
            let decl = match kind {
                TokenKind::Function => {
                    if self.is_ts() {
                        let d =
                            self.parse_function_decl_or_ts_overload(self.cur.start, false, true);
                        match self.ast.decl_data(d) {
                            DeclData::Function(f) => ExportDefaultDeclarationKind::Function(f),
                            DeclData::TsFunction(f) => ExportDefaultDeclarationKind::TsFunction(f),
                            _ => unreachable!(),
                        }
                    } else {
                        let f = self.parse_function(FunctionType::FunctionDeclaration, false, true);
                        ExportDefaultDeclarationKind::Function(f)
                    }
                }
                TokenKind::Async if self.peek_token().kind == TokenKind::Function => {
                    let fn_start = self.cur.start;
                    self.bump();
                    if self.is_ts() {
                        let d = self.parse_function_decl_or_ts_overload(fn_start, true, true);
                        match self.ast.decl_data(d) {
                            DeclData::Function(f) => ExportDefaultDeclarationKind::Function(f),
                            DeclData::TsFunction(f) => ExportDefaultDeclarationKind::TsFunction(f),
                            _ => unreachable!(),
                        }
                    } else {
                        let f = self.parse_function(FunctionType::FunctionDeclaration, true, true);
                        ExportDefaultDeclarationKind::Function(f)
                    }
                }
                TokenKind::Class => {
                    let c = self.parse_class(ClassType::ClassDeclaration, decorators, false);
                    ExportDefaultDeclarationKind::Class(c)
                }
                TokenKind::Abstract
                    if self.is_ts() && self.peek_token().kind == TokenKind::Class =>
                {
                    let c = self.parse_class(ClassType::ClassDeclaration, decorators, false);
                    ExportDefaultDeclarationKind::Class(c)
                }
                TokenKind::Interface if self.is_ts() => {
                    let iface = self.parse_ts_interface_decl(false);
                    ExportDefaultDeclarationKind::TsInterfaceDeclaration(iface)
                }
                TokenKind::At => {
                    let decs = self.parse_decorators();
                    let is_abs = self.is_ts() && self.eat(TokenKind::Abstract);
                    let c = self.parse_class(ClassType::ClassDeclaration, decs, is_abs);
                    ExportDefaultDeclarationKind::Class(c)
                }
                _ => {
                    let prev_ctx = self.ctx;
                    self.ctx.insert(Context::IN);
                    let expr = self.parse_assignment_expr();
                    self.ctx = prev_ctx;
                    self.expect_semi();
                    ExportDefaultDeclarationKind::Expr(expr)
                }
            };
            return self
                .ast
                .stmt_export_default_declaration(Span::new(start, self.prev_token_end), decl);
        }

        let mut export_kind = ImportOrExportKind::Value;
        if self.is_ts() && self.at_kw(TokenKind::Type) {
            let next = self.peek_token();
            if matches!(next.kind, TokenKind::LBrace | TokenKind::Star) {
                export_kind = ImportOrExportKind::Type;
                self.bump();
            }
        }

        // `export * [as name] from "mod";`
        if self.eat(TokenKind::Star) {
            let exported = if self.eat(TokenKind::As) {
                Some(self.parse_module_export_name())
            } else {
                None
            };
            self.expect(TokenKind::From);
            let source = self.parse_string_literal_node();
            let attrs = self.parse_import_attributes();
            self.expect_semi();
            return self.ast.stmt_export_all_declaration(
                Span::new(start, self.prev_token_end),
                exported,
                source,
                attrs,
                export_kind,
            );
        }

        // `export { a, b as c } [from "mod"];`
        if self.eat(TokenKind::LBrace) {
            let mut specifiers: Vec<ExportSpecifier> = Vec::new();
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let sp_start = self.cur.start;
                let mut sp_kind = ImportOrExportKind::Value;
                if self.is_ts() && self.at_kw(TokenKind::Type) {
                    let next = self.peek_token();
                    if !matches!(
                        next.kind,
                        TokenKind::Comma | TokenKind::RBrace | TokenKind::As
                    ) {
                        sp_kind = ImportOrExportKind::Type;
                        self.bump();
                    }
                }
                let local = self.parse_module_export_name();
                let exported = if self.eat(TokenKind::As) {
                    self.parse_module_export_name()
                } else {
                    local
                };
                let sp_end = exported.span(&self.ast).end;
                specifiers.push(self.ast.export_specifier(
                    Span::new(sp_start, sp_end),
                    local,
                    exported,
                    sp_kind,
                ));
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RBrace);
            let (source, attrs) = if self.eat(TokenKind::From) {
                let src = self.parse_string_literal_node();
                let a = self.parse_import_attributes();
                (Some(src), a)
            } else {
                (None, SubRange::empty())
            };
            self.expect_semi();
            let specs = self.ast.add_sub_range(specifiers);
            return self.ast.stmt_export_named_declaration(
                Span::new(start, self.prev_token_end),
                None,
                specs,
                source,
                attrs,
                export_kind,
            );
        }

        // `export var/let/const/function/class/interface/type/enum/namespace/declare ...`
        let decl = match self.cur.kind {
            TokenKind::Var => {
                Decl::VariableDeclaration(self.parse_var_decl(VariableKind::Var, false))
            }
            TokenKind::Let => {
                Decl::VariableDeclaration(self.parse_var_decl(VariableKind::Let, false))
            }
            TokenKind::Const => {
                if self.is_ts() && self.peek_token().kind == TokenKind::Enum {
                    let c_start = self.cur.start;
                    self.bump();
                    Decl::TsEnumDeclaration(
                        self.parse_ts_enum_decl_with_start(c_start, true, false),
                    )
                } else {
                    Decl::VariableDeclaration(self.parse_var_decl(VariableKind::Const, false))
                }
            }
            TokenKind::Using => {
                Decl::VariableDeclaration(self.parse_var_decl(VariableKind::Using, false))
            }
            TokenKind::Function => {
                if self.is_ts() {
                    self.parse_function_decl_or_ts_overload(self.cur.start, false, false)
                } else {
                    Decl::Function(self.parse_function(
                        FunctionType::FunctionDeclaration,
                        false,
                        false,
                    ))
                }
            }
            TokenKind::Async => {
                let fn_start = self.cur.start;
                self.bump();
                if self.is_ts() {
                    self.parse_function_decl_or_ts_overload(fn_start, true, false)
                } else {
                    Decl::Function(self.parse_function(
                        FunctionType::FunctionDeclaration,
                        true,
                        false,
                    ))
                }
            }
            TokenKind::Class => {
                Decl::Class(self.parse_class(ClassType::ClassDeclaration, decorators, false))
            }
            TokenKind::Abstract if self.is_ts() => {
                Decl::Class(self.parse_class(ClassType::ClassDeclaration, decorators, false))
            }
            TokenKind::Interface if self.is_ts() => {
                Decl::TsInterfaceDeclaration(self.parse_ts_interface_decl(false))
            }
            TokenKind::Type if self.is_ts() => {
                Decl::TsTypeAliasDeclaration(self.parse_ts_type_alias_decl(false))
            }
            TokenKind::Enum if self.is_ts() => {
                Decl::TsEnumDeclaration(self.parse_ts_enum_decl(false, false))
            }
            TokenKind::Namespace | TokenKind::Module if self.is_ts() => {
                Decl::TsModuleDeclaration(self.parse_ts_module_decl(false))
            }
            TokenKind::Import if self.is_ts() => {
                let imp_start = self.cur.start;
                self.bump(); // `import`
                let mut ik = ImportOrExportKind::Value;
                if self.at_kw(TokenKind::Type) && self.peek_token().kind != TokenKind::Eq {
                    ik = ImportOrExportKind::Type;
                    self.bump();
                }
                let local = self.parse_binding_ident();
                let stmt = self.parse_ts_import_equals_decl(imp_start, local, ik);
                match self.ast.stmt_data(stmt) {
                    StmtData::Declaration(d) => d,
                    _ => unreachable!(),
                }
            }
            TokenKind::Declare if self.is_ts() => {
                let d_start = self.cur.start;
                self.bump();
                self.parse_ts_declared_decl(d_start)
            }
            TokenKind::At => {
                let decs = self.parse_decorators();
                let is_abs = self.is_ts() && self.eat(TokenKind::Abstract);
                Decl::Class(self.parse_class(ClassType::ClassDeclaration, decs, is_abs))
            }
            _ => {
                self.report_unexpected();
                self.bump();
                Decl::VariableDeclaration(self.ast.variable_declaration(
                    Span::new(start, self.prev_token_end),
                    VariableKind::Var,
                    SubRange::empty(),
                    false,
                ))
            }
        };
        let end = decl.span(&self.ast).end;
        self.ast.stmt_export_named_declaration(
            Span::new(start, end),
            Some(decl),
            SubRange::empty(),
            None,
            SubRange::empty(),
            export_kind,
        )
    }

    fn parse_module_export_name(&mut self) -> ModuleExportName {
        if self.cur.kind == TokenKind::Str {
            let tok = self.cur;
            let (val, raw) = self.string_value_and_raw(tok);
            self.bump();
            self.ast
                .module_export_name_string_literal(tok.span(), val, raw)
        } else {
            let ident = self.parse_ident_name();
            ModuleExportName::IdentifierName(ident)
        }
    }

    pub(crate) fn parse_string_literal_node(&mut self) -> StringLiteral {
        let tok = self.cur;
        if tok.kind == TokenKind::Str {
            let (val, raw) = self.string_value_and_raw(tok);
            self.bump();
            self.ast.string_literal(tok.span(), val, raw)
        } else {
            self.report_expected(TokenKind::Str);
            self.ast
                .string_literal(tok.span(), AstWtf8::EMPTY, AstUtf8::EMPTY)
        }
    }

    fn parse_import_attributes(&mut self) -> SubRange<ImportAttribute> {
        if !self.cur.has_line_break_before()
            && (self.at_kw(TokenKind::With) || self.at_kw(TokenKind::Assert))
        {
            self.bump();
            self.expect(TokenKind::LBrace);
            let mut attrs: Vec<ImportAttribute> = Vec::new();
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let a_start = self.cur.start;
                let key = self.parse_module_export_name();
                self.expect(TokenKind::Colon);
                let val = self.parse_string_literal_node();
                let a_end = val.span(&self.ast).end;
                attrs.push(
                    self.ast
                        .import_attribute(Span::new(a_start, a_end), key, val),
                );
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RBrace);
            return self.ast.add_sub_range(attrs);
        }
        SubRange::empty()
    }
}
