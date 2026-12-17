use super::*;
boxed!(Stmt, Statement);
boxed!(Decl, Declaration);
boxed!(ForStatementInit, ForInit);
boxed!(ForStatementLeft, ForInOfLeft);
boxed!(ArrowFunctionBody, ArrowFunctionBody);
node!(BlockStatement, block_statement => BlockStatement { body; directives = Vec::new() });
node!(FunctionBody, function_body => BlockStatement { directives, body });
node!(EmptyStatement, empty_statement => EmptyStatement {  });
node!(DebuggerStatement, debugger_statement => DebuggerStatement {  });
node!(ExpressionStatement, expression_statement => ExpressionStatement { expression });
node!(IfStatement, if_statement => IfStatement { test, consequent, alternate });
node!(WhileStatement, while_statement => WhileStatement { test, body });
node!(DoWhileStatement, do_while_statement => DoWhileStatement { body, test });
node!(WithStatement, with_statement => WithStatement { object, body });
node!(ReturnStatement, return_statement => ReturnStatement { argument });
node!(ThrowStatement, throw_statement => ThrowStatement { argument });
node!(BreakStatement, break_statement => BreakStatement { label });
node!(ContinueStatement, continue_statement => ContinueStatement { label });
node!(LabeledStatement, labeled_statement => LabeledStatement { label, body });
node!(SwitchStatement, switch_statement => SwitchStatement { discriminant, cases });
node!(SwitchCase, switch_case => SwitchCase { test, consequent });
node!(ForStatement, for_statement => ForStatement { init, test, update, body });
node!(ForInStatement, for_in_statement => ForInStatement { left, right, body });
node!(ForOfStatement, for_of_statement => ForOfStatement { left, right, body, is_await: r#await });
node!(TryStatement, try_statement => TryStatement { block, handler, finalizer });
impl Codec<b::VariableDeclaration> for n::VariableDeclaration {
    fn read(self, c: &Context) -> Result<b::VariableDeclaration> {
        Ok(b::VariableDeclaration {
            base: c.base(self),
            declarations: self.declarators(c.ast).read(c)?,
            kind: self.kind(c.ast).read(c)?,
            declare: Some(self.declare(c.ast)),
        })
    }
    fn write(v: &b::VariableDeclaration, c: &mut Context) -> Result<Self> {
        let kind = Codec::write(&v.kind, c)?;
        let declarations: n::SubRange<n::VariableDeclarator> = Codec::write(&v.declarations, c)?;
        let base_span = span(&v.base);
        let old_types = match c.original(&v.base) {
            Some(n::NodeKindData::VariableDeclaration(old)) => {
                if !base_span.is_dummy() {
                    c.var_types.remove(&base_span.start);
                }
                let mut types = Vec::new();
                for s in old.declarators(c.ast).iter() {
                    types.push(c.ast.get_node_in_sub_range(s).type_annotation(c.ast));
                }
                Some(types)
            }
            _ if !base_span.is_dummy() => c.var_types.remove(&base_span.start),
            _ => None,
        };
        if let Some(old_types) = old_types {
            for (slot, ty) in declarations.iter().zip(old_types) {
                let decl = c.ast.get_node_in_sub_range(slot);
                decl.set_type_annotation(c.ast, ty);
            }
        }
        Ok(c.ast.variable_declaration(
            span(&v.base),
            kind,
            declarations,
            v.declare.unwrap_or(false),
        ))
    }
}
variants!(ForStatementInit, ForStatementInitData, for_statement_init_data => ForInit {
    VariableDeclaration => VariableDeclaration,
    Expr => Expression
});
variants!(ForStatementLeft, ForStatementLeftData, for_statement_left_data => ForInOfLeft {
    VariableDeclaration => VariableDeclaration,
    AssignmentTarget => Pattern
});
variants!(ArrowFunctionBody, ArrowFunctionBodyData, arrow_function_body_data => ArrowFunctionBody {
    FunctionBody => BlockStatement,
    Expr => Expression
});
impl Codec<b::Directive> for n::Directive {
    fn read(self, c: &Context) -> Result<b::Directive> {
        Ok(b::Directive {
            base: c.base(self),
            value: b::DirectiveLiteral {
                base: c.base(self.expression(c.ast)),
                value: self.value(c.ast).read(c)?,
            },
        })
    }
    fn write(v: &b::Directive, c: &mut Context) -> Result<Self> {
        if let Some(n::NodeKindData::Directive(n)) = c.original(&v.base)
            && c.ast.get_utf8(n.value(c.ast)) == v.value.value
        {
            return Ok(n);
        }
        let text = c.ast.add_utf8(&v.value.value);
        let lit = c
            .ast
            .string_literal(span(&v.value.base), text.into(), c.ast.empty_utf8());
        Ok(c.ast.directive(span(&v.base), lit, text))
    }
}
impl Codec<b::VariableDeclarator> for n::VariableDeclarator {
    fn read(self, c: &Context) -> Result<b::VariableDeclarator> {
        let mut id = self.id(c.ast).read(c)?;
        patterns::annotate(&mut id, self.type_annotation(c.ast), c)?;
        Ok(b::VariableDeclarator {
            base: c.base(self),
            id,
            init: self.init(c.ast).read(c)?,
            definite: Some(self.definite(c.ast)),
        })
    }
    fn write(v: &b::VariableDeclarator, c: &mut Context) -> Result<Self> {
        let id = Codec::write(&v.id, c)?;
        let ty = patterns::annotation(&v.id, c)?;
        let init = Codec::write(&v.init, c)?;
        Ok(c.ast
            .variable_declarator(span(&v.base), id, ty, init, v.definite.unwrap_or(false)))
    }
}
impl Codec<b::CatchClause> for n::CatchClause {
    fn read(self, c: &Context) -> Result<b::CatchClause> {
        let mut param = self.param(c.ast).read(c)?;
        if let Some(p) = &mut param {
            patterns::annotate(p, self.type_annotation(c.ast), c)?
        };
        Ok(b::CatchClause {
            base: c.base(self),
            param,
            body: self.body(c.ast).read(c)?,
        })
    }
    fn write(v: &b::CatchClause, c: &mut Context) -> Result<Self> {
        let param = Codec::write(&v.param, c)?;
        let ty = v
            .param
            .as_ref()
            .map(|p| patterns::annotation(p, c))
            .transpose()?
            .flatten();
        let body = Codec::write(&v.body, c)?;
        Ok(c.ast.catch_clause(span(&v.base), param, ty, body))
    }
}
// The compiler can replace a destructured parameter with a temporary identifier.
// Parameter types and decorators still belong to that positional parameter.
pub(super) fn restore_params(old: n::FormalParameters, new: n::FormalParameters, ast: &mut n::Ast) {
    for (old, new) in old.items(ast).iter().zip(new.items(ast).iter()) {
        let (
            n::FormalParameterItemData::FormalParameter(old),
            n::FormalParameterItemData::FormalParameter(new),
        ) = (
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(old)),
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(new)),
        )
        else {
            continue;
        };
        new.set_type_annotation(ast, old.type_annotation(ast));
        new.set_decorators(ast, old.decorators(ast));
        new.set_optional(ast, old.optional(ast));
    }
    if let (Some(old), Some(new)) = (old.rest(ast), new.rest(ast)) {
        new.set_type_annotation(ast, old.type_annotation(ast));
        new.set_decorators(ast, old.decorators(ast));
    }
}
macro_rules! function {
    ($b:ident, $kind:ident $(, $f:ident = $e:expr)*) => {
        impl Codec<b::$b> for n::Function {
            fn read(self, c: &Context) -> Result<b::$b> {
                Ok(b::$b {
                    base: c.base(self), id: self.id(c.ast).read(c)?, params: self.params(c.ast).read(c)?,
                    body: self.body(c.ast).read(c)?, generator: self.generator(c.ast), is_async: self.r#async(c.ast),
                    type_parameters: self.type_parameters(c.ast).read(c)?, return_type: self.return_type(c.ast).read(c)?,
                    predicate: None, $($f: $e,)*
                })
            }
            fn write(v: &b::$b, c: &mut Context) -> Result<Self> {
                let id = Codec::write(&v.id, c)?;
                let params = Codec::write(&v.params, c)?;
                let body = Codec::write(&v.body, c)?;
                let (this, ty, ret) = match c.typed_node(&v.base,n::NodeKind::Function) {
                    Some(n::NodeKindData::Function(f)) => {
                        restore_params(f.params(c.ast), params, c.ast);
                        (f.this_param(c.ast), f.type_parameters(c.ast), f.return_type(c.ast))
                    }
                    _ => (None, Codec::write(&v.type_parameters,c)?, Codec::write(&v.return_type,c)?),
                };
                Ok(c.ast.function(span(&v.base), n::FunctionType::$kind, id, ty, this, params, ret, body, v.generator, v.is_async))
            }
        }
    };
}
function!(
    FunctionDeclaration,
    FunctionDeclaration,
    declare = None,
    component_declaration = false,
    hook_declaration = false
);
function!(FunctionExpression, FunctionExpression);
impl Codec<b::ArrowFunctionExpression> for n::ArrowFunctionExpression {
    fn read(self, c: &Context) -> Result<b::ArrowFunctionExpression> {
        Ok(b::ArrowFunctionExpression {
            base: c.base(self),
            params: self.params(c.ast).read(c)?,
            body: self.body(c.ast).read(c)?,
            id: None,
            generator: false,
            is_async: self.r#async(c.ast),
            expression: Some(self.expression(c.ast)),
            return_type: self.return_type(c.ast).read(c)?,
            type_parameters: self.type_parameters(c.ast).read(c)?,
            predicate: None,
        })
    }
    fn write(v: &b::ArrowFunctionExpression, c: &mut Context) -> Result<Self> {
        let expr = matches!(&*v.body, b::ArrowFunctionBody::Expression(_));
        let params =
            patterns::write_params(&v.params, n::FormalParameterKind::ArrowFormalParameters, c)?;
        let body = Codec::write(&v.body, c)?;
        let (ty, ret) = if let Some(n::NodeKindData::ArrowFunctionExpression(f)) =
            c.typed_node(&v.base, n::NodeKind::ArrowFunctionExpression)
        {
            restore_params(f.params(c.ast), params, c.ast);
            (f.type_parameters(c.ast), f.return_type(c.ast))
        } else {
            (
                Codec::write(&v.type_parameters, c)?,
                Codec::write(&v.return_type, c)?,
            )
        };
        Ok(c.ast
            .arrow_function_expression(span(&v.base), expr, v.is_async, ty, params, ret, body))
    }
}
variants!(Stmt, StmtData, stmt_data => Statement {
    BlockStatement => BlockStatement,
    BreakStatement => BreakStatement,
    ContinueStatement => ContinueStatement,
    DebuggerStatement => DebuggerStatement,
    DoWhileStatement => DoWhileStatement,
    EmptyStatement => EmptyStatement,
    ExpressionStatement => ExpressionStatement,
    ForInStatement => ForInStatement,
    ForOfStatement => ForOfStatement,
    ForStatement => ForStatement,
    IfStatement => IfStatement,
    LabeledStatement => LabeledStatement,
    ReturnStatement => ReturnStatement,
    SwitchStatement => SwitchStatement,
    ThrowStatement => ThrowStatement,
    TryStatement => TryStatement,
    WhileStatement => WhileStatement,
    WithStatement => WithStatement,
    ImportDeclaration => ImportDeclaration,
    ExportDefaultDeclaration => ExportDefaultDeclaration,
    ExportAllDeclaration => ExportAllDeclaration
};read_decl,write_decl);
macro_rules! declarations {
    ($($next:ident => $babel:ident),*) => {
        fn read_decl(v: n::StmtData, c: &Context) -> Result<b::Statement> {
            let id = match v {
                n::StmtData::Declaration(d) => match c.ast.decl_data(d) {
                    $(n::DeclData::$next(node) => return Ok(b::Statement::$babel(node.read(c)?)),)*
                    _ => d.node_id(),
                },
                n::StmtData::ExportNamedDeclaration(export) => return modules::read_named_export(export, c),
                n::StmtData::TsExportAssignment(d) => d.node_id(),
                n::StmtData::TsNamespaceExportDeclaration(d) => d.node_id(),
                _ => return Err("invalid statement"),
            };
            passthrough(id, c.ast.node_kind(id))
        }
        fn write_decl(v: &b::Statement, c: &mut Context) -> Result<n::Stmt> {
            let id = match v {
                $(b::Statement::$babel(d) => n::$next::write(d, c)?.node_id(),)*
                b::Statement::ExportNamedDeclaration(d) => n::ExportNamedDeclaration::write(d, c)?.node_id(),
                b::Statement::Unknown(d) => c.original(d.base()).ok_or("unknown compiler statement")?.node_id(),
                _ => return Err("invalid declaration"),
            };
            n::Stmt::checked(id, c)
        }
    };
}
declarations!(
    Function => FunctionDeclaration, Class => ClassDeclaration,
    VariableDeclaration => VariableDeclaration, TsTypeAliasDeclaration => TSTypeAliasDeclaration,
    TsInterfaceDeclaration => TSInterfaceDeclaration, TsEnumDeclaration => TSEnumDeclaration,
    TsModuleDeclaration => TSModuleDeclaration, TsFunction => TSDeclareFunction
);
