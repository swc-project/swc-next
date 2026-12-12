//! Statement and program/function body parsing.

use swc_next_ecma_ast::*;

use crate::{config::ParserConfig, token::TokenKind};

use super::{Context, ParserImpl};

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    /// Parses the top-level program directives and statements.
    pub(crate) fn parse_program_body(&mut self) -> (SubRange<Directive>, SubRange<Stmt>) {
        self.parse_directive_and_stmt_list(TokenKind::Eof)
    }

    /// Parses a `{ ... }` function body with directive prologue (`"use strict"`).
    pub(crate) fn parse_function_body(&mut self) -> FunctionBody {
        let start = self.cur.start;
        if self.cur.kind == TokenKind::LBrace {
            self.bump_after_semi();
        } else {
            self.report_expected(TokenKind::LBrace);
        }
        let prev_strict = self.ctx.contains(Context::STRICT);
        let (directives, body) = self.parse_directive_and_stmt_list(TokenKind::RBrace);
        let end = self.cur.end;
        if self.cur.kind == TokenKind::RBrace {
            self.bump_after_semi();
        } else {
            self.report_expected(TokenKind::RBrace);
        }
        self.ctx.set(Context::STRICT, prev_strict);
        self.ast
            .function_body(Span::new(start, end), directives, body)
    }

    #[inline(never)]
    pub(crate) fn parse_directive_and_stmt_list(
        &mut self,
        stop: TokenKind,
    ) -> (SubRange<Directive>, SubRange<Stmt>) {
        let stmt_start = self.scratch_stmts.start();
        let dir_range = if self.cur.kind == TokenKind::Str {
            self.parse_directive_prologue(stop)
        } else {
            SubRange::empty()
        };
        while !self.at(stop) && !self.at(TokenKind::Eof) {
            let stmt = self.parse_stmt_inner(true);
            self.scratch_stmts.push(stmt);
        }
        let body = crate::parser::finish_scratch!(self.scratch_stmts, stmt_start, self.ast, Stmt);
        (dir_range, body)
    }

    /// Outlined cold handler for `"use strict";` directive prologues so the hot
    /// statement loop in `parse_directive_and_stmt_list` stays tiny in L1i!
    #[cold]
    #[inline(never)]
    fn parse_directive_prologue(&mut self, stop: TokenKind) -> SubRange<Directive> {
        let mut directives: Vec<Directive> = Vec::new();
        while !self.at(stop) && self.cur.kind == TokenKind::Str {
            let tok = self.cur;
            let (value, raw) = self.string_value_and_raw(tok);
            let sl = self.ast.string_literal(tok.span(), value, raw);
            let next = self.bump();
            let is_pure_directive = next == TokenKind::Semi
                || next == TokenKind::RBrace
                || next == TokenKind::Eof
                || (self.cur.has_line_break_before()
                    && !next.can_start_postfix(self.is_ts())
                    && !next.is_assign_op()
                    && next.infix_precedence() < Precedence::Conditional as u8
                    && !matches!(
                        next,
                        TokenKind::Comma | TokenKind::PlusPlus | TokenKind::MinusMinus
                    ));
            if is_pure_directive {
                let end = if next == TokenKind::Semi {
                    let semi_end = self.cur.end;
                    self.bump_after_semi();
                    semi_end
                } else {
                    tok.end
                };
                let raw_inner_start = (tok.start + 1).min(tok.end);
                let raw_inner_end = tok.end.saturating_sub(1).max(raw_inner_start);
                let directive_val = self.source_utf8(raw_inner_start, raw_inner_end);
                if self.ast.get_utf8(directive_val) == "use strict" {
                    self.ctx.insert(Context::STRICT);
                }
                directives.push(
                    self.ast
                        .directive(Span::new(tok.start, end), sl, directive_val),
                );
                continue;
            }
            let expr = self.finish_expr_from_primary(Expr::StringLiteral(sl), tok.start);
            self.expect_semi();
            let stmt = self
                .ast
                .stmt_expression_statement(Span::new(tok.start, self.prev_token_end), expr);
            self.scratch_stmts.push(stmt);
            break;
        }
        if directives.is_empty() {
            SubRange::empty()
        } else {
            self.ast.add_sub_range(directives)
        }
    }

    #[inline(always)]
    pub(crate) fn parse_stmt_list_item(&mut self) -> Stmt {
        self.parse_stmt_inner(true)
    }

    #[inline(always)]
    pub(crate) fn parse_stmt(&mut self) -> Stmt {
        self.parse_stmt_inner(false)
    }

    #[inline(never)]
    fn parse_stmt_inner(&mut self, allow_decl: bool) -> Stmt {
        let kind = self.cur.kind;
        match kind {
            TokenKind::LBrace => Stmt::BlockStatement(self.parse_block_stmt()),
            TokenKind::Var => Stmt::Declaration(Decl::VariableDeclaration(
                self.parse_var_decl(VariableKind::Var, false),
            )),
            TokenKind::Const if allow_decl => {
                if self.is_ts() && self.peek_token().kind == TokenKind::Enum {
                    return self.parse_ts_const_enum(false);
                }
                Stmt::Declaration(Decl::VariableDeclaration(
                    self.parse_var_decl(VariableKind::Const, false),
                ))
            }
            TokenKind::Let if allow_decl && self.is_let_decl_start() => Stmt::Declaration(
                Decl::VariableDeclaration(self.parse_var_decl(VariableKind::Let, false)),
            ),
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::For => self.parse_for_stmt(),
            TokenKind::While => self.parse_while_stmt(),
            TokenKind::Do => self.parse_do_while_stmt(),
            TokenKind::Switch => self.parse_switch_stmt(),
            TokenKind::Try => self.parse_try_stmt(),
            TokenKind::Throw => self.parse_throw_stmt(),
            TokenKind::Break => self.parse_break_stmt(),
            TokenKind::Continue => self.parse_continue_stmt(),
            TokenKind::Semi => {
                let span = self.cur.span();
                self.bump();
                self.ast.stmt_empty_statement(span)
            }
            TokenKind::Function => {
                if self.is_ts() {
                    Stmt::Declaration(self.parse_function_decl_or_ts_overload(
                        self.cur.start,
                        false,
                        false,
                    ))
                } else {
                    let func = self.parse_function(FunctionType::FunctionDeclaration, false, false);
                    Stmt::Declaration(Decl::Function(func))
                }
            }
            TokenKind::Class if allow_decl => {
                let cls = self.parse_class(ClassType::ClassDeclaration, SubRange::empty(), false);
                Stmt::Declaration(Decl::Class(cls))
            }
            TokenKind::Async if allow_decl && self.is_async_function_start() => {
                let fn_start = self.cur.start;
                self.bump();
                if self.is_ts() {
                    Stmt::Declaration(
                        self.parse_function_decl_or_ts_overload(fn_start, true, false),
                    )
                } else {
                    let func = self.parse_function(FunctionType::FunctionDeclaration, true, false);
                    Stmt::Declaration(Decl::Function(func))
                }
            }
            TokenKind::Import if allow_decl && !self.is_import_expr_or_meta_start() => {
                self.parse_import_decl()
            }
            TokenKind::Export if allow_decl => self.parse_export_decl(),
            TokenKind::At if allow_decl => self.parse_decorated_decl(),
            TokenKind::With => self.parse_with_stmt(),
            TokenKind::Debugger => {
                let start = self.cur.start;
                self.bump();
                self.expect_semi();
                self.ast
                    .stmt_debugger_statement(Span::new(start, self.prev_token_end))
            }
            TokenKind::Using if allow_decl && self.is_using_decl_start() => Stmt::Declaration(
                Decl::VariableDeclaration(self.parse_var_decl(VariableKind::Using, false)),
            ),
            TokenKind::Await if allow_decl && self.is_await_using_decl_start() => {
                let start = self.cur.start;
                self.bump(); // `await`
                let mut decl = self.parse_var_decl(VariableKind::AwaitUsing, false);
                let end = decl.span(&self.ast).end;
                let declarators = decl.declarators(&self.ast);
                decl = self.ast.variable_declaration(
                    Span::new(start, end),
                    VariableKind::AwaitUsing,
                    declarators,
                    false,
                );
                Stmt::Declaration(Decl::VariableDeclaration(decl))
            }
            TokenKind::Interface
            | TokenKind::Type
            | TokenKind::Enum
            | TokenKind::Declare
            | TokenKind::Abstract
            | TokenKind::Namespace
            | TokenKind::Module
            | TokenKind::Global
                if allow_decl && self.is_ts() =>
            {
                if let Some(ts_stmt) = self.try_parse_ts_statement() {
                    return ts_stmt;
                }
                self.parse_expr_or_labeled_stmt()
            }
            _ => self.parse_expr_or_labeled_stmt(),
        }
    }

    #[inline(never)]
    pub(crate) fn parse_block_stmt(&mut self) -> BlockStatement {
        let start = self.cur.start;
        if self.cur.kind == TokenKind::LBrace {
            self.bump_after_semi();
        } else {
            self.report_expected(TokenKind::LBrace);
        }
        self.parse_block_stmt_body(start)
    }

    /// Parses block statements after `{` at `start` was already consumed and `self.cur`
    /// points at the first token inside the block.
    #[inline(never)]
    pub(crate) fn parse_block_stmt_body(&mut self, start: u32) -> BlockStatement {
        use core::mem::MaybeUninit;
        let mut stack: [MaybeUninit<NodeId>; 8] = [const { MaybeUninit::uninit() }; 8];
        let mut len = 0usize;
        let mut spilled = false;
        let mut stmt_start = 0usize;
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let s = self.parse_stmt_inner(true).node_id();
            if !spilled {
                if len < 8 {
                    stack[len].write(s);
                    len += 1;
                } else {
                    let init_arr = unsafe { &*stack.as_ptr().cast::<[NodeId; 8]>() };
                    stmt_start = self.scratch_stmts.spill_stack8(init_arr, s);
                    spilled = true;
                }
            } else {
                self.scratch_stmts.items.push(s);
            }
        }
        let end = self.cur.end;
        if self.cur.kind == TokenKind::RBrace {
            self.bump_after_semi();
        } else {
            self.report_expected(TokenKind::RBrace);
        }
        let body = if !spilled {
            let slice =
                unsafe { core::slice::from_raw_parts(stack.as_ptr().cast::<NodeId>(), len) };
            self.add_stmt_range(slice)
        } else {
            crate::parser::finish_scratch!(self.scratch_stmts, stmt_start, self.ast, Stmt)
        };
        self.ast.block_statement(Span::new(start, end), body)
    }

    /// Consumes `)` AND directly enters `{ ... }` when followed by ` {` (skipping
    /// `advance_into` for `{` AND `parse_stmt_inner` dispatch on ~35k `if`/`while`/`for`!).
    #[inline(always)]
    fn parse_rparen_and_stmt(&mut self) -> Stmt {
        if self.cur.kind == TokenKind::RParen {
            if let Some(lb_end) = self.lexer.try_eat_expected_byte(b'{') {
                self.prev_token_end = lb_end;
                self.lexer.advance_after_semi_into(&mut self.cur);
                return Stmt::BlockStatement(self.parse_block_stmt_body(lb_end - 1));
            }
            self.bump();
            return self.parse_stmt();
        }
        self.report_expected(TokenKind::RParen);
        self.parse_stmt()
    }

    #[inline(never)]
    fn parse_if_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump_expect_byte(b'(', TokenKind::LParen);
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let test = self.parse_expr();
        self.ctx = prev_ctx;
        let consequent = self.parse_rparen_and_stmt();
        let alternate = if self.cur.kind == TokenKind::Else {
            if let Some(lb_end) = self.lexer.try_eat_expected_byte(b'{') {
                self.prev_token_end = lb_end;
                self.lexer.advance_after_semi_into(&mut self.cur);
                Some(Stmt::BlockStatement(self.parse_block_stmt_body(lb_end - 1)))
            } else {
                self.bump();
                Some(self.parse_stmt())
            }
        } else {
            None
        };
        let end = self.prev_token_end;
        self.ast
            .stmt_if_statement(Span::new(start, end), test, consequent, alternate)
    }

    #[inline(never)]
    fn parse_return_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        if !self.ctx.contains(Context::RETURN) && self.source_type == SourceType::Unambiguous {
            self.saw_cjs_syntax = true;
        }
        if self.lexer.peek_immediate_byte() == b';' {
            let semi_end = self.cur.end + 1;
            self.lexer.skip_bytes_unchecked(1);
            self.prev_token_end = semi_end;
            self.lexer.advance_after_semi_into(&mut self.cur);
            return self
                .ast
                .stmt_return_statement(Span::new(start, semi_end), None);
        }
        self.bump(); // `return`
        let arg = if self.can_insert_semi() {
            if self.at(TokenKind::Semi) {
                self.bump_after_semi();
            }
            None
        } else {
            let prev_ctx = self.ctx;
            self.ctx.insert(Context::IN);
            let expr = self.parse_expr();
            self.ctx = prev_ctx;
            self.expect_semi();
            Some(expr)
        };
        self.ast
            .stmt_return_statement(Span::new(start, self.prev_token_end), arg)
    }

    #[inline(never)]
    fn parse_throw_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump(); // `throw`
        if self.cur.has_line_break_before() {
            self.error(self.cur.span(), "Illegal newline after throw");
        }
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let arg = self.parse_expr();
        self.ctx = prev_ctx;
        self.expect_semi();
        self.ast
            .stmt_throw_statement(Span::new(start, self.prev_token_end), arg)
    }

    #[inline(never)]
    fn parse_break_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump(); // `break`
        let label = if !self.can_insert_semi() && self.cur.kind.is_ident_candidate() {
            let tok = self.cur;
            let name = self.ident_utf8(tok);
            self.bump();
            Some(self.ast.label_identifier(tok.span(), name))
        } else {
            None
        };
        self.expect_semi();
        self.ast
            .stmt_break_statement(Span::new(start, self.prev_token_end), label)
    }

    #[inline(never)]
    fn parse_continue_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump(); // `continue`
        let label = if !self.can_insert_semi() && self.cur.kind.is_ident_candidate() {
            let tok = self.cur;
            let name = self.ident_utf8(tok);
            self.bump();
            Some(self.ast.label_identifier(tok.span(), name))
        } else {
            None
        };
        self.expect_semi();
        self.ast
            .stmt_continue_statement(Span::new(start, self.prev_token_end), label)
    }

    #[inline(never)]
    fn parse_while_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump_expect_byte(b'(', TokenKind::LParen);
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let test = self.parse_expr();
        self.ctx = prev_ctx;
        let body = self.parse_rparen_and_stmt();
        let end = self.prev_token_end;
        self.ast
            .stmt_while_statement(Span::new(start, end), test, body)
    }

    #[inline(never)]
    fn parse_do_while_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump(); // `do`
        let body = self.parse_stmt();
        if self.cur.kind == TokenKind::While {
            self.bump_expect_byte(b'(', TokenKind::LParen);
        } else {
            self.report_expected(TokenKind::While);
            self.expect(TokenKind::LParen);
        }
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let test = self.parse_expr();
        self.ctx = prev_ctx;
        self.expect(TokenKind::RParen);
        self.eat(TokenKind::Semi);
        self.ast
            .stmt_do_while_statement(Span::new(start, self.prev_token_end), body, test)
    }

    #[inline(never)]
    fn parse_with_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump_expect_byte(b'(', TokenKind::LParen);
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let obj = self.parse_expr();
        self.ctx = prev_ctx;
        self.expect(TokenKind::RParen);
        let body = self.parse_stmt();
        let end = self.prev_token_end;
        self.ast
            .stmt_with_statement(Span::new(start, end), obj, body)
    }

    #[inline(never)]
    fn parse_switch_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump_expect_byte(b'(', TokenKind::LParen);
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let disc = self.parse_expr();
        self.ctx = prev_ctx;
        self.expect(TokenKind::RParen);
        self.expect(TokenKind::LBrace);

        let mut cases: Vec<SwitchCase> = Vec::new();
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let case_start = self.cur.start;
            let test = if self.eat(TokenKind::Case) {
                let prev = self.ctx;
                self.ctx.insert(Context::IN);
                let t = self.parse_expr();
                self.ctx = prev;
                Some(t)
            } else {
                self.expect(TokenKind::Default);
                None
            };
            self.expect(TokenKind::Colon);
            let stmt_start = self.scratch_stmts.start();
            while !matches!(
                self.cur.kind,
                TokenKind::Case | TokenKind::Default | TokenKind::RBrace | TokenKind::Eof
            ) {
                let s = self.parse_stmt_list_item();
                self.scratch_stmts.push(s);
            }
            let end = self.prev_token_end;
            let consequent =
                crate::parser::finish_scratch!(self.scratch_stmts, stmt_start, self.ast, Stmt);
            cases.push(
                self.ast
                    .switch_case(Span::new(case_start, end), test, consequent),
            );
        }
        let end = self.cur.end;
        self.expect(TokenKind::RBrace);
        let cases = self.ast.add_sub_range(cases);
        self.ast
            .stmt_switch_statement(Span::new(start, end), disc, cases)
    }

    #[inline(never)]
    fn parse_try_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        self.bump(); // `try`
        let block = self.parse_block_stmt();
        let handler = if self.at(TokenKind::Catch) {
            let c_start = self.cur.start;
            self.bump();
            let (param, type_ann) = if self.eat(TokenKind::LParen) {
                let p = self.parse_binding_pattern();
                let ta = if self.is_ts() && self.at(TokenKind::Colon) {
                    Some(self.parse_ts_type_annotation())
                } else {
                    None
                };
                self.expect(TokenKind::RParen);
                (Some(p), ta)
            } else {
                (None, None)
            };
            let body = self.parse_block_stmt();
            let c_end = body.span(&self.ast).end;
            Some(
                self.ast
                    .catch_clause(Span::new(c_start, c_end), param, type_ann, body),
            )
        } else {
            None
        };
        let finalizer = if self.eat(TokenKind::Finally) {
            Some(self.parse_block_stmt())
        } else {
            None
        };
        let end = finalizer
            .map(|f| f.span(&self.ast).end)
            .or_else(|| handler.map(|h| h.span(&self.ast).end))
            .unwrap_or_else(|| block.span(&self.ast).end);
        self.ast
            .stmt_try_statement(Span::new(start, end), block, handler, finalizer)
    }

    #[inline(never)]
    fn parse_for_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        let is_await = if let Some(end) = self.lexer.try_eat_expected_byte(b'(') {
            self.prev_token_end = end;
            self.lexer.advance_into(&mut self.cur);
            false
        } else {
            self.bump(); // `for`
            let is_await = self.eat(TokenKind::Await);
            self.expect(TokenKind::LParen);
            is_await
        };

        if self.eat(TokenKind::Semi) {
            return self.parse_for_c_style_rest(start, None);
        }

        // Check variable declaration init: `var` / `let` / `const` / `using` / `await using`
        let cur_kind = self.cur.kind;
        let var_kind = match cur_kind {
            TokenKind::Var => Some(VariableKind::Var),
            TokenKind::Const => Some(VariableKind::Const),
            TokenKind::Let if self.is_let_decl_start() => Some(VariableKind::Let),
            TokenKind::Using if self.is_using_decl_start() => Some(VariableKind::Using),
            TokenKind::Await if self.is_await_using_decl_start() => {
                self.bump();
                Some(VariableKind::AwaitUsing)
            }
            _ => None,
        };

        if let Some(kind) = var_kind {
            let prev_ctx = self.ctx;
            self.ctx.remove(Context::IN);
            let decl = self.parse_var_decl(kind, true);
            self.ctx = prev_ctx;

            if self.eat(TokenKind::In) {
                let prev = self.ctx;
                self.ctx.insert(Context::IN);
                let right = self.parse_expr();
                self.ctx = prev;
                self.expect(TokenKind::RParen);
                let body = self.parse_stmt();
                let end = body.span(&self.ast).end;
                return self.ast.stmt_for_in_statement(
                    Span::new(start, end),
                    ForStatementLeft::VariableDeclaration(decl),
                    right,
                    body,
                );
            }
            if self.at_kw(TokenKind::Of) {
                self.bump();
                let prev = self.ctx;
                self.ctx.insert(Context::IN);
                let right = self.parse_assignment_expr();
                self.ctx = prev;
                self.expect(TokenKind::RParen);
                let body = self.parse_stmt();
                let end = body.span(&self.ast).end;
                return self.ast.stmt_for_of_statement(
                    Span::new(start, end),
                    ForStatementLeft::VariableDeclaration(decl),
                    right,
                    body,
                    is_await,
                );
            }
            self.expect(TokenKind::Semi);
            return self
                .parse_for_c_style_rest(start, Some(ForStatementInit::VariableDeclaration(decl)));
        }

        // Expression init (with `[~In]`)
        let prev_ctx = self.ctx;
        self.ctx.remove(Context::IN);
        let cover_start = self.cover.init_shorthands.len();
        let init_expr = self.parse_expr();
        self.ctx = prev_ctx;

        if self.eat(TokenKind::In) {
            let target = self.expr_to_assignment_target(init_expr);
            self.commit_cover_errors(cover_start);
            let prev = self.ctx;
            self.ctx.insert(Context::IN);
            let right = self.parse_expr();
            self.ctx = prev;
            self.expect(TokenKind::RParen);
            let body = self.parse_stmt();
            let end = body.span(&self.ast).end;
            return self.ast.stmt_for_in_statement(
                Span::new(start, end),
                ForStatementLeft::AssignmentTarget(target),
                right,
                body,
            );
        }
        if self.at_kw(TokenKind::Of) {
            self.bump();
            let target = self.expr_to_assignment_target(init_expr);
            self.commit_cover_errors(cover_start);
            let prev = self.ctx;
            self.ctx.insert(Context::IN);
            let right = self.parse_assignment_expr();
            self.ctx = prev;
            self.expect(TokenKind::RParen);
            let body = self.parse_stmt();
            let end = body.span(&self.ast).end;
            return self.ast.stmt_for_of_statement(
                Span::new(start, end),
                ForStatementLeft::AssignmentTarget(target),
                right,
                body,
                is_await,
            );
        }

        self.commit_cover_errors(cover_start);
        self.expect(TokenKind::Semi);
        self.parse_for_c_style_rest(start, Some(ForStatementInit::Expr(init_expr)))
    }

    fn parse_for_c_style_rest(&mut self, start: u32, init: Option<ForStatementInit>) -> Stmt {
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);
        let test = if self.at(TokenKind::Semi) {
            None
        } else {
            Some(self.parse_expr())
        };
        self.expect(TokenKind::Semi);
        let update = if self.at(TokenKind::RParen) {
            None
        } else {
            Some(self.parse_expr())
        };
        self.ctx = prev_ctx;
        self.expect(TokenKind::RParen);
        let body = self.parse_stmt();
        let end = body.span(&self.ast).end;
        self.ast
            .stmt_for_statement(Span::new(start, end), init, test, update, body)
    }

    /// Parses either a labeled statement (`label: stmt`) or an expression statement.
    /// Outlined so `parse_stmt_inner` stays tiny in L1i!
    #[inline(never)]
    fn parse_expr_or_labeled_stmt(&mut self) -> Stmt {
        let start = self.cur.start;
        let prev_ctx = self.ctx;
        self.ctx.insert(Context::IN);

        if self.cur.kind == TokenKind::Ident {
            let tok = self.cur;
            let nb = self.lexer.peek_immediate_byte();
            if nb == b'.' {
                let id = self.emit_ident_ref(tok);
                let (expr, next) = self.finish_immediate_dot(id, tok.start);
                if next == TokenKind::Semi {
                    let semi_end = self.cur.end;
                    self.bump_after_semi();
                    self.ctx = prev_ctx;
                    return self
                        .ast
                        .stmt_expression_statement(Span::new(start, semi_end), expr);
                }
                if next == TokenKind::Eq {
                    let target = self.expr_to_assignment_target(expr);
                    self.bump();
                    return self.finish_stmt_assign_eq(start, target, prev_ctx);
                }
                let full = self.finish_expr_from_primary(expr, tok.start);
                self.ctx = prev_ctx;
                self.expect_semi();
                return self
                    .ast
                    .stmt_expression_statement(Span::new(start, self.prev_token_end), full);
            }
            if nb == b'(' {
                let id = self.emit_ident_ref(tok);
                self.lexer.skip_bytes_unchecked(1);
                let call = self.parse_call_after_lparen(id, tok.start, false);
                if self.cur.kind == TokenKind::Semi {
                    let semi_end = self.cur.end;
                    self.bump_after_semi();
                    self.ctx = prev_ctx;
                    return self
                        .ast
                        .stmt_expression_statement(Span::new(start, semi_end), call);
                }
                let full = self.finish_expr_from_primary(call, tok.start);
                self.ctx = prev_ctx;
                self.expect_semi();
                return self
                    .ast
                    .stmt_expression_statement(Span::new(start, self.prev_token_end), full);
            }
            if let Some(eq_end) = self.lexer.try_eat_space_eq() {
                let name = self.ident_utf8(tok);
                let target = self
                    .ast
                    .assignment_target_simple_assignment_target_identifier_reference(
                        tok.span(),
                        name,
                    );
                self.prev_token_end = eq_end;
                self.lexer.advance_into(&mut self.cur);
                return self.finish_stmt_assign_eq(start, target, prev_ctx);
            }
            if nb == b':' {
                let name = self.ident_utf8(tok);
                self.lexer.skip_bytes_unchecked(1);
                self.prev_token_end = tok.end + 1;
                self.lexer.advance_into(&mut self.cur);
                self.ctx = prev_ctx;
                let label = self.ast.label_identifier(tok.span(), name);
                let body = self.parse_stmt();
                let end = self.prev_token_end;
                return self
                    .ast
                    .stmt_labeled_statement(Span::new(start, end), label, body);
            }
            let name = self.ident_utf8(tok);
            self.bump_fast();
            if self.cur.kind == TokenKind::Colon {
                self.bump(); // `:`
                self.ctx = prev_ctx;
                let label = self.ast.label_identifier(tok.span(), name);
                let body = self.parse_stmt();
                let end = self.prev_token_end;
                return self
                    .ast
                    .stmt_labeled_statement(Span::new(start, end), label, body);
            }
            let expr = self.finish_expr_starting_with_ident(tok, name);
            self.ctx = prev_ctx;
            self.expect_semi();
            return self
                .ast
                .stmt_expression_statement(Span::new(start, self.prev_token_end), expr);
        }

        if self.cur.kind == TokenKind::This && self.lexer.peek_immediate_byte() == b'.' {
            let tok = self.cur;
            let this_expr = self.ast.expr_this_expression(tok.span());
            let (expr, next) = self.finish_immediate_dot(this_expr, tok.start);
            if next == TokenKind::Semi {
                let semi_end = self.cur.end;
                self.bump_after_semi();
                self.ctx = prev_ctx;
                return self
                    .ast
                    .stmt_expression_statement(Span::new(start, semi_end), expr);
            }
            if next == TokenKind::Eq {
                let target = self.expr_to_assignment_target(expr);
                self.bump();
                return self.finish_stmt_assign_eq(start, target, prev_ctx);
            }
            let full = self.finish_expr_from_primary(expr, tok.start);
            self.ctx = prev_ctx;
            self.expect_semi();
            return self
                .ast
                .stmt_expression_statement(Span::new(start, self.prev_token_end), full);
        }

        if self.cur.kind.is_ident_candidate() && self.next_is_colon() {
            let tok = self.cur;
            let name = self.ident_utf8(tok);
            self.bump();
            self.bump(); // `:`
            self.ctx = prev_ctx;
            let label = self.ast.label_identifier(tok.span(), name);
            let body = self.parse_stmt();
            let end = body.span(&self.ast).end;
            return self
                .ast
                .stmt_labeled_statement(Span::new(start, end), label, body);
        }

        let expr = self.parse_expr();
        self.ctx = prev_ctx;
        self.expect_semi();
        self.ast
            .stmt_expression_statement(Span::new(start, self.prev_token_end), expr)
    }

    #[inline(never)]
    fn finish_stmt_assign_eq(
        &mut self,
        start: u32,
        target: AssignmentTarget,
        prev_ctx: Context,
    ) -> Stmt {
        let right = self.parse_assignment_expr();
        let assign = self.ast.expr_assignment_expression(
            Span::new(start, self.prev_token_end),
            target,
            right,
            AssignmentOperator::Assign,
        );
        if self.cur.kind == TokenKind::Semi {
            let semi_end = self.cur.end;
            self.bump_after_semi();
            self.ctx = prev_ctx;
            return self
                .ast
                .stmt_expression_statement(Span::new(start, semi_end), assign);
        }
        let full = if self.at(TokenKind::Comma) {
            self.parse_sequence_expr(assign)
        } else {
            assign
        };
        self.ctx = prev_ctx;
        self.expect_semi();
        self.ast
            .stmt_expression_statement(Span::new(start, self.prev_token_end), full)
    }

    // =========================================================================
    // Lightweight Disambiguation Predicates
    // =========================================================================

    #[inline]
    pub(crate) fn is_let_decl_start(&mut self) -> bool {
        if self.cur.is_escaped() {
            return false;
        }
        // Zero-checkpoint fast check for 99.9% of `let x` / `let [` / `let {`!
        if let Some((b, lb)) = self.lexer.peek_ascii_byte() {
            if b == b'[' || b == b'{' {
                return true;
            }
            if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
                return !lb || self.ctx.contains(Context::STRICT);
            }
            if b != b'\\' {
                return false;
            }
        }
        let next = self.peek_token();
        match next.kind {
            TokenKind::LBracket | TokenKind::LBrace => true,
            k if k.is_ident_candidate() => {
                !next.has_line_break_before() || self.ctx.contains(Context::STRICT)
            }
            _ => false,
        }
    }

    #[inline]
    fn is_async_function_start(&mut self) -> bool {
        if self.cur.is_escaped() {
            return false;
        }
        let next = self.peek_token();
        next.kind == TokenKind::Function && !next.has_line_break_before() && !next.is_escaped()
    }

    #[inline]
    fn is_import_expr_or_meta_start(&mut self) -> bool {
        if let Some((b, _)) = self.lexer.peek_ascii_byte() {
            return b == b'(' || b == b'.';
        }
        matches!(self.peek_token().kind, TokenKind::LParen | TokenKind::Dot)
    }

    #[inline]
    pub(crate) fn is_using_decl_start(&mut self) -> bool {
        if self.cur.is_escaped() {
            return false;
        }
        let next = self.peek_token();
        !next.has_line_break_before() && next.kind.is_ident_candidate()
    }

    #[inline]
    pub(crate) fn is_await_using_decl_start(&mut self) -> bool {
        if self.cur.is_escaped() {
            return false;
        }
        let cp = self.lexer.checkpoint();
        let t1 = self.lexer.next_token();
        let ok = if t1.kind == TokenKind::Using && !t1.has_line_break_before() && !t1.is_escaped() {
            let t2 = self.lexer.next_token();
            !t2.has_line_break_before() && t2.kind.is_ident_candidate()
        } else {
            false
        };
        self.lexer.restore(cp);
        ok
    }
}
