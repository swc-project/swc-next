use super::*;
boxed!(ExportDefaultDeclarationKind, ExportDefaultDecl);
macro_rules! kind {
    ($t:ident) => {
        impl Codec<Option<b::$t>> for n::ImportOrExportKind {
            fn read(self, _: &Context) -> Result<Option<b::$t>> {
                Ok(Some(match self {
                    Self::Type => b::$t::Type,
                    Self::Value => b::$t::Value,
                }))
            }
            fn write(v: &Option<b::$t>, _: &mut Context) -> Result<Self> {
                Ok(if matches!(v, Some(b::$t::Type)) {
                    Self::Type
                } else {
                    Self::Value
                })
            }
        }
    };
}
kind!(ImportKind);
kind!(ExportKind);
variants!(ModuleExportName, ModuleExportNameData, module_export_name_data => ModuleExportName {
    IdentifierName => Identifier,
    StringLiteral => StringLiteral
});
variants!(ImportDeclarationSpecifier, ImportDeclarationSpecifierData, import_declaration_specifier_data => ImportSpecifier {
    ImportSpecifier => ImportSpecifier,
    ImportDefaultSpecifier => ImportDefaultSpecifier,
    ImportNamespaceSpecifier => ImportNamespaceSpecifier
});
node!(ImportSpecifier, import_specifier => ImportSpecifierData { imported, local, import_kind });
node!(ImportDefaultSpecifier, import_default_specifier => ImportDefaultSpecifierData { local });
node!(ImportNamespaceSpecifier, import_namespace_specifier => ImportNamespaceSpecifierData { local });
node!(ExportSpecifier, export_specifier => ExportSpecifierData { local, exported, export_kind });
impl Codec<b::ExportSpecifier> for n::ExportSpecifier {
    fn read(self, c: &Context) -> Result<b::ExportSpecifier> {
        Ok(b::ExportSpecifier::ExportSpecifier(self.read(c)?))
    }
    fn write(v: &b::ExportSpecifier, c: &mut Context) -> Result<Self> {
        match v {
            b::ExportSpecifier::ExportSpecifier(s) => Self::write(s, c),
            _ => Err("unexpected export specifier"),
        }
    }
}
impl Codec<b::ImportDeclaration> for n::ImportDeclaration {
    fn read(self, c: &Context) -> Result<b::ImportDeclaration> {
        Ok(b::ImportDeclaration {
            base: c.base(self),
            specifiers: self.specifiers(c.ast).read(c)?,
            source: self.source(c.ast).read(c)?,
            import_kind: self.import_kind(c.ast).read(c)?,
            attributes: None,
            assertions: None,
        })
    }
    fn write(v: &b::ImportDeclaration, c: &mut Context) -> Result<Self> {
        let spec = Codec::write(&v.specifiers, c)?;
        let src = Codec::write(&v.source, c)?;
        let kind = Codec::write(&v.import_kind, c)?;
        let (attrs, phase) = match c.original(&v.base) {
            Some(n::NodeKindData::ImportDeclaration(d)) => (d.attributes(c.ast), d.phase(c.ast)),
            _ => (n::SubRange::empty(), None),
        };
        Ok(c.ast
            .import_declaration(span(&v.base), spec, src, attrs, phase, kind))
    }
}
pub(super) fn read_named_export(
    export: n::ExportNamedDeclaration,
    c: &Context,
) -> Result<b::Statement> {
    if let Some(decl) = export.declaration(c.ast)
        && matches!(
            c.ast.decl_data(decl),
            n::DeclData::TsImportEqualsDeclaration(_) | n::DeclData::TsGlobalDeclaration(_)
        )
    {
        // Babel's Declaration union can't represent these. Restore the entire
        // export rather than turning its inner declaration into an unexported one.
        return passthrough(export.node_id(), c.ast.node_kind(decl.node_id()));
    }
    Ok(b::Statement::ExportNamedDeclaration(export.read(c)?))
}

impl Codec<b::ExportNamedDeclaration> for n::ExportNamedDeclaration {
    fn read(self, c: &Context) -> Result<b::ExportNamedDeclaration> {
        Ok(b::ExportNamedDeclaration {
            base: c.base(self),
            declaration: self.declaration(c.ast).read(c)?,
            specifiers: self.specifiers(c.ast).read(c)?,
            source: self.source(c.ast).read(c)?,
            export_kind: self.export_kind(c.ast).read(c)?,
            attributes: None,
            assertions: None,
        })
    }
    fn write(v: &b::ExportNamedDeclaration, c: &mut Context) -> Result<Self> {
        let decl = Codec::write(&v.declaration, c)?;
        let spec = Codec::write(&v.specifiers, c)?;
        let src = Codec::write(&v.source, c)?;
        let kind = Codec::write(&v.export_kind, c)?;
        let attrs = match c.original(&v.base) {
            Some(n::NodeKindData::ExportNamedDeclaration(d)) => d.attributes(c.ast),
            _ => n::SubRange::empty(),
        };
        Ok(c.ast
            .export_named_declaration(span(&v.base), decl, spec, src, attrs, kind))
    }
}
impl Codec<b::ExportAllDeclaration> for n::ExportAllDeclaration {
    fn read(self, c: &Context) -> Result<b::ExportAllDeclaration> {
        Ok(b::ExportAllDeclaration {
            base: c.base(self),
            source: self.source(c.ast).read(c)?,
            export_kind: self.export_kind(c.ast).read(c)?,
            assertions: None,
            attributes: None,
        })
    }
    fn write(v: &b::ExportAllDeclaration, c: &mut Context) -> Result<Self> {
        match c.original(&v.base) {
            Some(n::NodeKindData::ExportAllDeclaration(d)) => Ok(d),
            _ => Err("missing source export"),
        }
    }
}
impl Codec<b::ExportDefaultDeclaration> for n::ExportDefaultDeclaration {
    fn read(self, c: &Context) -> Result<b::ExportDefaultDeclaration> {
        let decl = self.declaration(c.ast);
        let declaration = match c.ast.export_default_declaration_kind_data(decl) {
            n::ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_)
            | n::ExportDefaultDeclarationKindData::TsFunction(_) => {
                Box::new(b::ExportDefaultDecl::Expression(Box::new(
                    b::Expression::NullLiteral(b::NullLiteral { base: c.base(decl) }),
                )))
            }
            _ => decl.read(c)?,
        };
        Ok(b::ExportDefaultDeclaration {
            base: c.base(self),
            declaration,
            export_kind: None,
        })
    }
    fn write(v: &b::ExportDefaultDeclaration, c: &mut Context) -> Result<Self> {
        if let Some(n::NodeKindData::ExportDefaultDeclaration(old)) = c.original(&v.base)
            && matches!(
                c.ast
                    .export_default_declaration_kind_data(old.declaration(c.ast)),
                n::ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_)
                    | n::ExportDefaultDeclarationKindData::TsFunction(_)
            )
        {
            return Ok(old);
        }
        let decl = Codec::write(&v.declaration, c)?;
        Ok(c.ast.export_default_declaration(span(&v.base), decl))
    }
}
variants!(ExportDefaultDeclarationKind, ExportDefaultDeclarationKindData, export_default_declaration_kind_data => ExportDefaultDecl {
    Function => FunctionDeclaration,
    Class => ClassDeclaration,
    Expr => Expression
});
variants!(Decl, DeclData, decl_data => Declaration {
    Function => FunctionDeclaration,
    Class => ClassDeclaration,
    VariableDeclaration => VariableDeclaration,
    TsTypeAliasDeclaration => TSTypeAliasDeclaration,
    TsInterfaceDeclaration => TSInterfaceDeclaration,
    TsModuleDeclaration => TSModuleDeclaration,
    TsEnumDeclaration => TSEnumDeclaration,
    TsFunction => TSDeclareFunction
});
