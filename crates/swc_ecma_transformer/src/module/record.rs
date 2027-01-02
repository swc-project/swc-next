//! Collect only the top-level interface. A request represents one evaluation
//! of a dependency, even if multiple imports and re-exports refer to it.
use bitflags::bitflags;
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, AstUtf8, AstWtf8, BindingIdentifier, Decl, DeclData, ExportDefaultDeclaration,
    ExportDefaultDeclarationKindData, ExportNamedDeclaration, Expr, ImportAttribute,
    ImportDeclaration, ImportDeclarationSpecifierData, ImportOrExportKind, ModuleExportName,
    ModuleExportNameData, Program, Stmt, StmtData, StringLiteral, SubRange, SymbolId, VariableKind,
};

use super::{ImportInterop, ModuleFormat, ModuleOptions};
use crate::{
    Assumptions, TransformerOptions,
    context::{HelperKind, TransformCtx},
    plugins::class::anonymous_function_or_class,
};

#[derive(Hash, PartialEq, Eq)]
struct RequestKey<'a> {
    path: &'a [u8],
    attributes: Vec<(&'a [u8], &'a [u8])>,
}

pub(super) struct Request {
    pub source: StringLiteral,
    pub attributes: SubRange<ImportAttribute>,
    pub binding: AstUtf8,
    /// The original factory parameter when `import = require()` and a
    /// wrapped import share a dependency.
    pub raw: Option<AstUtf8>,
    usage: RequestUsage,
    pub interop: Interop,
}

bitflags! {
    /// Merge all uses of a dependency before choosing a wrapper. A namespace
    /// must expose both the default and the named properties of the source.
    struct RequestUsage: u8 {
        const DEFAULT = 1 << 0;
        const NAMED = 1 << 1;
        const NAMESPACE = Self::DEFAULT.bits() | Self::NAMED.bits();
        const STAR = 1 << 2;
        const RAW = 1 << 3;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Interop {
    None,
    NodeDefault,
    BabelDefault,
    Namespace,
}

impl Interop {
    pub fn wraps(self) -> bool {
        matches!(self, Self::BabelDefault | Self::Namespace)
    }
}

impl Request {
    pub fn referenced(&self) -> bool {
        !self.usage.is_empty()
    }

    pub fn star(&self) -> bool {
        self.usage.contains(RequestUsage::STAR)
    }

    pub fn use_raw(&mut self) {
        self.usage.insert(RequestUsage::RAW);
    }
}

impl RequestUsage {
    fn interop(&self, mode: ImportInterop) -> Interop {
        if !self.contains(Self::DEFAULT) {
            return Interop::None;
        }
        match mode {
            ImportInterop::None => Interop::None,
            // Wildcard exports read named properties from the same binding.
            _ if self.intersects(Self::NAMED | Self::STAR) => Interop::Namespace,
            ImportInterop::Babel => Interop::BabelDefault,
            ImportInterop::Node => Interop::NodeDefault,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Import {
    pub request: usize,
    property: Option<AstWtf8>,
}

#[derive(Clone, Copy)]
pub(super) enum Value {
    Local {
        name: AstUtf8,
        symbol: Option<SymbolId>,
    },
    Import(Import),
}

pub(super) struct Export {
    pub name: AstWtf8,
    pub value: Value,
}

pub(super) struct Module<'a> {
    pub options: ModuleOptions,
    pub assumptions: Assumptions,
    pub requests: Vec<Request>,
    indices: FxHashMap<RequestKey<'a>, usize>,
    pub imports: FxHashMap<SymbolId, Import>,
    pub factories: Vec<(AstUtf8, Import)>,
    pub exports: Vec<Export>,
    pub renamed: FxHashMap<SymbolId, AstUtf8>,
    pub(super) only_module_this: bool,
    pub assignment: bool,
    pub has_syntax: bool,
    pub helpers: Option<usize>,
    pub loader: Option<AstUtf8>,
    pub meta: Option<AstUtf8>,
    pub system: Option<Box<super::systemjs::System<'a>>>,
}

impl<'a> Module<'a> {
    pub fn collect(
        config: &TransformerOptions,
        program: Program,
        jsx_imports: &[SymbolId],
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Self {
        let options = config.module;
        let mut module = Self {
            options,
            assumptions: config.assumptions,
            requests: Vec::new(),
            indices: FxHashMap::default(),
            imports: FxHashMap::default(),
            factories: Vec::new(),
            exports: Vec::new(),
            renamed: FxHashMap::default(),
            only_module_this: false,
            assignment: false,
            has_syntax: false,
            helpers: None,
            loader: None,
            meta: None,
            system: None,
        };
        if options.format == ModuleFormat::CommonJs {
            for name in ["exports", "module", "require", "__filename", "__dirname"] {
                module.reserve(name, ctx);
            }
        }
        let body = program.body(ctx.ast);
        let mut retained = Vec::with_capacity(body.len());
        for slot in body.iter() {
            let stmt = ctx.ast.get_node_in_sub_range(slot);
            match ctx.ast.stmt_data(stmt) {
                StmtData::ImportDeclaration(import) => module.import(import, jsx_imports, ctx),
                StmtData::ExportAllDeclaration(export) => {
                    let request =
                        module.request(export.source(ctx.ast), export.attributes(ctx.ast), ctx);
                    if let Some(name) = export.exported(ctx.ast) {
                        let name = export_name(name, ctx.ast);
                        module.reexport(name, request, None, ctx.ast);
                    } else {
                        module.requests[request].usage.insert(RequestUsage::STAR);
                    }
                }
                StmtData::ExportNamedDeclaration(export) => {
                    if let Some(declaration) = export.declaration(ctx.ast) {
                        module.declaration(declaration, ctx);
                        let value = ctx.inherits_comments(Stmt::Declaration(declaration), stmt);
                        retained.push(value);
                    } else {
                        module.specifiers(export, ctx);
                    }
                }
                StmtData::ExportDefaultDeclaration(export) => {
                    let value = module.default_export(export, ctx);
                    retained.push(ctx.inherits_comments(value, stmt));
                }
                StmtData::TsExportAssignment(_) => {
                    module.assignment = true;
                    retained.push(stmt);
                }
                _ => {
                    retained.push(stmt);
                    continue;
                }
            }
            module.has_syntax = true;
        }
        let body = ctx.ast.add_sub_range(retained);
        program.set_body(ctx.ast, body);
        // The export prologue runs before any dependency, including helpers.
        // Keep Object.defineProperty free in each factory that can emit it.
        if module.has_syntax && !module.assignment && options.format != ModuleFormat::SystemJs {
            module.reserve("Object", ctx);
        }
        // An export can precede its matching import in the source.
        for export in &mut module.exports {
            if let Value::Local {
                symbol: Some(id), ..
            } = export.value
                && let Some(&import) = module.imports.get(&id)
            {
                export.value = Value::Import(import);
            }
        }
        // SystemJS delivers namespaces through its setters. Other formats
        // choose one view per dependency before rewriting any references.
        if options.format != ModuleFormat::SystemJs {
            let mut helpers = false;
            for request in &mut module.requests {
                request.interop = request.usage.interop(options.interop);
                helpers |= request.interop.wraps() || request.star();
            }
            if helpers {
                module.ensure_helpers(ctx);
            }
        }
        ctx.index_allocations();
        module
    }

    fn reserve(&mut self, name: &str, ctx: &mut TransformCtx<'_, 'a>) {
        if let Some(symbol) = ctx.semantic().binding(ctx.program_scope(), name.as_bytes()) {
            let local = ctx.generate_name(&format!("_{name}"), 2);
            self.renamed.insert(symbol, local);
        }
    }

    pub(super) fn request(
        &mut self,
        source: StringLiteral,
        attributes: SubRange<ImportAttribute>,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> usize {
        let path = ctx.ast.get_wtf8(source.value(ctx.ast)).as_bytes();
        let raw = attributes;
        let mut attributes = attributes
            .iter()
            .map(|slot| {
                let attr = ctx.ast.get_node_in_sub_range(slot);
                let key = export_name(attr.key(ctx.ast), ctx.ast);
                let value = attr.value(ctx.ast).value(ctx.ast);
                (
                    ctx.ast.get_wtf8(key).as_bytes(),
                    ctx.ast.get_wtf8(value).as_bytes(),
                )
            })
            .collect::<Vec<_>>();
        attributes.sort_unstable();
        let key = RequestKey { path, attributes };
        if let Some(&index) = self.indices.get(&key) {
            return index;
        }
        let index = self.requests.len();
        self.indices.insert(key, index);
        let stem = if path == swc_next_helpers::MODULE.as_bytes() {
            self.helpers = Some(index);
            "_swc_helpers".to_owned()
        } else {
            let path = std::str::from_utf8(path).unwrap_or("");
            let tail = path.rsplit('/').next().unwrap_or_default();
            let mut name = String::from("_");
            name.extend(
                tail.split('.')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$')),
            );
            if name.len() == 1 {
                name.push_str("dep");
            }
            name
        };
        self.requests.push(Request {
            source,
            attributes: raw,
            binding: ctx.generate_name(&stem, 2),
            raw: None,
            usage: RequestUsage::empty(),
            interop: Interop::None,
        });
        index
    }

    pub fn ensure_helpers(&mut self, ctx: &mut TransformCtx<'_, 'a>) -> usize {
        let index = self.helpers.unwrap_or_else(|| {
            let source = ctx.literal(swc_next_helpers::MODULE);
            self.request(source, SubRange::empty(), ctx)
        });
        self.requests[index].use_raw();
        index
    }

    pub fn helper(&self, kind: HelperKind, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let name = self.requests[self.helpers.expect("module helper request")].binding;
        let object = ctx.read(name);
        ctx.member(object, kind.name())
    }

    pub fn dependencies(&self) -> impl Iterator<Item = &Request> {
        let first = self.helpers;
        first.into_iter().map(|i| &self.requests[i]).chain(
            self.requests
                .iter()
                .enumerate()
                .filter_map(move |(i, request)| (Some(i) != first).then_some(request)),
        )
    }

    fn import(
        &mut self,
        import: ImportDeclaration,
        jsx_imports: &[SymbolId],
        ctx: &mut TransformCtx<'_, 'a>,
    ) {
        if import.import_kind(ctx.ast) == ImportOrExportKind::Type {
            return;
        }
        let request = self.request(import.source(ctx.ast), import.attributes(ctx.ast), ctx);
        for slot in import.specifiers(ctx.ast).iter() {
            let spec = ctx.ast.get_node_in_sub_range(slot);
            let (binding, property) = match ctx.ast.import_declaration_specifier_data(spec) {
                ImportDeclarationSpecifierData::ImportDefaultSpecifier(spec) => (
                    spec.local(ctx.ast),
                    Some(ctx.ast.add_utf8("default").into()),
                ),
                ImportDeclarationSpecifierData::ImportNamespaceSpecifier(spec) => {
                    (spec.local(ctx.ast), None)
                }
                ImportDeclarationSpecifierData::ImportSpecifier(spec) => {
                    if spec.import_kind(ctx.ast) == ImportOrExportKind::Type {
                        continue;
                    }
                    (
                        spec.local(ctx.ast),
                        Some(export_name(spec.imported(ctx.ast), ctx.ast)),
                    )
                }
            };
            let value = self.use_request(request, property, ctx.ast);
            if let Some(symbol) = ctx.semantic().symbol_of(binding.node_id()) {
                if jsx_imports.contains(&symbol) {
                    self.factories.push((binding.name(ctx.ast), value));
                }
                self.imports.insert(symbol, value);
            }
        }
    }

    fn use_request(&mut self, index: usize, property: Option<AstWtf8>, ast: &Ast<'a>) -> Import {
        let request = &mut self.requests[index];
        request.usage |= match property {
            _ if self.helpers == Some(index) => RequestUsage::RAW,
            None => RequestUsage::NAMESPACE,
            Some(name) if ast.get_wtf8(name).as_bytes() == b"default" => RequestUsage::DEFAULT,
            Some(_) => RequestUsage::NAMED,
        };
        Import {
            request: index,
            property,
        }
    }

    fn reexport(&mut self, name: AstWtf8, request: usize, key: Option<AstWtf8>, ast: &Ast<'a>) {
        let value = self.use_request(request, key, ast);
        self.exports.push(Export {
            name,
            value: Value::Import(value),
        });
    }

    fn specifiers(&mut self, export: ExportNamedDeclaration, ctx: &mut TransformCtx<'_, 'a>) {
        let request = export
            .source(ctx.ast)
            .map(|src| self.request(src, export.attributes(ctx.ast), ctx));
        for slot in export.specifiers(ctx.ast).iter() {
            let spec = ctx.ast.get_node_in_sub_range(slot);
            if spec.export_kind(ctx.ast) == ImportOrExportKind::Type {
                continue;
            }
            let name = export_name(spec.exported(ctx.ast), ctx.ast);
            let local = spec.local(ctx.ast);
            if let Some(request) = request {
                let key = export_name(local, ctx.ast);
                self.reexport(name, request, Some(key), ctx.ast);
            } else if let Some(id) = local.as_identifier_name(ctx.ast) {
                let local = id.name(ctx.ast);
                let symbol = ctx.reference_symbol(id.node_id()).or_else(|| {
                    ctx.semantic()
                        .binding(ctx.program_scope(), ctx.ast.get_utf8(local).as_bytes())
                });
                self.exports.push(Export {
                    name,
                    value: Value::Local {
                        name: local,
                        symbol,
                    },
                });
            }
        }
    }

    fn local(
        &mut self,
        binding: BindingIdentifier,
        exported: Option<AstWtf8>,
        ctx: &TransformCtx<'_, '_>,
    ) {
        let name = binding.name(ctx.ast);
        let symbol = ctx.semantic().symbol_of(binding.node_id());
        self.exports.push(Export {
            name: exported.unwrap_or_else(|| name.into()),
            value: Value::Local { name, symbol },
        });
    }

    fn declaration(&mut self, decl: Decl, ctx: &TransformCtx<'_, '_>) {
        match ctx.ast.decl_data(decl) {
            DeclData::Function(f) => {
                if let Some(id) = f.id(ctx.ast) {
                    self.local(id, None, ctx);
                }
            }
            DeclData::Class(c) => {
                if let Some(id) = c.id(ctx.ast) {
                    self.local(id, None, ctx);
                }
            }
            DeclData::VariableDeclaration(decl) => {
                for slot in decl.declarators(ctx.ast).iter() {
                    let pattern = ctx.ast.get_node_in_sub_range(slot).id(ctx.ast);
                    for id in ctx.binding_names(pattern) {
                        self.local(id, None, ctx);
                    }
                }
            }
            _ => {}
        }
    }

    fn default_export(
        &mut self,
        export: ExportDefaultDeclaration,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Stmt {
        let name = ctx.ast.add_utf8("default").into();
        let (id, stmt) = match ctx
            .ast
            .export_default_declaration_kind_data(export.declaration(ctx.ast))
        {
            ExportDefaultDeclarationKindData::Function(f) => {
                let id = f.id(ctx.ast).unwrap_or_else(|| ctx.fresh("_default"));
                f.set_id(ctx.ast, Some(id));
                (id, Stmt::Declaration(Decl::Function(f)))
            }
            ExportDefaultDeclarationKindData::Class(c) => {
                if let Some(id) = c.id(ctx.ast) {
                    (id, Stmt::Declaration(Decl::Class(c)))
                } else {
                    ctx.convert_class_to_expression(c);
                    default_value(Expr::Class(c), ctx)
                }
            }
            ExportDefaultDeclarationKindData::Expr(value) => default_value(value, ctx),
            _ => return Stmt::ExportDefaultDeclaration(export),
        };
        ctx.index_allocations();
        self.local(id, Some(name), ctx);
        stmt
    }

    /// A Node default-only import reads the dependency itself. A mixed
    /// request reads its default through the shared namespace.
    pub fn import_binding(&self, import: Import) -> (AstUtf8, Option<AstWtf8>) {
        let request = &self.requests[import.request];
        let property = if request.interop == Interop::NodeDefault {
            None
        } else {
            import.property
        };
        (request.binding, property)
    }

    pub fn read(&self, value: Value, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        match value {
            Value::Local { name, symbol } => {
                if let Some(symbol) = symbol
                    && let Some(&local) = self.renamed.get(&symbol)
                {
                    return ctx.read(local);
                }
                ctx.read(name)
            }
            Value::Import(import) => {
                let (binding, property) = self.import_binding(import);
                let object = ctx.read(binding);
                if let Some(key) = property {
                    ctx.property(object, key)
                } else {
                    object
                }
            }
        }
    }
}

fn default_value(value: Expr, ctx: &mut TransformCtx<'_, '_>) -> (BindingIdentifier, Stmt) {
    // Let the engine infer "default" before any static initializers run.
    let value = if anonymous_function_or_class(value, ctx.ast) {
        let object = ctx.object([("default", value)]);
        ctx.member(object, "default")
    } else {
        value
    };
    let id = ctx.fresh("_default");
    let stmt = ctx.binding_statement(VariableKind::Const, id, Some(value));
    (id, stmt)
}

pub(super) fn export_name(name: ModuleExportName, ast: &Ast<'_>) -> AstWtf8 {
    match ast.module_export_name_data(name) {
        ModuleExportNameData::IdentifierName(id) => id.name(ast).into(),
        ModuleExportNameData::StringLiteral(lit) => lit.value(ast),
    }
}
