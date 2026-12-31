/// Import elision and runtime declarations for single-file TypeScript lowering.
#[derive(Debug, Default, Clone, Eq, Hash, PartialEq)]
pub struct TypeScriptOptions {
    /// Keep imports and exports without an explicit `type` modifier and
    /// disable const enum inlining and removal. Empty clauses such as
    /// `import {} from "pkg"` load the module in either mode.
    pub verbatim_module_syntax: bool,
    /// Retain const enum declarations while allowing eligible reads to inline.
    /// Only unexported const enums are candidates for removal.
    pub preserve_const_enums: bool,
    /// Implicit dependencies when JSX is left for a later transform.
    pub jsx: JsxImportOptions,
}

/// Keep imports used only by preserved JSX. When JSX is lowered in the
/// same traversal, the resolved JSX runtime supplies these dependencies.
#[derive(Debug, Default, Clone, Eq, Hash, PartialEq)]
pub struct JsxImportOptions {
    /// Element factory whose root binding must remain available.
    pub pragma: Option<String>,
    /// Fragment expression whose root binding must remain available.
    pub pragma_frag: Option<String>,
}
