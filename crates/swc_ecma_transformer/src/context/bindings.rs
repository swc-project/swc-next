use super::{Anchor, TransformCtx};
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, BindingPattern, DUMMY_SP, Decl, ExportNamedDeclaration,
    ExportSpecifier, Expr, ImportOrExportKind, ModuleExportName, Stmt, VariableDeclaration, Visit,
    VisitWith,
};

/// Collect just the identifiers declared by a pattern. Computed keys and
/// defaults can contain other scopes and are deliberately left untouched.
struct Names<'c, 'a> {
    ast: &'c Ast<'a>,
    names: Vec<BindingIdentifier>,
}

impl<'a> Visit<'a> for Names<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }
    fn visit_binding_identifier(&mut self, id: BindingIdentifier) {
        self.names.push(id);
    }
    fn visit_expr(&mut self, _: Expr) {}
}

impl TransformCtx<'_, '_> {
    pub(crate) fn binding_names(&self, pattern: BindingPattern) -> Vec<BindingIdentifier> {
        let mut collector = Names {
            ast: self.ast,
            names: Vec::new(),
        };
        pattern.visit_with(&mut collector);
        collector.names
    }

    pub(crate) fn export_specifier(
        &mut self,
        binding: BindingIdentifier,
        exported: ModuleExportName,
    ) -> ExportSpecifier {
        let name = binding.name(self.ast);
        let local = self.ast.identifier_name(DUMMY_SP, name);
        let symbol = self.semantic().symbol_of(binding.node_id());
        let reference = swc_next_ecma_semantic::Reference::new(
            local.node_id(),
            symbol,
            self.program_scope(),
            Default::default(),
        );
        self.state.semantic.register_reference(reference, name);
        self.add_node(|ast| {
            ast.export_specifier(
                DUMMY_SP,
                ModuleExportName::IdentifierName(local),
                exported,
                ImportOrExportKind::Value,
            )
        })
    }

    /// Keep any new temporaries private when expanding an exported declaration.
    pub(crate) fn separate_variable_export(
        &mut self,
        export: ExportNamedDeclaration,
        decl: VariableDeclaration,
    ) {
        self.variable_export_specifiers(export, decl);
        self.inject_statement(
            self.ast.root_program().node_id(),
            Stmt::Declaration(Decl::VariableDeclaration(decl)),
            Anchor::Before(Stmt::ExportNamedDeclaration(export)),
        );
    }

    /// Detach the declaration when its initializer needs a new statement list.
    pub(crate) fn variable_export_specifiers(
        &mut self,
        export: ExportNamedDeclaration,
        decl: VariableDeclaration,
    ) {
        let mut specifiers = Vec::new();
        for slot in decl.declarators(self.ast).iter() {
            let declarator = self.ast.get_node_in_sub_range(slot);
            for binding in self.binding_names(declarator.id(self.ast)) {
                let name = binding.name(self.ast);
                let exported =
                    ModuleExportName::IdentifierName(self.ast.identifier_name(DUMMY_SP, name));
                specifiers.push(self.export_specifier(binding, exported));
            }
        }
        let specifiers = self.ast.add_sub_range(specifiers);
        export.set_specifiers(self.ast, specifiers);
        export.set_declaration(self.ast, None);
    }
}
