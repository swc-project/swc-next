use crate::context::{BoundIdentifier, TransformCtx};
use swc_next_ecma_ast::{
    Argument, Ast, AstUtf8, DUMMY_SP, Expr, ExprData, ImportDeclarationSpecifier,
    ImportOrExportKind, ModuleExportName, ObjectExpression, ObjectPropertyKind, PropertyKey,
    PropertyKind, Span, Stmt, SubRange, UnaryOperator, is_identifier,
};

pub(super) struct QualifiedName<'options> {
    root: NameRoot<'options>,
    properties: Option<&'options str>,
}

enum NameRoot<'options> {
    Identifier(&'options str),
    This,
    ImportMeta,
}

impl<'options> QualifiedName<'options> {
    pub(super) fn parse(
        value: Option<&'options str>,
        default_root: &'options str,
        default_property: &'options str,
    ) -> Self {
        value.and_then(Self::parse_path).unwrap_or(Self {
            root: NameRoot::Identifier(default_root),
            properties: Some(default_property),
        })
    }

    fn parse_path(value: &'options str) -> Option<Self> {
        let (root, mut properties) = value
            .split_once('.')
            .map_or((value, None), |(root, properties)| (root, Some(properties)));
        let root = match root {
            "this" => NameRoot::This,
            "import" => {
                let members = properties?;
                let (meta, tail) = members
                    .split_once('.')
                    .map_or((members, None), |(meta, tail)| (meta, Some(tail)));
                if meta != "meta" {
                    return None;
                }
                properties = tail;
                NameRoot::ImportMeta
            }
            root if is_identifier(root.as_bytes()) && !is_reserved_root(root) => {
                NameRoot::Identifier(root)
            }
            _ => return None,
        };
        if properties.is_some_and(|properties| {
            properties
                .split('.')
                .any(|part| !is_identifier(part.as_bytes()))
        }) {
            return None;
        }
        Some(Self { root, properties })
    }

    pub(super) fn root(&self) -> Option<&'options str> {
        match self.root {
            NameRoot::Identifier(root) => Some(root),
            NameRoot::This | NameRoot::ImportMeta => None,
        }
    }

    pub(super) fn create_expression(&self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let mut expression = match self.root {
            NameRoot::This => ctx.ast.expr_this_expression(DUMMY_SP),
            NameRoot::ImportMeta => {
                let import = ctx.ast.add_utf8("import");
                let meta = ctx.ast.add_utf8("meta");
                let import = ctx.ast.identifier_name(DUMMY_SP, import);
                let meta = ctx.ast.identifier_name(DUMMY_SP, meta);
                ctx.ast.expr_meta_property(DUMMY_SP, import, meta)
            }
            NameRoot::Identifier(root) => {
                let name = ctx.ast.add_utf8(root);
                ctx.read_name(name, DUMMY_SP)
            }
        };
        if let Some(properties) = self.properties {
            for part in properties.split('.') {
                expression = static_member(ctx.ast, expression, part, DUMMY_SP);
            }
        }
        expression
    }
}

fn is_reserved_root(root: &str) -> bool {
    matches!(
        root,
        "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "false"
            | "finally"
            | "for"
            | "function"
            | "if"
            | "in"
            | "instanceof"
            | "let"
            | "new"
            | "null"
            | "return"
            | "super"
            | "switch"
            | "throw"
            | "true"
            | "try"
            | "typeof"
            | "var"
            | "void"
            | "while"
            | "with"
            | "yield"
            | "implements"
            | "interface"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "static"
    )
}

pub(super) fn call(
    ast: &mut Ast<'_>,
    span: Span,
    callee: Expr,
    arguments: Vec<Argument>,
    pure: bool,
) -> Expr {
    let arguments = ast.add_sub_range(arguments);
    let call = ast.call_expression(span, callee, None, arguments, false);
    if pure {
        call.set_pure(ast, true);
    }
    Expr::CallExpression(call)
}

pub(super) fn void_zero(ast: &mut Ast<'_>) -> Expr {
    let zero = ast.expr_numeric_literal(DUMMY_SP, 0.0, None);
    ast.expr_unary_expression(DUMMY_SP, zero, UnaryOperator::Void)
}

pub(super) fn object_property(
    ast: &mut Ast<'_>,
    name: &str,
    value: Expr,
    span: Span,
) -> ObjectPropertyKind {
    let name = ast.add_utf8(name);
    let key = PropertyKey::IdentifierName(ast.identifier_name(span, name));
    let shorthand = is_shorthand_property(key, value, ast);
    ObjectPropertyKind::ObjectProperty(ast.object_property(
        span,
        key,
        value,
        PropertyKind::Init,
        false,
        shorthand,
        false,
    ))
}

pub(super) fn is_shorthand_property(key: PropertyKey, value: Expr, ast: &Ast<'_>) -> bool {
    let Some(key) = key.as_identifier_name(ast) else {
        return false;
    };
    let ExprData::IdentifierReference(value) = ast.expr_data(value) else {
        return false;
    };
    ast.get_utf8(key.name(ast)) == ast.get_utf8(value.name(ast))
}

pub(super) fn string_expression(ast: &mut Ast<'_>, span: Span, value: &str) -> Expr {
    let value = ast.add_utf8(value);
    ast.expr_string_literal(span, value.into(), AstUtf8::EMPTY)
}

pub(super) fn string_property(ast: &mut Ast<'_>, span: Span, value: &str) -> PropertyKey {
    let value = ast.add_utf8(value);
    PropertyKey::Expr(ast.expr_string_literal(span, value.into(), AstUtf8::EMPTY))
}

pub(super) fn static_member(ast: &mut Ast<'_>, object: Expr, property: &str, span: Span) -> Expr {
    let property = ast.add_utf8(property);
    let property = ast.identifier_name(span, property);
    ast.expr_member_expression(
        span,
        object,
        PropertyKey::IdentifierName(property),
        false,
        false,
    )
}

pub(super) fn import_statement<I>(ast: &mut Ast<'_>, source: &str, specifiers: I) -> Stmt
where
    I: IntoIterator<Item = (&'static str, BoundIdentifier)>,
{
    let mut lowered = Vec::new();
    for (imported, local) in specifiers {
        let imported = ast.add_utf8(imported);
        let imported = ModuleExportName::IdentifierName(ast.identifier_name(DUMMY_SP, imported));
        let local = local.identifier;
        lowered.push(ImportDeclarationSpecifier::ImportSpecifier(
            ast.import_specifier(DUMMY_SP, imported, local, ImportOrExportKind::Value),
        ));
    }
    let specifiers = ast.add_sub_range(lowered);
    let source = ast.add_utf8(source);
    let source = ast.string_literal(DUMMY_SP, source.into(), AstUtf8::EMPTY);
    ast.stmt_import_declaration(
        DUMMY_SP,
        specifiers,
        source,
        SubRange::empty(),
        None,
        ImportOrExportKind::Value,
    )
}

pub(super) fn require_statement(
    ctx: &mut TransformCtx<'_, '_>,
    source: &str,
    local: BoundIdentifier,
) -> Stmt {
    let require = ctx.ast.add_utf8("require");
    let callee = ctx.read_name(require, DUMMY_SP);
    let source = string_expression(ctx.ast, DUMMY_SP, source);
    let init = ctx.call(callee, [Argument::Expr(source)]);
    ctx.var_statement(local.identifier, init)
}

pub(super) fn has_accessor_property(object: ObjectExpression, ast: &Ast<'_>) -> bool {
    object.properties(ast).iter().any(|id| {
        ast.get_node_in_sub_range(id)
            .as_object_property(ast)
            .is_some_and(|property| property.kind(ast) != PropertyKind::Init)
    })
}

pub(super) fn has_proto_property(expression: Expr, ast: &Ast<'_>) -> bool {
    let ExprData::ObjectExpression(object) = ast.expr_data(expression) else {
        return false;
    };
    object.properties(ast).iter().any(|property_id| {
        let property = ast.get_node_in_sub_range(property_id);
        let Some(property) = property.as_object_property(ast) else {
            return false;
        };
        if property.computed(ast) || property.shorthand(ast) {
            return false;
        }
        let key = property.key(ast);
        if let Some(identifier) = key.as_identifier_name(ast) {
            return ast.get_utf8(identifier.name(ast)) == "__proto__";
        }
        key.as_expr(ast)
            .and_then(|expression| expression.as_string_literal(ast))
            .is_some_and(|literal| ast.get_wtf8(literal.value(ast)).as_bytes() == b"__proto__")
    })
}

#[cfg(test)]
mod tests {
    use super::{NameRoot, QualifiedName};

    #[test]
    fn pragma_roots() {
        let path = QualifiedName::parse(Some("import.meta.h"), "React", "createElement");
        assert!(matches!(path.root, NameRoot::ImportMeta));
        assert_eq!(path.properties, Some("h"));

        let path = QualifiedName::parse(Some("this.h"), "React", "createElement");
        assert!(matches!(path.root, NameRoot::This));
        assert_eq!(path.properties, Some("h"));
    }
}
