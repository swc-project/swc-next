//! Resolve runtime uses while types and JSX dependencies are still visible.
//! Erase annotations and emit value declarations during the shared walk.
//!
//! `cargo run --example typescript`
//!
//! ```ts
#![doc = include_str!("../../../examples/typescript/input.ts")]
//! ```

mod analysis;
mod lower;
mod options;

pub(crate) use lower::TypeScript;
pub use options::{JsxImportOptions, TypeScriptOptions};

bitflags::bitflags! {
    /// File-wide reasons for inspecting a statement list or an expression.
    #[derive(Clone, Copy, Default)]
    pub(crate) struct Syntax: u8 {
        const ENUM = 1 << 0;
        const CONST_ENUM = 1 << 1;
        const NAMESPACE = 1 << 2;
        const IMPORT_EQUALS = 1 << 3;
        const ERASABLE_DECLARATION = 1 << 4;
        const EXPRESSION_WRAPPER = 1 << 5;
        const PARAMETER_PROPERTY = 1 << 6;
        const TYPE_ARGUMENTS = 1 << 7;

        // Namespaces and enums also introduce expression rewrites. Import
        // aliases can refer to those declarations in the runtime plan.
        const ENUMS = Self::ENUM.bits() | Self::CONST_ENUM.bits();
        const RUNTIME_DECLARATIONS = Self::ENUMS.bits() | Self::NAMESPACE.bits() | Self::IMPORT_EQUALS.bits();
        const STATEMENTS = Self::RUNTIME_DECLARATIONS.bits() | Self::ERASABLE_DECLARATION.bits();
        const EXPRESSIONS = Self::RUNTIME_DECLARATIONS.bits() | Self::EXPRESSION_WRAPPER.bits();
    }
}

#[cfg(feature = "checks")]
pub(crate) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::{ImportOrExportKind, NodeKind as K, NodeKindData as N, NodeKindSet};

    if checks.options.typescript.is_none() {
        return;
    }
    // Parameter decorators may be preserved independently of type erasure.
    checks.absent_set(
        "TypeScript",
        NodeKindSet::TS_TYPES.union(NodeKindSet::of(&[
            K::TsFunction,
            K::TsMethodDefinition,
            K::TsParameterProperty,
            K::TsEnumDeclaration,
            K::TsModuleDeclaration,
            K::TsImportEqualsDeclaration,
            K::TsExportAssignment,
            K::TsAsExpression,
            K::TsSatisfiesExpression,
            K::TsTypeAssertion,
            K::TsNonNullExpression,
            K::TsInstantiationExpression,
        ])),
    );
    checks.reject(
        "TypeScript",
        &[
            K::ImportDeclaration,
            K::ImportSpecifier,
            K::ExportNamedDeclaration,
            K::ExportSpecifier,
            K::ExportAllDeclaration,
            K::VariableDeclaration,
            K::Class,
            K::PropertyDefinition,
            K::FormalParameter,
        ],
        |ast, node, _| match node {
            N::ImportDeclaration(n) => n.import_kind(ast) == ImportOrExportKind::Type,
            N::ImportSpecifier(n) => n.import_kind(ast) == ImportOrExportKind::Type,
            N::ExportNamedDeclaration(n) => n.export_kind(ast) == ImportOrExportKind::Type,
            N::ExportSpecifier(n) => n.export_kind(ast) == ImportOrExportKind::Type,
            N::ExportAllDeclaration(n) => n.export_kind(ast) == ImportOrExportKind::Type,
            N::VariableDeclaration(n) => n.declare(ast),
            N::Class(n) => n.declare(ast) || n.r#abstract(ast),
            N::PropertyDefinition(n) => {
                n.declare(ast)
                    || n.r#abstract(ast)
                    || n.readonly(ast)
                    || n.definite(ast)
                    || n.optional(ast)
            }
            N::FormalParameter(n) => n.optional(ast),
            _ => false,
        },
    );
}
