use swc_next_ecma_ast::*;

use super::build;

#[derive(Default)]
pub(crate) struct VarDeclarationsStore {
    variables: Vec<Vec<VariableDeclarator>>,
}

impl VarDeclarationsStore {
    pub(crate) fn insert_var_declarator(&mut self, declaration: VariableDeclarator) {
        self.variables.last_mut().unwrap().push(declaration);
    }

    pub(crate) fn record_entering_stmts(&mut self) {
        self.variables.push(Vec::new());
    }

    pub(crate) fn get_var_statement(&mut self, ast: &mut Ast<'_>) -> Option<Stmt> {
        let variables = self.variables.pop().unwrap();
        (!variables.is_empty()).then(|| build::declaration(ast, VariableKind::Var, variables))
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/common/var_declarations.rs#L268>.
    pub(crate) fn insert_into_stmts(
        &mut self,
        ast: &mut Ast<'_>,
        body: SubRange<Stmt>,
    ) -> SubRange<Stmt> {
        let Some(declaration) = self.get_var_statement(ast) else {
            return body;
        };
        let mut statements: Vec<_> = body
            .iter()
            .map(|slot| ast.get_node_in_sub_range(slot))
            .collect();
        let index = statements
            .iter()
            .take_while(|statement| {
                statement
                    .as_expression_statement(ast)
                    .is_some_and(|statement| statement.expression(ast).is_string_literal(ast))
            })
            .count();
        statements.insert(index, declaration);
        ast.add_sub_range(statements)
    }
}
