//! Binding patterns, assignment targets, and cover-grammar reinterpretation.

use swc_next_ecma_ast::*;

use crate::{config::ParserConfig, token::TokenKind};

use super::{Context, ParserImpl};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum PatCtx {
    Binding,
    Assignment,
}

impl<'a, C: ParserConfig, const IS_TS: bool, const IS_JSX: bool> ParserImpl<'a, C, IS_TS, IS_JSX> {
    /// Parses a binding pattern: `ident`, `[a, b = 1, ...c]`, `{ a, b: c = 1, ...d }`.
    pub(crate) fn parse_binding_pattern(&mut self) -> BindingPattern {
        match self.cur.kind {
            TokenKind::LBracket => BindingPattern::ArrayPattern(self.parse_array_binding_pattern()),
            TokenKind::LBrace => BindingPattern::ObjectPattern(self.parse_object_binding_pattern()),
            _ => BindingPattern::BindingIdentifier(self.parse_binding_ident()),
        }
    }

    /// Parses a binding pattern optionally followed by `= default_expr`.
    pub(crate) fn parse_binding_pattern_with_default(&mut self) -> BindingPattern {
        let pat = self.parse_binding_pattern();
        if self.eat(TokenKind::Eq) {
            let start = pat.span(&self.ast).start;
            let right = self.parse_assignment_expr();
            let end = right.span(&self.ast).end;
            self.ast
                .binding_pattern_assignment_pattern(Span::new(start, end), pat, right)
        } else {
            pat
        }
    }

    #[inline(never)]
    pub(crate) fn parse_array_binding_pattern(&mut self) -> ArrayPattern {
        let start = self.cur.start;
        self.bump(); // `[`
        let scratch_start = self.scratch.start();
        let mut rest = None;

        while !self.at(TokenKind::RBracket) && !self.at(TokenKind::Eof) {
            if self.eat(TokenKind::Comma) {
                self.scratch.push_opt(None::<BindingPattern>);
                continue;
            }
            if self.at(TokenKind::Spread) {
                let rest_start = self.cur.start;
                self.bump();
                let arg = self.parse_binding_pattern();
                let rest_end = arg.span(&self.ast).end;
                rest = Some(
                    self.ast
                        .binding_rest_element(Span::new(rest_start, rest_end), arg),
                );
                if self.at(TokenKind::Comma) {
                    self.error(
                        self.cur.span(),
                        "Rest element may not have a trailing comma",
                    );
                    self.bump();
                }
                break;
            }
            let elem = self.parse_binding_pattern_with_default();
            self.scratch.push_opt(Some(elem));
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }

        let end = self.cur.end;
        self.expect(TokenKind::RBracket);
        let elements = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            Option<BindingPattern>
        );
        self.ast
            .array_pattern(Span::new(start, end), elements, rest)
    }

    #[inline(never)]
    pub(crate) fn parse_object_binding_pattern(&mut self) -> ObjectPattern {
        let start = self.cur.start;
        self.bump(); // `{`
        let scratch_start = self.scratch.start();
        let mut rest = None;

        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            if self.at(TokenKind::Spread) {
                let rest_start = self.cur.start;
                self.bump();
                let arg = self.parse_binding_pattern();
                let rest_end = arg.span(&self.ast).end;
                rest = Some(
                    self.ast
                        .binding_rest_element(Span::new(rest_start, rest_end), arg),
                );
                if self.at(TokenKind::Comma) {
                    self.error(
                        self.cur.span(),
                        "Rest element may not have a trailing comma",
                    );
                    self.bump();
                }
                break;
            }
            let prop = self.parse_binding_property();
            self.scratch.push(prop);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }

        let end = self.cur.end;
        self.expect(TokenKind::RBrace);
        let props =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, BindingProperty);
        self.ast.object_pattern(Span::new(start, end), props, rest)
    }

    fn parse_binding_property(&mut self) -> BindingProperty {
        let prop_start = self.cur.start;
        let (key, computed, shorthand_ident) = if self.eat(TokenKind::LBracket) {
            let expr = self.parse_assignment_expr();
            self.expect(TokenKind::RBracket);
            (PropertyKey::Expr(expr), true, None)
        } else if self.cur.kind == TokenKind::Str {
            let tok = self.cur;
            let (value, raw) = self.string_value_and_raw(tok);
            self.bump();
            (
                self.ast
                    .property_key_expr_string_literal(tok.span(), value, raw),
                false,
                None,
            )
        } else if self.cur.kind.is_numeric_literal() {
            let expr = self.parse_numeric_or_bigint_literal();
            (PropertyKey::Expr(expr), false, None)
        } else {
            let tok = self.cur;
            let ident = self.parse_ident_name();
            (PropertyKey::IdentifierName(ident), false, Some(tok))
        };

        if self.eat(TokenKind::Colon) {
            let value = self.parse_binding_pattern_with_default();
            let end = value.span(&self.ast).end;
            self.ast
                .binding_property(Span::new(prop_start, end), key, value, false, computed)
        } else if let Some(tok) = shorthand_ident {
            let name = self.ident_utf8(tok);
            let mut value = self
                .ast
                .binding_pattern_binding_identifier(tok.span(), name);
            if self.eat(TokenKind::Eq) {
                let init = self.parse_assignment_expr();
                let end = init.span(&self.ast).end;
                value = self.ast.binding_pattern_assignment_pattern(
                    Span::new(tok.start, end),
                    value,
                    init,
                );
            }
            let end = value.span(&self.ast).end;
            self.ast
                .binding_property(Span::new(prop_start, end), key, value, true, false)
        } else {
            self.report_expected(TokenKind::Colon);
            let value = self.ast.binding_pattern_binding_identifier(
                Span::new(prop_start, self.prev_token_end),
                AstUtf8::EMPTY,
            );
            self.ast.binding_property(
                Span::new(prop_start, self.prev_token_end),
                key,
                value,
                false,
                computed,
            )
        }
    }

    // =========================================================================
    // Cover-Grammar Conversion (Expr -> AssignmentTarget / BindingPattern)
    // =========================================================================

    #[inline]
    pub(crate) fn expr_to_simple_assignment_target(
        &mut self,
        expr: Expr,
    ) -> SimpleAssignmentTarget {
        match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(id) => SimpleAssignmentTarget::IdentifierReference(id),
            ExprData::MemberExpression(m) => SimpleAssignmentTarget::MemberExpression(m),
            ExprData::ParenthesizedExpression(p) => {
                let inner = p.expression(&self.ast);
                self.expr_to_simple_assignment_target(inner)
            }
            ExprData::TsAsExpression(e) => SimpleAssignmentTarget::TsAsExpression(e),
            ExprData::TsSatisfiesExpression(e) => SimpleAssignmentTarget::TsSatisfiesExpression(e),
            ExprData::TsTypeAssertion(e) => SimpleAssignmentTarget::TsTypeAssertion(e),
            ExprData::TsNonNullExpression(e) => SimpleAssignmentTarget::TsNonNullExpression(e),
            _ => {
                self.error(expr.span(&self.ast), "Invalid assignment target");
                self.ast.simple_assignment_target_identifier_reference(
                    expr.span(&self.ast),
                    AstUtf8::EMPTY,
                )
            }
        }
    }

    #[inline]
    pub(crate) fn expr_to_assignment_target(&mut self, expr: Expr) -> AssignmentTarget {
        match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(id) => AssignmentTarget::SimpleAssignmentTarget(
                SimpleAssignmentTarget::IdentifierReference(id),
            ),
            ExprData::MemberExpression(m) => AssignmentTarget::SimpleAssignmentTarget(
                SimpleAssignmentTarget::MemberExpression(m),
            ),
            ExprData::ArrayExpression(arr) => AssignmentTarget::ArrayAssignmentTarget(
                self.convert_array_expr_to_pattern(arr, PatCtx::Assignment),
            ),
            ExprData::ObjectExpression(obj) => AssignmentTarget::ObjectAssignmentTarget(
                self.convert_object_expr_to_pattern(obj, PatCtx::Assignment),
            ),
            ExprData::ParenthesizedExpression(p) => {
                let inner = p.expression(&self.ast);
                let simple = self.expr_to_simple_assignment_target(inner);
                AssignmentTarget::SimpleAssignmentTarget(simple)
            }
            ExprData::TsAsExpression(e) => {
                AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::TsAsExpression(e))
            }
            ExprData::TsSatisfiesExpression(e) => AssignmentTarget::SimpleAssignmentTarget(
                SimpleAssignmentTarget::TsSatisfiesExpression(e),
            ),
            ExprData::TsTypeAssertion(e) => {
                AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::TsTypeAssertion(e))
            }
            ExprData::TsNonNullExpression(e) => AssignmentTarget::SimpleAssignmentTarget(
                SimpleAssignmentTarget::TsNonNullExpression(e),
            ),
            _ => {
                self.error(expr.span(&self.ast), "Invalid left-hand side in assignment");
                self.ast
                    .assignment_target_simple_assignment_target_identifier_reference(
                        expr.span(&self.ast),
                        AstUtf8::EMPTY,
                    )
            }
        }
    }

    pub(crate) fn expr_to_pattern(&mut self, expr: Expr, ctx: PatCtx) -> BindingPattern {
        match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(id) => {
                if ctx == PatCtx::Binding {
                    let span = id.span(&self.ast);
                    let name = id.name(&self.ast);
                    self.ast.binding_pattern_binding_identifier(span, name)
                } else {
                    BindingPattern::SimpleAssignmentTarget(
                        SimpleAssignmentTarget::IdentifierReference(id),
                    )
                }
            }
            ExprData::MemberExpression(m) if ctx == PatCtx::Assignment => {
                BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::MemberExpression(m))
            }
            ExprData::ArrayExpression(arr) => {
                BindingPattern::ArrayPattern(self.convert_array_expr_to_pattern(arr, ctx))
            }
            ExprData::ObjectExpression(obj) => {
                BindingPattern::ObjectPattern(self.convert_object_expr_to_pattern(obj, ctx))
            }
            ExprData::AssignmentExpression(assign)
                if assign.operator(&self.ast) == AssignmentOperator::Assign =>
            {
                let span = assign.span(&self.ast);
                let left = self.assignment_target_to_pattern(assign.left(&self.ast), ctx);
                let right = assign.right(&self.ast);
                self.ast
                    .binding_pattern_assignment_pattern(span, left, right)
            }
            ExprData::ParenthesizedExpression(p) if ctx == PatCtx::Assignment => {
                let inner = p.expression(&self.ast);
                let simple = self.expr_to_simple_assignment_target(inner);
                BindingPattern::SimpleAssignmentTarget(simple)
            }
            _ => {
                self.error(expr.span(&self.ast), "Invalid destructuring target");
                self.ast
                    .binding_pattern_binding_identifier(expr.span(&self.ast), AstUtf8::EMPTY)
            }
        }
    }

    fn assignment_target_to_pattern(
        &mut self,
        target: AssignmentTarget,
        ctx: PatCtx,
    ) -> BindingPattern {
        if ctx == PatCtx::Assignment {
            return match self.ast.assignment_target_data(target) {
                AssignmentTargetData::SimpleAssignmentTarget(s) => {
                    BindingPattern::SimpleAssignmentTarget(s)
                }
                AssignmentTargetData::ArrayAssignmentTarget(a) => BindingPattern::ArrayPattern(a),
                AssignmentTargetData::ObjectAssignmentTarget(o) => BindingPattern::ObjectPattern(o),
            };
        }
        match self.ast.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(s) => {
                match self.ast.simple_assignment_target_data(s) {
                    SimpleAssignmentTargetData::IdentifierReference(id) => {
                        let span = id.span(&self.ast);
                        let name = id.name(&self.ast);
                        self.ast.binding_pattern_binding_identifier(span, name)
                    }
                    _ => {
                        self.error(target.span(&self.ast), "Invalid binding pattern");
                        self.ast.binding_pattern_binding_identifier(
                            target.span(&self.ast),
                            AstUtf8::EMPTY,
                        )
                    }
                }
            }
            AssignmentTargetData::ArrayAssignmentTarget(a) => self.rebind_array_pattern(a),
            AssignmentTargetData::ObjectAssignmentTarget(o) => self.rebind_object_pattern(o),
        }
    }

    fn rebind_array_pattern(&mut self, arr: ArrayPattern) -> BindingPattern {
        let span = arr.span(&self.ast);
        let elems_range = arr.elements(&self.ast);
        let old_rest = arr.rest(&self.ast);
        let len = elems_range.len();
        let scratch_start = self.scratch.start();
        for i in 0..len {
            let elem = elems_range.get_node(&self.ast, i).flatten();
            let rebound = elem.map(|p| self.rebind_pattern(p));
            self.scratch.push_opt(rebound);
        }
        let rest = old_rest.map(|r| {
            let rspan = r.span(&self.ast);
            let arg = self.rebind_pattern(r.argument(&self.ast));
            self.ast.binding_rest_element(rspan, arg)
        });
        let elements = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            Option<BindingPattern>
        );
        self.ast.binding_pattern_array_pattern(span, elements, rest)
    }

    fn rebind_object_pattern(&mut self, obj: ObjectPattern) -> BindingPattern {
        let span = obj.span(&self.ast);
        let props_range = obj.properties(&self.ast);
        let old_rest = obj.rest(&self.ast);
        let len = props_range.len();
        let scratch_start = self.scratch.start();
        for i in 0..len {
            let prop = props_range.get_node(&self.ast, i).unwrap();
            let pspan = prop.span(&self.ast);
            let key = prop.key(&self.ast);
            let val = self.rebind_pattern(prop.value(&self.ast));
            let shorthand = prop.shorthand(&self.ast);
            let computed = prop.computed(&self.ast);
            let np = self
                .ast
                .binding_property(pspan, key, val, shorthand, computed);
            self.scratch.push(np);
        }
        let rest = old_rest.map(|r| {
            let rspan = r.span(&self.ast);
            let arg = self.rebind_pattern(r.argument(&self.ast));
            self.ast.binding_rest_element(rspan, arg)
        });
        let props =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, BindingProperty);
        self.ast.binding_pattern_object_pattern(span, props, rest)
    }

    fn rebind_pattern(&mut self, pat: BindingPattern) -> BindingPattern {
        match self.ast.binding_pattern_data(pat) {
            BindingPatternData::BindingIdentifier(_) => pat,
            BindingPatternData::SimpleAssignmentTarget(s) => {
                if let SimpleAssignmentTargetData::IdentifierReference(id) =
                    self.ast.simple_assignment_target_data(s)
                {
                    let span = id.span(&self.ast);
                    let name = id.name(&self.ast);
                    return self.ast.binding_pattern_binding_identifier(span, name);
                }
                self.error(pat.span(&self.ast), "Invalid binding pattern");
                self.ast
                    .binding_pattern_binding_identifier(pat.span(&self.ast), AstUtf8::EMPTY)
            }
            BindingPatternData::ArrayPattern(a) => self.rebind_array_pattern(a),
            BindingPatternData::ObjectPattern(o) => self.rebind_object_pattern(o),
            BindingPatternData::AssignmentPattern(ap) => {
                let span = ap.span(&self.ast);
                let left = self.rebind_pattern(ap.left(&self.ast));
                let right = ap.right(&self.ast);
                self.ast
                    .binding_pattern_assignment_pattern(span, left, right)
            }
            _ => {
                self.error(pat.span(&self.ast), "Invalid binding pattern");
                self.ast
                    .binding_pattern_binding_identifier(pat.span(&self.ast), AstUtf8::EMPTY)
            }
        }
    }

    pub(crate) fn convert_array_expr_to_pattern(
        &mut self,
        arr: ArrayExpression,
        ctx: PatCtx,
    ) -> ArrayPattern {
        let span = arr.span(&self.ast);
        let elems = arr.elements(&self.ast);
        let len = elems.len();
        let scratch_start = self.scratch.start();
        let mut rest = None;

        for i in 0..len {
            let Some(item) = elems.get_node(&self.ast, i).flatten() else {
                self.scratch.push_opt(None::<BindingPattern>);
                continue;
            };
            match self.ast.argument_data(item) {
                ArgumentData::SpreadElement(spread) => {
                    if let Some(comma) = self.cover.take_trailing_comma(spread.node_id()) {
                        self.error(comma, "Rest element may not have a trailing comma");
                    }
                    let arg = self.expr_to_pattern(spread.argument(&self.ast), ctx);
                    let rest_el = self.ast.binding_rest_element(spread.span(&self.ast), arg);
                    if i + 1 == len {
                        rest = Some(rest_el);
                    } else {
                        self.error(spread.span(&self.ast), "Rest element must be last element");
                    }
                }
                ArgumentData::Expr(expr) => {
                    let pat = self.expr_to_pattern(expr, ctx);
                    self.scratch.push_opt(Some(pat));
                }
            }
        }

        let elements = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            Option<BindingPattern>
        );
        self.ast.array_pattern(span, elements, rest)
    }

    pub(crate) fn convert_object_expr_to_pattern(
        &mut self,
        obj: ObjectExpression,
        ctx: PatCtx,
    ) -> ObjectPattern {
        let span = obj.span(&self.ast);
        let props = obj.properties(&self.ast);
        let len = props.len();
        let scratch_start = self.scratch.start();
        let mut rest = None;

        for i in 0..len {
            let item = props.get_node(&self.ast, i).unwrap();
            match self.ast.object_property_kind_data(item) {
                ObjectPropertyKindData::ObjectProperty(prop) => {
                    if prop.method(&self.ast) || prop.kind(&self.ast) != PropertyKind::Init {
                        self.error(
                            prop.span(&self.ast),
                            "Method or accessor cannot appear in destructuring pattern",
                        );
                        continue;
                    }
                    self.cover.consume_init_shorthand(prop.node_id());
                    let pspan = prop.span(&self.ast);
                    let key = prop.key(&self.ast);
                    let shorthand = prop.shorthand(&self.ast);
                    let computed = prop.computed(&self.ast);
                    let val = self.expr_to_pattern(prop.value(&self.ast), ctx);
                    let bp = self
                        .ast
                        .binding_property(pspan, key, val, shorthand, computed);
                    self.scratch.push(bp);
                }
                ObjectPropertyKindData::SpreadElement(spread) => {
                    if let Some(comma) = self.cover.take_trailing_comma(spread.node_id()) {
                        self.error(comma, "Rest element may not have a trailing comma");
                    }
                    let arg = self.expr_to_pattern(spread.argument(&self.ast), ctx);
                    let rest_el = self.ast.binding_rest_element(spread.span(&self.ast), arg);
                    if i + 1 == len {
                        rest = Some(rest_el);
                    } else {
                        self.error(spread.span(&self.ast), "Rest element must be last element");
                    }
                }
            }
        }

        let properties =
            crate::parser::finish_scratch!(self.scratch, scratch_start, self.ast, BindingProperty);
        self.ast.object_pattern(span, properties, rest)
    }

    /// Converts a `BindingPattern` to a `FormalParameterPattern` (splitting off
    /// any top-level `AssignmentPattern` into `(pattern, initializer)`).
    pub(crate) fn split_formal_param_pattern(
        &mut self,
        pat: BindingPattern,
    ) -> (FormalParameterPattern, Option<Expr>) {
        match self.ast.binding_pattern_data(pat) {
            BindingPatternData::AssignmentPattern(ap) => {
                let left = ap.left(&self.ast);
                let right = ap.right(&self.ast);
                let (fp, _) = self.split_formal_param_pattern(left);
                (fp, Some(right))
            }
            BindingPatternData::BindingIdentifier(id) => {
                (FormalParameterPattern::BindingIdentifier(id), None)
            }
            BindingPatternData::ArrayPattern(a) => (FormalParameterPattern::ArrayPattern(a), None),
            BindingPatternData::ObjectPattern(o) => {
                (FormalParameterPattern::ObjectPattern(o), None)
            }
            _ => {
                self.error(pat.span(&self.ast), "Invalid parameter pattern");
                let id = self
                    .ast
                    .binding_identifier(pat.span(&self.ast), AstUtf8::EMPTY);
                (FormalParameterPattern::BindingIdentifier(id), None)
            }
        }
    }

    /// Parses a binding pattern for a `for` loop or arrow parameter, returning
    /// `FormalParameters` from a parenthesized expression cover `(a, b = 1, ...c)`.
    pub(crate) fn args_to_formal_parameters(
        &mut self,
        args: SubRange<Argument>,
        span: Span,
    ) -> FormalParameters {
        let len = args.len();
        let scratch_start = self.scratch.start();
        let mut rest = None;

        for i in 0..len {
            let item = args.get_node(&self.ast, i).unwrap();
            match self.ast.argument_data(item) {
                ArgumentData::SpreadElement(spread) => {
                    if let Some(comma) = self.cover.take_trailing_comma(spread.node_id()) {
                        self.error(comma, "Rest parameter may not have a trailing comma");
                    }
                    let pat = self.expr_to_pattern(spread.argument(&self.ast), PatCtx::Binding);
                    let (fp, init) = self.split_formal_param_pattern(pat);
                    if init.is_some() {
                        self.error(
                            spread.span(&self.ast),
                            "Rest parameter cannot have an initializer",
                        );
                    }
                    let r = self.ast.formal_parameter_rest(
                        spread.span(&self.ast),
                        SubRange::empty(),
                        fp,
                        None,
                    );
                    if i + 1 == len {
                        rest = Some(r);
                    } else {
                        self.error(spread.span(&self.ast), "Rest parameter must be last");
                    }
                }
                ArgumentData::Expr(expr) => {
                    let es = expr.span(&self.ast);
                    let pat = self.expr_to_pattern(expr, PatCtx::Binding);
                    let (fp, init) = self.split_formal_param_pattern(pat);
                    let param = self.ast.formal_parameter_item_formal_parameter(
                        es,
                        SubRange::empty(),
                        fp,
                        None,
                        init,
                        false,
                    );
                    self.scratch.push(param);
                }
            }
        }

        let items = crate::parser::finish_scratch!(
            self.scratch,
            scratch_start,
            self.ast,
            FormalParameterItem
        );
        self.ast.formal_parameters(
            span,
            items,
            rest,
            FormalParameterKind::ArrowFormalParameters,
        )
    }

    /// Helper to convert a `Context` for inside a function.
    #[allow(dead_code)]
    #[inline(always)]
    pub(crate) fn with_ctx<R>(&mut self, next: Context, f: impl FnOnce(&mut Self) -> R) -> R {
        let prev = self.ctx;
        self.ctx = next;
        let r = f(self);
        self.ctx = prev;
        r
    }
}
