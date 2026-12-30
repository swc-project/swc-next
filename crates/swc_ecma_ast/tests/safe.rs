#![cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
#![deny(unsafe_code)]

use std::collections::HashMap;

use swc_next_allocator::{Allocator, vec::ArenaVec};
use swc_next_ecma_ast::{
    Argument, ArgumentData, Ast, AstCtx, BinaryOperator, BindingIdentifier, CallExpression,
    CloneIn, CloneInto, Comment, CommentKind, DUMMY_SP, DeclData, Expr, ExprData, GetSpan,
    IdentifierReference, ImportDeclaration, ImportDeclarationSpecifierData, ImportOrExportKind,
    ModuleExportNameData, NodeId, NodeKind, NodeKindData, NodeKindSet, PropertyKeyData, SetSpan,
    Span, Stmt, StmtData, StringLiteral, SubRange, Traverse, TraverseAction, TraverseCtx,
    TraverseMut, TraverseMutCtx, TraverseMutWith, TraverseWith, VariableDeclarator, VariableKind,
    Visit, VisitMut, VisitMutWith, VisitWith, WalkAction, WalkFilter, WalkOutcome, WalkVisitor,
    brand::guard,
    ffi::ast::{BorrowedAst, buffer_size, deserialize_from, serialize_into},
};

fn str_lit<B>(ast: &mut Ast<'_, B>, text: &str) -> StringLiteral<B> {
    let value = ast.add_utf8(text);
    let raw = ast.add_utf8(&format!("\"{text}\""));
    ast.string_literal(DUMMY_SP, value.into(), raw)
}

fn num_expr<B>(ast: &mut Ast<'_, B>, value: f64) -> Expr<B> {
    ast.expr_numeric_literal(DUMMY_SP, value, None)
}

fn ident_expr<B>(ast: &mut Ast<'_, B>, name: &str) -> Expr<B> {
    let name = ast.add_utf8(name);
    ast.expr_identifier_reference(DUMMY_SP, name)
}

fn const_decl<B>(ast: &mut Ast<'_, B>, name: &str, init: Expr<B>) -> Stmt<B> {
    let name = ast.add_utf8(name);
    let id = ast.binding_pattern_binding_identifier(DUMMY_SP, name);
    let declarator = ast.variable_declarator(DUMMY_SP, id, None, Some(init), false);
    let declarators = ast.add_sub_range([declarator]);
    ast.stmt_decl_variable_declaration(DUMMY_SP, VariableKind::Const, declarators, false)
}

fn first_declarator<B>(ast: &Ast<'_, B>, stmt: Stmt<B>) -> VariableDeclarator<B> {
    let decl = stmt.as_declaration(ast).unwrap();
    let var = decl.as_variable_declaration(ast).unwrap();
    var.declarators(ast).get_node(ast, 0).unwrap()
}

fn first_binding_id<B>(ast: &Ast<'_, B>, stmt: Stmt<B>) -> BindingIdentifier<B> {
    first_declarator(ast, stmt)
        .id(ast)
        .as_binding_identifier(ast)
        .unwrap()
}

#[test]
fn tagged_template_metadata() {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        let tag = ident_expr(ast, "tag");
        let text = ast.add_utf8("text");
        let tail = ast.template_element(DUMMY_SP, text.into(), text, true, false);
        let quasis = ast.add_sub_range([tail]);
        let quasi = ast.template_literal(DUMMY_SP, quasis, SubRange::empty());
        let tagged = ast.tagged_template_expression(DUMMY_SP, tag, None, quasi);
        assert!(!tagged.pure(ast));

        tagged.set_pure(ast, true);
        let cloned = tagged.clone_in(ast);
        assert!(cloned.pure(ast));

        let mut dst = AstCtx::new("", &allocator);
        dst.with_mut(|dst| {
            let cloned = tagged.clone_into_ast(ast, dst);
            assert!(cloned.pure(dst));
        });
    });
}

/// Verifies read-only `Traverse` inspection with custom state.
///
/// Represents:
/// ```js
/// import { foo as bar } from "pkg";
/// console.log(bar, 1);
/// ```
/// Collects import bindings and member call expressions without `unsafe`.
#[test]
fn collect_imports_and_calls() {
    #[derive(Default)]
    struct Report<'a> {
        imports: Vec<(&'a str, Vec<(&'a str, &'a str)>)>,
        member_calls: Vec<(&'a str, &'a str)>,
    }

    struct Analyzer;
    impl<'a, B> Traverse<'a, Report<'a>, B> for Analyzer {
        fn enter_import_declaration(
            &mut self,
            node: ImportDeclaration<B>,
            ctx: &mut TraverseCtx<'_, 'a, Report<'a>, B>,
        ) {
            let source = ctx
                .ast
                .get_wtf8(node.source(ctx.ast).value(ctx.ast))
                .as_str()
                .unwrap();
            let mut bindings = Vec::new();
            for slot in node.specifiers(ctx.ast).iter() {
                let spec = ctx.ast.get_node_in_sub_range(slot);
                if let ImportDeclarationSpecifierData::ImportSpecifier(s) =
                    ctx.ast.import_declaration_specifier_data(spec)
                {
                    let imported = match ctx.ast.module_export_name_data(s.imported(ctx.ast)) {
                        ModuleExportNameData::IdentifierName(id) => {
                            ctx.ast.get_utf8(id.name(ctx.ast))
                        }
                        ModuleExportNameData::StringLiteral(lit) => {
                            ctx.ast.get_wtf8(lit.value(ctx.ast)).as_str().unwrap()
                        }
                    };
                    let local = ctx.ast.get_utf8(s.local(ctx.ast).name(ctx.ast));
                    bindings.push((imported, local));
                }
            }
            ctx.state.imports.push((source, bindings));
        }

        fn enter_call_expression(
            &mut self,
            node: CallExpression<B>,
            ctx: &mut TraverseCtx<'_, 'a, Report<'a>, B>,
        ) {
            let Some(member) = node.callee(ctx.ast).as_member_expression(ctx.ast) else {
                return;
            };
            if let (ExprData::IdentifierReference(obj), PropertyKeyData::IdentifierName(prop)) = (
                ctx.ast.expr_data(member.object(ctx.ast)),
                ctx.ast.property_key_data(member.property(ctx.ast)),
            ) {
                ctx.state.member_calls.push((
                    ctx.ast.get_utf8(obj.name(ctx.ast)),
                    ctx.ast.get_utf8(prop.name(ctx.ast)),
                ));
            }
        }
    }

    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        // import { foo as bar } from "pkg";
        let foo = ast.add_utf8("foo");
        let imported = ast.module_export_name_identifier_name(DUMMY_SP, foo);
        let bar = ast.add_utf8("bar");
        let local = ast.binding_identifier(DUMMY_SP, bar);
        let spec = ast.import_declaration_specifier_import_specifier(
            DUMMY_SP,
            imported,
            local,
            ImportOrExportKind::Value,
        );
        let specs = ast.add_sub_range([spec]);
        let source = str_lit(ast, "pkg");
        let import_stmt = ast.stmt_import_declaration(
            DUMMY_SP,
            specs,
            source,
            SubRange::empty(),
            None,
            ImportOrExportKind::Value,
        );

        // console.log(bar, 1);
        let console = ident_expr(ast, "console");
        let log_name = ast.add_utf8("log");
        let log = ast.property_key_identifier_name(DUMMY_SP, log_name);
        let callee = ast.expr_member_expression(DUMMY_SP, console, log, false, false);
        let arg0 = ast.argument_expr_identifier_reference(DUMMY_SP, bar);
        let arg1 = ast.argument_expr_numeric_literal(DUMMY_SP, 1.0, None);
        let args = ast.add_sub_range([arg0, arg1]);
        let call = ast.expr_call_expression(DUMMY_SP, callee, None, args, false);
        let call_stmt = ast.stmt_expression_statement(DUMMY_SP, call);

        let body = ast.add_sub_range([import_stmt, call_stmt]);
        let program = ast.program(DUMMY_SP, SubRange::empty(), body, None);
        ast.set_root_program(program);
    });

    let report = ctx.with(|ast| {
        let mut tctx = TraverseCtx::new(ast, Report::default());
        ast.root_program().traverse_with(&mut Analyzer, &mut tctx);
        tctx.state
    });
    assert_eq!(report.imports, [("pkg", vec![("foo", "bar")])]);
    assert_eq!(report.member_calls, [("console", "log")]);
}

/// Verifies bottom-up `TraverseMut` expression replacement (`ReplaceSkip`).
///
/// Folds:
/// ```js
/// (1 + 2) + 3; // -> 6;
/// ```
#[test]
fn constant_folding() {
    struct FoldNumbers;
    impl<'a, B> TraverseMut<'a, usize, B> for FoldNumbers {
        fn exit_expr(
            &mut self,
            node: Expr<B>,
            ctx: &mut TraverseMutCtx<'_, 'a, usize, B>,
        ) -> TraverseAction<Expr<B>> {
            let ExprData::BinaryExpression(bin) = ctx.ast.expr_data(node) else {
                return TraverseAction::Continue;
            };
            if bin.operator(ctx.ast) != BinaryOperator::Add {
                return TraverseAction::Continue;
            }
            let (Some(left), Some(right)) = (
                bin.left(ctx.ast).as_numeric_literal(ctx.ast),
                bin.right(ctx.ast).as_numeric_literal(ctx.ast),
            ) else {
                return TraverseAction::Continue;
            };
            let folded = left.value(ctx.ast) + right.value(ctx.ast);
            ctx.state += 1;
            TraverseAction::ReplaceSkip(num_expr(ctx.ast, folded))
        }
    }

    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        // (1 + 2) + 3;
        let one = num_expr(ast, 1.0);
        let two = num_expr(ast, 2.0);
        let inner = ast.expr_binary_expression(DUMMY_SP, one, two, BinaryOperator::Add);
        let three = num_expr(ast, 3.0);
        let outer = ast.expr_binary_expression(DUMMY_SP, inner, three, BinaryOperator::Add);
        let stmt = ast.stmt_expression_statement(DUMMY_SP, outer);
        let body = ast.add_sub_range([stmt]);
        let program = ast.program(DUMMY_SP, SubRange::empty(), body, None);
        ast.set_root_program(program);
    });

    let folds = ctx.with_mut(|ast| {
        let program = ast.root_program();
        let mut tctx = TraverseMutCtx::new(ast, 0usize);
        let action = program.traverse_mut_with(&mut FoldNumbers, &mut tctx);
        assert_eq!(action, TraverseAction::Continue);
        tctx.state
    });
    assert_eq!(folds, 2);

    ctx.with(|ast| {
        let stmt = ast.root_program().body(ast).get_node(ast, 0).unwrap();
        let es = stmt.as_expression_statement(ast).unwrap();
        let num = es.expression(ast).as_numeric_literal(ast).unwrap();
        assert_eq!(num.value(ast), 6.0);
    });
}

/// Verifies the entered/left nodes, skipped subtrees, source order, and early
/// exit of `Ast::walk` and its helpers.
///
/// Represents:
/// ```js
/// let [x, ...rest]: any = (f(a, [, b]), c);
/// ```
#[test]
fn walk() {
    const IDENTIFIERS: WalkFilter =
        WalkFilter::js_kinds(&[NodeKind::BindingIdentifier, NodeKind::IdentifierReference]);
    const WITHOUT_ARRAYS: WalkFilter = IDENTIFIERS.skip(&[NodeKind::ArrayExpression]);
    const TYPES_SKIPPED: WalkFilter = WalkFilter::js_kinds(&[NodeKind::TsAnyKeyword]);
    const TYPES_INCLUDED: WalkFilter = WalkFilter::kinds(&[NodeKind::TsAnyKeyword]);

    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        let [f, a, b, c] = ["f", "a", "b", "c"].map(|name| ident_expr(ast, name));
        let elements = ast.add_sub_range([None, Some(Argument::Expr(b))]);
        let array = ast.expr_array_expression(DUMMY_SP, elements);
        let arguments = ast.add_sub_range([Argument::Expr(a), Argument::Expr(array)]);
        let call = ast.expr_call_expression(DUMMY_SP, f, None, arguments, false);
        let expressions = ast.add_sub_range([call, c]);
        let init = ast.expr_sequence_expression(DUMMY_SP, expressions);
        let x_name = ast.add_utf8("x");
        let x = ast.binding_pattern_binding_identifier(DUMMY_SP, x_name);
        let rest_name = ast.add_utf8("rest");
        let rest_id = ast.binding_pattern_binding_identifier(DUMMY_SP, rest_name);
        let rest = ast.binding_rest_element(DUMMY_SP, rest_id);
        let pat_elems = ast.add_sub_range([Some(x)]);
        let id = ast.binding_pattern_array_pattern(DUMMY_SP, pat_elems, Some(rest));
        let any = ast.ts_type_ts_any_keyword(DUMMY_SP);
        let any = ast.ts_type_annotation(DUMMY_SP, any);
        let declarator = ast.variable_declarator(DUMMY_SP, id, Some(any), Some(init), false);

        let names = |filter: &WalkFilter, last: &str| {
            let mut names = Vec::new();
            let outcome = ast.walk(declarator, filter, |node| {
                let name = match node {
                    NodeKindData::BindingIdentifier(binding) => binding.name(ast),
                    NodeKindData::IdentifierReference(reference) => reference.name(ast),
                    _ => unreachable!(),
                };
                names.push(ast.get_utf8(name));
                if names.last() == Some(&last) {
                    WalkAction::Stop
                } else {
                    WalkAction::Continue
                }
            });
            (names.join(" "), outcome)
        };
        assert_eq!(
            names(&IDENTIFIERS, ""),
            ("x rest f a b c".into(), WalkOutcome::Completed)
        );
        assert_eq!(
            names(&IDENTIFIERS, "a"),
            ("x rest f a".into(), WalkOutcome::Stopped)
        );
        assert_eq!(
            names(&WITHOUT_ARRAYS, ""),
            ("x rest f a c".into(), WalkOutcome::Completed)
        );

        assert!(!ast.has_node(declarator, &TYPES_SKIPPED));
        assert!(ast.has_node(declarator, &TYPES_INCLUDED));

        assert!(ast.any_node(declarator, &IDENTIFIERS, |node| {
            matches!(node, NodeKindData::IdentifierReference(r) if ast.get_utf8(r.name(ast)) == "b")
        }));
        let mut all_names = Vec::new();
        ast.for_each_node(declarator, &IDENTIFIERS, |node| {
            let name = match node {
                NodeKindData::BindingIdentifier(binding) => binding.name(ast),
                NodeKindData::IdentifierReference(reference) => reference.name(ast),
                _ => unreachable!(),
            };
            all_names.push(ast.get_utf8(name));
        });
        assert_eq!(all_names, ["x", "rest", "f", "a", "b", "c"]);

        let calls = WalkFilter::js_kinds(&[NodeKind::CallExpression]);
        assert!(ast.has_node(call, &calls));

        struct StopVisitor;
        impl<B> WalkVisitor<B> for StopVisitor {
            fn enter(&mut self, _node: NodeKindData<B>) -> WalkAction {
                WalkAction::Stop
            }
        }
        assert_eq!(
            ast.walk_descendants_with(call, &calls, &mut StopVisitor),
            WalkOutcome::Completed
        );

        // Verify paired enter/leave callbacks unwind cleanly on descendant Stop.
        struct Trace<'a, 'b, B> {
            ast: &'b Ast<'a, B>,
            events: Vec<String>,
        }
        impl<B> WalkVisitor<B> for Trace<'_, '_, B> {
            fn enter(&mut self, node: NodeKindData<B>) -> WalkAction {
                match node {
                    NodeKindData::CallExpression(_) => {
                        self.events.push("enter:call".into());
                        WalkAction::Continue
                    }
                    NodeKindData::IdentifierReference(r) => {
                        let name = self.ast.get_utf8(r.name(self.ast));
                        self.events.push(format!("ident:{name}"));
                        if name == "a" {
                            WalkAction::Stop
                        } else {
                            WalkAction::Continue
                        }
                    }
                    _ => WalkAction::Continue,
                }
            }

            fn leave(&mut self, node: NodeKindData<B>) {
                if matches!(node, NodeKindData::CallExpression(_)) {
                    self.events.push("leave:call".into());
                }
            }
        }
        const TRACE: WalkFilter =
            WalkFilter::js_kinds(&[NodeKind::CallExpression, NodeKind::IdentifierReference])
                .leave(&[NodeKind::CallExpression]);
        let mut trace = Trace {
            ast,
            events: Vec::new(),
        };
        assert_eq!(
            ast.walk_with(declarator, &TRACE, &mut trace),
            WalkOutcome::Stopped
        );
        assert_eq!(
            trace.events,
            ["enter:call", "ident:f", "ident:a", "leave:call"]
        );

        // Verify NodeKindSet bitset operations.
        assert!(NodeKindSet::EMPTY.is_empty());
        assert!(!NodeKindSet::ALL.is_empty());
        let two = NodeKindSet::of(&[NodeKind::CallExpression, NodeKind::NewExpression]);
        assert_eq!(
            two.without(NodeKind::CallExpression),
            NodeKindSet::of(&[NodeKind::NewExpression])
        );
        assert_eq!(two.intersection(NodeKindSet::EXPRS), two);
        assert_eq!(
            two.difference(NodeKindSet::of(&[NodeKind::NewExpression])),
            NodeKindSet::of(&[NodeKind::CallExpression])
        );
        assert_eq!(
            NodeKindSet::ALL.difference(NodeKindSet::ALL),
            NodeKindSet::EMPTY
        );
    });
}

/// Verifies that `Ast::walk` matches `Visit` pre-order on `Partial` layouts
/// whose inline `w0` child comes after spilled `extra_data` fields.
#[test]
fn walk_matches_visit_order() {
    struct VisitOrder<'a, 'b, B> {
        ast: &'b Ast<'a, B>,
        order: Vec<NodeId<B>>,
    }
    impl<'a, B> Visit<'a, B> for VisitOrder<'a, '_, B> {
        fn ast(&self) -> &Ast<'a, B> {
            self.ast
        }

        fn enter_node(&mut self, node: NodeKindData<B>) {
            self.order.push(node.node_id());
        }
    }

    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        let dec_expr = ident_expr(ast, "dec");
        let dec = ast.decorator(DUMMY_SP, dec_expr);
        let class_decs = ast.add_sub_range([dec]);
        let class_name = ast.add_utf8("C");
        let class_id = ast.binding_identifier(DUMMY_SP, class_name);
        let super_expr = ident_expr(ast, "Base");
        let body_elems = ast.add_sub_range::<swc_next_ecma_ast::ClassElement<_>, _>([]);
        let class_body = ast.class_body(DUMMY_SP, body_elems);
        let no_impls = ast.add_sub_range([]);
        let class = ast.class(
            DUMMY_SP,
            swc_next_ecma_ast::ClassType::ClassDeclaration,
            class_decs,
            Some(class_id),
            None,
            Some(super_expr),
            None,
            no_impls,
            class_body,
            false,
            false,
        );
        let class_stmt = Stmt::Declaration(swc_next_ecma_ast::Decl::Class(class));

        let a_name = ast.add_utf8("a");
        let a_pat = ast.formal_parameter_pattern_binding_identifier(DUMMY_SP, a_name);
        let p_dec_expr = ident_expr(ast, "pdec");
        let p_dec = ast.decorator(DUMMY_SP, p_dec_expr);
        let p_decs = ast.add_sub_range([p_dec]);
        let p_init = ident_expr(ast, "init");
        let param = ast.formal_parameter_item_formal_parameter(
            DUMMY_SP,
            p_decs,
            a_pat,
            None,
            Some(p_init),
            false,
        );
        let rest_name = ast.add_utf8("r");
        let rest_pat = ast.formal_parameter_pattern_binding_identifier(DUMMY_SP, rest_name);
        let r_dec_expr = ident_expr(ast, "rdec");
        let r_dec = ast.decorator(DUMMY_SP, r_dec_expr);
        let r_decs = ast.add_sub_range([r_dec]);
        let rest_param = ast.formal_parameter_rest(DUMMY_SP, r_decs, rest_pat, None);
        let items = ast.add_sub_range([param]);
        let params = ast.formal_parameters(
            DUMMY_SP,
            items,
            Some(rest_param),
            swc_next_ecma_ast::FormalParameterKind::FormalParameters,
        );
        let fn_dirs = ast.add_sub_range([]);
        let fn_stmts = ast.add_sub_range([]);
        let fn_body = ast.function_body(DUMMY_SP, fn_dirs, fn_stmts);
        let func = ast.function(
            DUMMY_SP,
            swc_next_ecma_ast::FunctionType::FunctionDeclaration,
            None,
            None,
            None,
            params,
            None,
            fn_body,
            false,
            false,
        );
        let fn_stmt = Stmt::Declaration(swc_next_ecma_ast::Decl::Function(func));

        let hb_val = ast.add_utf8("/usr/bin/env node");
        let hashbang = ast.hashbang(DUMMY_SP, hb_val);
        let stmts = ast.add_sub_range([class_stmt, fn_stmt]);
        let prog_dirs = ast.add_sub_range([]);
        let program = ast.program(DUMMY_SP, prog_dirs, stmts, Some(hashbang));

        let mut visit_order = VisitOrder {
            ast,
            order: Vec::new(),
        };
        program.visit_with(&mut visit_order);

        const ALL: WalkFilter = WalkFilter::new(NodeKindSet::ALL);
        let mut walk_order = Vec::new();
        ast.for_each_node(program, &ALL, |node| walk_order.push(node.node_id()));

        assert_eq!(walk_order, visit_order.order);
    });
}

/// Verifies `Visit` and `VisitMut` in-place property mutation.
///
/// Renames identifiers in:
/// ```js
/// old + keep // -> new + keep
/// ```
#[test]
fn visit_and_visit_mut_rename_identifiers() {
    struct CollectIdents<'b, 'a, B> {
        ast: &'b Ast<'a, B>,
        names: Vec<&'a str>,
    }

    impl<'a, B> Visit<'a, B> for CollectIdents<'_, 'a, B> {
        fn ast(&self) -> &Ast<'a, B> {
            self.ast
        }

        fn visit_identifier_reference(&mut self, node: IdentifierReference<B>) {
            self.names.push(self.ast.get_utf8(node.name(self.ast)));
        }
    }

    struct RenameIdent<'b, 'a, B> {
        ast: &'b mut Ast<'a, B>,
        from: &'static str,
        to: &'static str,
    }

    impl<'a, B> VisitMut<'a, B> for RenameIdent<'_, 'a, B> {
        fn ast(&mut self) -> &mut Ast<'a, B> {
            self.ast
        }

        fn visit_mut_identifier_reference(
            &mut self,
            node: IdentifierReference<B>,
        ) -> Option<IdentifierReference<B>> {
            if self.ast.get_utf8(node.name(self.ast)) == self.from {
                let renamed = self.ast.add_utf8(self.to);
                node.set_name(self.ast, renamed);
            }
            None
        }
    }

    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        let a = ident_expr(ast, "old");
        let b = ident_expr(ast, "keep");
        let bin = ast.expr_binary_expression(DUMMY_SP, a, b, BinaryOperator::Add);
        ast.set_root_expression(bin);
    });

    ctx.with_mut(|ast| {
        let root = ast.root_expression();
        let mut renamer = RenameIdent {
            ast,
            from: "old",
            to: "new",
        };
        root.visit_mut_with(&mut renamer);
    });

    let names = ctx.with(|ast| {
        let mut collector = CollectIdents {
            ast,
            names: Vec::new(),
        };
        ast.root_expression().visit_with(&mut collector);
        collector.names
    });
    assert_eq!(names, ["new", "keep"]);
}

/// Verifies structural AST rewriting: directives, empty-statement filtering,
/// in-place `SubRange::replace_slot` on sparse array holes, `CloneIn`, and `SetSpan`.
///
/// Transforms:
/// ```js
/// const a = [1, , null]; ;
/// ```
/// into:
/// ```js
/// "use strict";
/// const a = [1, 2, null];
/// const b = [1, 2, null];
/// ```
#[test]
fn rewrite_statements_and_clone() {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);

    ctx.with_mut(|ast| {
        // const a = [1, , null]; ;
        let one = ast.argument_expr_numeric_literal(DUMMY_SP, 1.0, None);
        let null = ast.argument_expr_null_literal(DUMMY_SP);
        let elements = ast.add_sub_range([Some(one), None, Some(null)]);
        let arr = ast.expr_array_expression(DUMMY_SP, elements);
        let decl = const_decl(ast, "a", arr);
        let empty = ast.stmt_empty_statement(DUMMY_SP);
        let body = ast.add_sub_range([decl, empty]);
        let program = ast.program(DUMMY_SP, SubRange::empty(), body, None);
        ast.set_root_program(program);
    });

    // Codemod: add "use strict", drop empty statements, fill array hole in place,
    // and duplicate the const declaration under a new binding name.
    ctx.with_mut(|ast| {
        let program = ast.root_program();

        let use_strict_lit = str_lit(ast, "use strict");
        let use_strict = ast.add_utf8("use strict");
        let directive = ast.directive(DUMMY_SP, use_strict_lit, use_strict);
        let directives = ast.add_sub_range([directive]);
        program.set_directives(ast, directives);

        let mut next_body = Vec::new();
        for slot in program.body(ast).iter() {
            let stmt = ast.get_node_in_sub_range(slot);
            if stmt.is_empty_statement(ast) {
                continue;
            }
            if let StmtData::Declaration(decl) = ast.stmt_data(stmt)
                && let DeclData::VariableDeclaration(var) = ast.decl_data(decl)
            {
                let declarator = var.declarators(ast).get_node(ast, 0).unwrap();
                if let Some(arr) = declarator
                    .init(ast)
                    .and_then(|init| init.as_array_expression(ast))
                {
                    let elements = arr.elements(ast);
                    let hole = elements.get(1).unwrap();
                    let fill = ast.argument_expr_numeric_literal(DUMMY_SP, 2.0, None);
                    elements.replace_slot(ast, hole, Some(fill));
                }

                let cloned = stmt.clone_in(ast);
                cloned.set_span(ast, Span::new(10, 20));
                let cloned_id = first_binding_id(ast, cloned);
                let b = ast.add_utf8("b");
                cloned_id.set_name(ast, b);
                next_body.push(stmt);
                next_body.push(cloned);
                continue;
            }
            next_body.push(stmt);
        }
        let new_body = ast.add_sub_range(next_body);
        program.set_body(ast, new_body);
    });

    ctx.with(|ast| {
        let program = ast.root_program();
        assert_eq!(program.directives(ast).len(), 1);
        let directive = program.directives(ast).get_node(ast, 0).unwrap();
        assert_eq!(ast.get_utf8(directive.value(ast)), "use strict");

        let stmts: Vec<_> = program
            .body(ast)
            .iter()
            .map(|slot| ast.get_node_in_sub_range(slot))
            .collect();
        assert_eq!(stmts.len(), 2);
        assert_eq!(stmts[1].span(ast), Span::new(10, 20));

        let names: Vec<_> = stmts
            .iter()
            .map(|&s| ast.get_utf8(first_binding_id(ast, s).name(ast)))
            .collect();
        assert_eq!(names, ["a", "b"]);

        let first_init = first_declarator(ast, stmts[0]).init(ast).unwrap();
        let first_arr = first_init.as_array_expression(ast).unwrap();
        let second_elem = first_arr.elements(ast).get_node(ast, 1).unwrap().unwrap();
        let ArgumentData::Expr(expr) = ast.argument_data(second_elem) else {
            panic!("expected expression element");
        };
        assert_eq!(expr.as_numeric_literal(ast).unwrap().value(ast), 2.0);
    });
}

/// Verifies flat `guard!` scopes holding two distinct branded ASTs simultaneously,
/// `BigIntLiteral::value`, `node_kind`/`kind_data`, and raw `NodeId` side tables.
///
/// Copies identifier data from `x + 0x10_00n` in a source AST into a destination AST (`x`).
#[test]
fn multi_ast_guard_and_side_table() {
    let allocator = Allocator::new();

    // Build source AST using flat `guard!` scope without closures.
    let mut src_ctx = AstCtx::new("", &allocator);
    {
        guard!(g_src);
        let src_ast = src_ctx.borrow_mut(g_src);
        let big_raw = src_ast.add_utf8("0x10_00");
        let big = src_ast.expr_big_int_literal(Span::new(0, 7), big_raw);
        let x = ident_expr(src_ast, "x");
        let expr = src_ast.expr_binary_expression(Span::new(0, 11), x, big, BinaryOperator::Add);
        src_ast.set_root_expression(expr);
    }

    // Borrow source and destination ASTs side-by-side and copy value data across them,
    // while indexing per-node metadata in a side table keyed by raw `NodeId`.
    let mut dst_ctx = AstCtx::new("", &allocator);
    guard!(g_read);
    guard!(g_dst);
    let src = src_ctx.borrow(g_read);
    let dst = dst_ctx.borrow_mut(g_dst);

    let mut labels: HashMap<NodeId, &str> = HashMap::new();
    let src_bin = src.root_expression().as_binary_expression(src).unwrap();
    let src_ident = src_bin.left(src).as_identifier_reference(src).unwrap();
    let src_big = src_bin.right(src).as_big_int_literal(src).unwrap();
    assert_eq!(src_big.value(src), Some(0x1000u32.into()));

    let copied_name = src.get_utf8(src_ident.name(src));
    let dst_ident = ident_expr(dst, copied_name);
    dst.set_root_expression(dst_ident);
    labels.insert(dst_ident.node_id().into_raw(), "copied_from_src");

    assert_eq!(
        dst.node_kind(dst.root_expression().node_id()),
        NodeKind::IdentifierReference
    );
    assert!(matches!(
        dst.kind_data(dst.root_expression().node_id()),
        NodeKindData::IdentifierReference(_)
    ));
    assert_eq!(
        labels.get(&dst.root_expression().node_id().into_raw()),
        Some(&"copied_from_src")
    );
}

#[allow(unsafe_code)]
fn attach_parser_comments<'a>(ctx: &mut AstCtx<'a>, allocator: &'a Allocator, raw: &[Comment]) {
    let mut comments = ArenaVec::with_capacity_in(raw.len(), allocator);
    for &comment in raw {
        comments.push(comment);
    }
    // SAFETY: Simulates parser-produced comments whose spans lie within `ctx.source()`.
    unsafe { ctx.ast_mut() }.set_attached_comments(comments);
}

#[allow(unsafe_code)]
fn deserialize_borrowed<'a>(buffer: &'a [u8], allocator: &'a Allocator) -> BorrowedAst<'a> {
    // SAFETY: `buffer` is 16-byte aligned and produced by `serialize_into`.
    unsafe { deserialize_from(buffer, allocator) }.unwrap()
}

/// Verifies `AstCtx::borrow_mut`, `AstCtx::borrow`, and `Ast::node_kinds` on a single expression (`x`).
#[test]
fn borrow_and_borrow_mut() {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);

    guard!(g_mut);
    let ast = ctx.borrow_mut(g_mut);
    let name = ast.add_utf8("x");
    let expr = ast.expr_identifier_reference(Span::new(0, 1), name);
    ast.set_root_expression(expr);

    guard!(g_ref);
    let ast = ctx.borrow(g_ref);
    let root = ast.root_expression().as_identifier_reference(ast).unwrap();
    assert_eq!(ast.get_utf8(root.name(ast)), "x");
    assert_eq!(ast.node_kinds().raw, [NodeKind::IdentifierReference]);
}

/// Verifies `SubRange::split_off` and `remove_first` on a three-statement list (`; ; ;`).
#[test]
fn sub_range_operations() {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);

    ctx.with_mut(|ast| {
        let s0 = ast.stmt_empty_statement(Span::new(0, 1));
        let s1 = ast.stmt_empty_statement(Span::new(1, 2));
        let s2 = ast.stmt_empty_statement(Span::new(2, 3));
        let mut range = ast.add_sub_range([s0, s1, s2]);

        let mut tail = range.split_off(1);
        assert_eq!(range.len(), 1);
        assert_eq!(tail.len(), 2);
        assert_eq!(range.get_node(ast, 0).unwrap().span(ast), Span::new(0, 1));
        assert_eq!(tail.get_node(ast, 0).unwrap().span(ast), Span::new(1, 2));

        let first = tail.remove_first();
        assert_eq!(ast.get_node_in_sub_range(first).span(ast), Span::new(1, 2));
        assert_eq!(tail.len(), 1);
        assert_eq!(tail.get_node(ast, 0).unwrap().span(ast), Span::new(2, 3));
    });
}

/// Verifies `Comment` inspection, text decoding (`Comment::text`),
/// `create_comments_map`, `retarget_comments`, `set_attached_comments`, and `clear_attached_comments`.
///
/// Source:
/// ```js
/// // hi
/// /* ok */
/// ```
#[test]
fn comments() {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("// hi\n/* ok */", &allocator);
    attach_parser_comments(
        &mut ctx,
        &allocator,
        &[
            Comment {
                span: Span::new(0, 5),
                kind: CommentKind::Line,
                attached_to: 6,
            },
            Comment {
                span: Span::new(6, 14),
                kind: CommentKind::Block,
                attached_to: 14,
            },
        ],
    );

    ctx.with_mut(|ast| {
        ast.retarget_comments(|offset| (offset == 6).then_some(offset + 2));
        ast.retain_comments(|c| c.kind == CommentKind::Line || c.attached_to == 14);
    });

    ctx.with(|ast| {
        assert_eq!(ast.comments().len(), 2);
        let c0 = ast.comments()[0];
        let c1 = ast.comments()[1];
        assert_eq!(c0.attached_to, 8);
        assert_eq!(c0.kind, CommentKind::Line);
        assert_eq!(c0.text(ast.source()), Some(" hi"));
        assert_eq!(c1.attached_to, 14);
        assert_eq!(c1.text(ast.source()), Some(" ok "));

        let invalid = Comment::new(Span::new(0, 99), CommentKind::Block);
        assert!(invalid.text(ast.source()).is_none());
        assert!(
            Comment::new(Span::new(0, 5), CommentKind::Block)
                .text("/*x")
                .is_none()
        );
        assert!(
            Comment::new(Span::new(0, 6), CommentKind::Line)
                .text("let x;")
                .is_none()
        );

        let map = ast.create_comments_map();
        assert_eq!(map.get(&8).unwrap().len(), 1);
        assert_eq!(map.get(&14).unwrap().len(), 1);
    });

    ctx.with_mut(|ast| ast.retain_comments(|c| c.kind == CommentKind::Block));
    ctx.with(|ast| {
        assert_eq!(ast.comments().len(), 1);
        assert_eq!(ast.comments()[0].text(ast.source()), Some(" ok "));
    });

    ctx.with_mut(|ast| ast.clear_attached_comments());
    ctx.with(|ast| assert!(ast.comments().is_empty()));
}

/// Verifies `Stmt::is_module_indicator` distinguishes module syntax (`import "pkg";`)
/// from non-module statements (`;`).
#[test]
fn stmt_is_module_indicator() {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);

    ctx.with_mut(|ast| {
        let source = str_lit(ast, "pkg");
        let import_stmt = ast.stmt_import_declaration(
            DUMMY_SP,
            SubRange::empty(),
            source,
            SubRange::empty(),
            None,
            ImportOrExportKind::Value,
        );
        let empty_stmt = ast.stmt_empty_statement(DUMMY_SP);

        assert!(import_stmt.is_module_indicator(ast));
        assert!(!empty_stmt.is_module_indicator(ast));
    });
}

/// Verifies read-only branded inspection (`BorrowedAst::with`) on an FFI-deserialized AST (`;`).
#[test]
fn borrowed_ast_with() {
    #[repr(align(16))]
    struct Aligned([u8; 256]);

    let allocator = Allocator::new();
    let mut ctx = AstCtx::new("", &allocator);
    ctx.with_mut(|ast| {
        let stmt = ast.stmt_empty_statement(Span::new(2, 3));
        let body = ast.add_sub_range([stmt]);
        let program = ast.program(Span::new(1, 4), SubRange::empty(), body, None);
        ast.set_root_program(program);
    });

    let size = buffer_size(&ctx, &[]);
    let mut aligned = Aligned([0; 256]);
    let buffer = &mut aligned.0[..size];
    serialize_into(&ctx, &[], buffer, 0);

    let decoded_allocator = Allocator::new();
    let borrowed = deserialize_borrowed(buffer, &decoded_allocator);
    let span = borrowed.with(|ast| {
        let stmt = ast.root_program().body(ast).get_node(ast, 0).unwrap();
        assert!(stmt.is_empty_statement(ast));
        stmt.span(ast)
    });
    assert_eq!(span, Span::new(2, 3));
}

/// Verifies `CloneInto::clone_into_ast` clones expressions across independently branded ASTs,
/// copies UTF-8/WTF-8 strings into the destination arena, and resets spans to `DUMMY_SP`.
#[test]
fn clone_into_across_branded_asts() {
    let dst_allocator = Allocator::new();
    let mut dst_ctx = AstCtx::new("const x = 0;", &dst_allocator);

    {
        let src_allocator = Allocator::new();
        let src_source = String::from("fn(\"hello\", 42)");
        let mut src_ctx = AstCtx::new(&src_source, &src_allocator);
        src_ctx.with_mut(|src| {
            let callee_name = src.add_utf8("fn");
            let callee = src.expr_identifier_reference(Span::new(0, 2), callee_name);
            let value = src.add_utf8("hello");
            let raw = src.add_utf8("\"hello\"");
            let arg0 = Argument::Expr(Expr::StringLiteral(src.string_literal(
                Span::new(3, 10),
                value.into(),
                raw,
            )));
            let arg1 = Argument::Expr(src.expr_numeric_literal(Span::new(12, 14), 42.0, None));
            let args = src.add_sub_range([arg0, arg1]);
            let call = src.call_expression(Span::new(0, 15), callee, None, args, false);
            call.set_pure(src, true);
            src.set_root_expression(Expr::CallExpression(call));
        });

        src_ctx.with(|src| {
            dst_ctx.with_mut(|dst| {
                let cloned = src.root_expression().clone_into_ast(src, dst);
                let stmt = dst.stmt_expression_statement(DUMMY_SP, cloned);
                let body = dst.add_sub_range([stmt]);
                let program = dst.program(DUMMY_SP, SubRange::empty(), body, None);
                dst.set_root_program(program);
            });
        });
    }

    dst_ctx.with(|dst| {
        let stmt = dst.root_program().body(dst).get_node(dst, 0).unwrap();
        let expr_stmt = stmt.as_expression_statement(dst).unwrap();
        let call = expr_stmt.expression(dst).as_call_expression(dst).unwrap();
        assert_eq!(call.span(dst), DUMMY_SP);
        assert!(call.pure(dst));

        let callee = call.callee(dst).as_identifier_reference(dst).unwrap();
        assert_eq!(callee.span(dst), DUMMY_SP);
        assert_eq!(dst.get_utf8(callee.name(dst)), "fn");

        let args = call.arguments(dst);
        assert_eq!(args.len(), 2);
        let ArgumentData::Expr(arg0) = dst.argument_data(args.get_node(dst, 0).unwrap()) else {
            panic!("expected expression argument");
        };
        let str_arg = arg0.as_string_literal(dst).unwrap();
        assert_eq!(str_arg.span(dst), DUMMY_SP);
        assert_eq!(dst.get_wtf8(str_arg.value(dst)).as_str(), Some("hello"));
        assert_eq!(dst.get_utf8(str_arg.raw(dst)), "\"hello\"");

        let ArgumentData::Expr(arg1) = dst.argument_data(args.get_node(dst, 1).unwrap()) else {
            panic!("expected expression argument");
        };
        let num_arg = arg1.as_numeric_literal(dst).unwrap();
        assert_eq!(num_arg.span(dst), DUMMY_SP);
        assert_eq!(num_arg.value(dst), 42.0);
        assert_eq!(num_arg.raw(dst), None);
    });
}

/// Verifies `CloneInto` and `CloneIn` across nested sub-ranges, sparse option holes,
/// optional/WTF-8 strings, scalar floats, flags, and partial/full payload layouts.
#[test]
fn clone_in_and_clone_into_complex_layouts() {
    use swc_next_allocator::wtf8::Wtf8;

    let dst_allocator = Allocator::new();
    let mut dst_ctx = AstCtx::new("let dst = 0;", &dst_allocator);

    {
        let src_allocator = Allocator::new();
        let mut src_ctx = AstCtx::new("const src = 1;", &src_allocator);
        src_ctx.with_mut(|src| {
            let neg_zero_raw = src.add_utf8("-0.0");
            let num_with_raw = src.expr_numeric_literal(Span::new(1, 5), -0.0, Some(neg_zero_raw));
            let num_without_raw = src.expr_numeric_literal(Span::new(6, 7), 3.5, None);
            let lone_surrogate = Wtf8::from_bytes(b"\xed\xa0\x80").unwrap();
            let wtf8_val = src.add_wtf8(lone_surrogate);
            let str_raw = src.add_utf8("\"\\uD800\"");
            let str_lit = src.expr_string_literal(Span::new(8, 12), wtf8_val, str_raw);

            let inner_elements = src.add_sub_range([
                Some(Argument::Expr(num_with_raw)),
                None,
                Some(Argument::Expr(num_without_raw)),
            ]);
            let inner_arr = src.expr_array_expression(Span::new(1, 10), inner_elements);

            let outer_elements = src.add_sub_range([
                None,
                Some(Argument::Expr(inner_arr)),
                Some(Argument::Expr(str_lit)),
            ]);
            let outer_arr = src.expr_array_expression(Span::new(0, 14), outer_elements);

            // CloneIn preserves spans and deep-clones nested SubRanges with holes.
            let cloned_in = outer_arr.clone_in(src);
            assert_ne!(cloned_in.node_id(), outer_arr.node_id());
            assert_eq!(cloned_in.span(src), Span::new(0, 14));
            let cloned_in_elems = cloned_in.as_array_expression(src).unwrap().elements(src);
            assert_eq!(cloned_in_elems.len(), 3);
            assert!(cloned_in_elems.get_node(src, 0).unwrap().is_none());
            let Some(ArgumentData::Expr(cloned_inner)) = cloned_in_elems
                .get_node(src, 1)
                .unwrap()
                .map(|a| src.argument_data(a))
            else {
                panic!("expected inner array");
            };
            assert_eq!(cloned_inner.span(src), Span::new(1, 10));
            assert_ne!(cloned_inner.node_id(), inner_arr.node_id());

            // Direct SubRange::clone_in on empty and non-empty ranges.
            let empty_range: SubRange<Stmt<_>> = SubRange::empty();
            assert!(empty_range.clone_in(src).is_empty());
            let cloned_range = outer_elements.clone_in(src);
            assert_eq!(cloned_range.len(), 3);
            assert!(cloned_range.get_node(src, 0).unwrap().is_none());

            src.set_root_expression(outer_arr);
        });

        src_ctx.with(|src| {
            dst_ctx.with_mut(|dst| {
                let cloned = src.root_expression().clone_into_ast(src, dst);
                let stmt = dst.stmt_expression_statement(DUMMY_SP, cloned);
                let body = dst.add_sub_range([stmt]);
                let program = dst.program(DUMMY_SP, SubRange::empty(), body, None);
                dst.set_root_program(program);
            });
        });
    }

    dst_ctx.with(|dst| {
        let stmt = dst.root_program().body(dst).get_node(dst, 0).unwrap();
        let outer = stmt
            .as_expression_statement(dst)
            .unwrap()
            .expression(dst)
            .as_array_expression(dst)
            .unwrap();
        assert_eq!(outer.span(dst), DUMMY_SP);
        let outer_elems = outer.elements(dst);
        assert_eq!(outer_elems.len(), 3);
        assert!(outer_elems.get_node(dst, 0).unwrap().is_none());

        let ArgumentData::Expr(inner_expr) =
            dst.argument_data(outer_elems.get_node(dst, 1).unwrap().unwrap())
        else {
            panic!("expected inner array");
        };
        let inner = inner_expr.as_array_expression(dst).unwrap();
        assert_eq!(inner.span(dst), DUMMY_SP);
        let inner_elems = inner.elements(dst);
        assert_eq!(inner_elems.len(), 3);
        assert!(inner_elems.get_node(dst, 1).unwrap().is_none());

        let ArgumentData::Expr(n0_expr) =
            dst.argument_data(inner_elems.get_node(dst, 0).unwrap().unwrap())
        else {
            panic!("expected first numeric literal");
        };
        let n0 = n0_expr.as_numeric_literal(dst).unwrap();
        assert_eq!(n0.value(dst).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(dst.get_utf8(n0.raw(dst).unwrap()), "-0.0");

        let ArgumentData::Expr(n1_expr) =
            dst.argument_data(inner_elems.get_node(dst, 2).unwrap().unwrap())
        else {
            panic!("expected second numeric literal");
        };
        let n1 = n1_expr.as_numeric_literal(dst).unwrap();
        assert_eq!(n1.value(dst), 3.5);
        assert_eq!(n1.raw(dst), None);

        let ArgumentData::Expr(s_expr) =
            dst.argument_data(outer_elems.get_node(dst, 2).unwrap().unwrap())
        else {
            panic!("expected string literal");
        };
        let s = s_expr.as_string_literal(dst).unwrap();
        assert_eq!(dst.get_wtf8(s.value(dst)).as_bytes(), b"\xed\xa0\x80");
        assert_eq!(dst.get_utf8(s.raw(dst)), "\"\\uD800\"");
    });
}
