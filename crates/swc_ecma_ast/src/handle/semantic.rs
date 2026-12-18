use crate::SourceType;

swc_next_allocator::define_nonmax_u32_index_type! {
    pub struct SymbolId;
}

swc_next_allocator::define_nonmax_u32_index_type! {
    /// Identifier for a semantic reference.
    pub struct ReferenceId;
}

swc_next_allocator::define_nonmax_u32_index_type! {
    /// Identifier for a lexical scope.
    pub struct ScopeId;
}

impl ScopeId {
    /// The global scope at the root of every semantic scope tree.
    pub const ROOT: Self = Self::from_usize(0);

    /// The module wrapper scope, present for module source types.
    /// Shares its numeric ID with [`Self::COMMONJS`].
    pub const MODULE: Self = Self::from_usize(1);

    /// The function wrapper scope, present for CommonJS source types.
    /// Shares its numeric ID with [`Self::MODULE`].
    pub const COMMONJS: Self = Self::MODULE;

    /// The program's top-level scope for the resolved source type.
    /// Returns [`Self::ROOT`] for scripts, [`Self::MODULE`] for ES modules,
    /// or [`Self::COMMONJS`] for CommonJS.
    ///
    /// # Panics
    /// Panics for [`SourceType::Unambiguous`]; use the parsed AST's source type.
    pub const fn program(source_type: SourceType) -> Self {
        match source_type {
            SourceType::Script => Self::ROOT,
            SourceType::Module => Self::MODULE,
            SourceType::CommonJs => Self::COMMONJS,
            SourceType::Unambiguous => {
                panic!("program scope requires a resolved source type")
            }
        }
    }
}
