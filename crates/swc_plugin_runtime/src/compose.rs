use std::{collections::HashSet, convert::Infallible};

use anyhow::{Context, Result, bail, ensure};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, DataCountSection, DataSection, ElementSection, EntityType,
    ExportKind, ExportSection, Function, FunctionSection, GlobalSection, GlobalType, ImportSection,
    Instruction, MemorySection, MemoryType, Module, NameMap, NameSection, TableSection,
    TypeSection, ValType,
    reencode::{self, Error, Reencode},
};
use wasmparser::{
    Encoding, ExternalKind, FuncType, KnownCustom, Name, Operator, Parser, Payload, TypeRef,
};

use self::layout::{Allocation, Binding, SideModule};
use super::{PLUGIN_OPTIONS_IMPORT_MODULE, PLUGIN_OPTIONS_IMPORT_NAME, WasmPlugin};

mod layout;

const HOST_FUNCTIONS: u32 = 1;
const TRANSFORM_PREFIX: &str = "swc_guest_transform.";

fn transform_export(index: u32) -> String {
    format!("{TRANSFORM_PREFIX}{index}")
}

/// A relinked provider and the guest entry points it exports.
pub struct LinkedModule {
    /// Module bytes to instantiate with the host's options import.
    pub wasm: Box<[u8]>,
    /// Transform export names, in the order of the plugins passed to [`Prepared::relink`].
    pub plugin_exports: Vec<String>,
}

/// The bundled AST provider, prepared once and reusable across plugin instances.
pub struct Prepared {
    bytes: &'static [u8],
    info: ModuleInfo,
    stack_pointer: u32,
    heap: HeapExports,
}

impl Prepared {
    /// Prepare the bundled AST provider.
    pub fn new() -> Result<Self> {
        prepare(super::provider::get()).context("preparing the bundled AST provider")
    }

    /// Validate a single Wasm plugin against this provider.
    ///
    /// # Safety
    /// The plugin must be trusted, use the matching SDK, and preserve AST handle
    /// invariants, enum discriminants, source bytes, and a valid program root.
    /// It must return ownership of the live AST without retaining borrows across calls.
    pub unsafe fn compile(&self, wasm: &[u8]) -> Result<WasmPlugin> {
        validate_plugin(self, wasm).context("preparing Wasm plugin")?;
        Ok(WasmPlugin { wasm: wasm.into() })
    }

    /// Relink the provider and plugins in order, exporting their entry points as
    /// `swc_guest_transform.{index}`. This export prefix is reserved in input modules.
    /// The host must instantiate the result with its own `env.swc_plugin_get_options` import.
    pub fn relink(&self, plugins: &[WasmPlugin]) -> Result<LinkedModule> {
        link(self, plugins.iter().map(WasmPlugin::bytes)).context("relinking Wasm plugins")
    }
}

struct HeapExports {
    alloc: u32,
    dealloc: u32,
    realloc: u32,
}

fn prepare(bytes: &'static [u8]) -> Result<Prepared> {
    let info = ModuleInfo::read(bytes, None)?;
    ensure!(
        info.imports.len() == HOST_FUNCTIONS as usize,
        "the main AST provider must reserve the host options import"
    );
    let import = &info.imports[0];
    ensure!(
        import.module.as_ref() == PLUGIN_OPTIONS_IMPORT_MODULE
            && import.name.as_ref() == PLUGIN_OPTIONS_IMPORT_NAME,
        "unexpected provider import {}.{}",
        import.module,
        import.name
    );
    let ty = info
        .types
        .get(import.ty as usize)
        .context("missing provider import type")?;
    ensure!(
        ty.params() == [wasmparser::ValType::I32] && ty.results() == [wasmparser::ValType::I64],
        "invalid provider host import signature"
    );
    let stack_pointer = info
        .stack_pointer
        .context("missing provider __stack_pointer")?;
    let heap = HeapExports {
        alloc: info.defined_export("swc_provider_heap_alloc")?,
        dealloc: info.defined_export("swc_provider_heap_dealloc")?,
        realloc: info.defined_export("swc_provider_heap_realloc")?,
    };
    Ok(Prepared {
        info,
        bytes,
        stack_pointer,
        heap,
    })
}

/// Validate a single Wasm plugin without linking it.
fn validate_plugin(provider: &Prepared, bytes: &[u8]) -> Result<()> {
    let mut side = SideModule::read_header(bytes).context("expected a Wasm plugin side module")?;
    let guest = ModuleInfo::read(bytes, Some(&mut side))?;
    validate_guest(provider, &guest, &side)?;
    Ok(())
}

fn validate_guest(
    provider: &Prepared,
    guest: &ModuleInfo,
    side: &SideModule,
) -> Result<(u32, Vec<u32>)> {
    let entry = guest.defined_export("swc_guest_transform")?;
    let ty = guest.function_type(entry)?;
    ensure!(
        ty.params() == [wasmparser::ValType::I32] && ty.results().is_empty(),
        "invalid swc_guest_transform signature"
    );
    ensure!(
        side.table.is_some() || side.allocation().table_size == 0,
        "missing plugin table import"
    );
    ensure!(
        side.table.is_none_or(|t| t.maximum.is_none()),
        "plugin must accept a growable table"
    );
    let roots = resolve(guest, provider)?;
    Ok((entry, roots))
}

/// Relink the provider and every plugin into one self-contained module.
fn link<'a>(
    provider: &Prepared,
    plugins: impl ExactSizeIterator<Item = &'a [u8]>,
) -> Result<LinkedModule> {
    ensure!(plugins.len() != 0, "expected at least one Wasm plugin");
    let mut plugin_exports = Vec::with_capacity(plugins.len());
    let mut sections = Sections::default();
    let mut init = Function::new([]);

    let mut provider_map = Indices {
        imports: vec![0],
        functions: HOST_FUNCTIONS,
        ..Indices::default()
    };
    sections.add(&provider.info, provider.bytes, &mut provider_map, None)?;
    let mut memory = MemoryType::from(provider.info.memory);
    let mut table_min = match provider.info.table {
        Some(t) => u32::try_from(t.initial)
            .context("provider table exceeds wasm32 limits")?
            .max(1),
        None => 1,
    };
    if let Some(start) = provider.info.start {
        provider_map.call_init(&mut init, &provider.info, start)?;
    }

    for (index, bytes) in plugins.enumerate() {
        let plugin_index = u32::try_from(index).context("too many Wasm plugins")?;
        let mut side =
            SideModule::read_header(bytes).context("expected a Wasm plugin side module")?;
        let guest = ModuleInfo::read(bytes, Some(&mut side))?;
        let (entry, roots) = validate_guest(provider, &guest, &side)?;
        let layout = side.allocation();

        memory.minimum = memory.minimum.max(guest.memory.initial);
        memory.maximum = match (memory.maximum, guest.memory.maximum) {
            (Some(current), Some(guest)) => Some(current.min(guest)),
            (current, None) => current,
            (None, Some(guest)) => Some(guest),
        };
        if let Some(maximum) = memory.maximum {
            ensure!(memory.minimum <= maximum, "incompatible Wasm memory bounds");
        }

        let table_base = table_min
            .max(1)
            .checked_next_multiple_of(layout.table_align)
            .context("plugin table alignment overflow")?;
        if layout.table_size != 0 {
            table_min = table_base
                .checked_add(layout.table_size)
                .context("plugin table overflow")?;
        }
        if let Some(table) = &side.table {
            let minimum =
                u32::try_from(table.initial).context("plugin table exceeds wasm32 limits")?;
            table_min = table_min.max(minimum);
        }

        let memory_base = sections.globals.len();
        sections
            .globals
            .global(i32_global(true), &ConstExpr::i32_const(0));
        let mut map = Indices {
            bindings: &side.bindings,
            memory_base,
            stack_pointer: provider.stack_pointer,
            table_base,
            plugin_index,
            rewrite_options_call: true,
            ref_funcs: HashSet::new(),
            imports: roots,
            functions: HOST_FUNCTIONS + sections.functions.len(),
            types: sections.types.len(),
            globals: sections.globals.len(),
            data: sections.data.len(),
            elements: sections.elements.len(),
        };
        emit_allocation(
            &mut init,
            &layout,
            memory_base,
            HOST_FUNCTIONS + provider.heap.alloc,
        );
        sections.add(&guest, bytes, &mut map, Some(&mut init))?;
        for index in [
            guest.start,
            guest.exports.get("__wasm_apply_data_relocs").copied(),
            guest.exports.get("__wasm_call_ctors").copied(),
        ]
        .into_iter()
        .flatten()
        {
            map.call_init(&mut init, &guest, index)?;
        }
        let name = transform_export(plugin_index);
        sections
            .exports
            .export(&name, ExportKind::Func, map.functions + entry);
        plugin_exports.push(name);
    }

    sections.memories.memory(memory);
    sections.tables.table(wasm_encoder::TableType {
        element_type: wasm_encoder::RefType::FUNCREF,
        table64: false,
        minimum: u64::from(table_min),
        maximum: None,
        shared: false,
    });
    sections.exports.export("memory", ExportKind::Memory, 0);
    for name in [
        "swc_provider_host_abi_version",
        "swc_provider_host_input_alloc",
        "swc_provider_host_prepare_input_ast",
        "swc_provider_host_prepare_input_metadata",
        "swc_provider_input_commit",
        "swc_provider_input_sync",
        "swc_provider_host_input_drop",
        "swc_provider_heap_alloc",
    ] {
        sections.exports.export(
            name,
            ExportKind::Func,
            HOST_FUNCTIONS + provider.info.defined_export(name)?,
        );
    }

    let init_index = HOST_FUNCTIONS + sections.function(init, &[], &[]);
    sections
        .exports
        .export("swc_provider_host_init", ExportKind::Func, init_index);
    let options_type = provider.info.imports[0].ty;
    sections.imports.import(
        PLUGIN_OPTIONS_IMPORT_MODULE,
        PLUGIN_OPTIONS_IMPORT_NAME,
        EntityType::Function(options_type),
    );
    let mut names = NameSection::new();
    names.functions(&sections.names);
    let mut module = Module::new();
    module.section(&sections.types);
    module.section(&sections.imports);
    module.section(&sections.functions);
    if !sections.tables.is_empty() {
        module.section(&sections.tables);
    }
    if !sections.memories.is_empty() {
        module.section(&sections.memories);
    }
    module
        .section(&sections.globals)
        .section(&sections.exports)
        .section(&sections.elements);
    if sections.needs_data_count {
        module.section(&DataCountSection {
            count: sections.data.len(),
        });
    }
    module
        .section(&sections.code)
        .section(&sections.data)
        .section(&names);
    Ok(LinkedModule {
        wasm: module.finish().into_boxed_slice(),
        plugin_exports,
    })
}

fn emit_allocation(init: &mut Function, layout: &Allocation, base: u32, alloc: u32) {
    if layout.memory_size == 0 {
        return;
    }
    let size = layout.memory_size;
    let align = layout.memory_align;
    init.instruction(&Instruction::I32Const(size as i32));
    init.instruction(&Instruction::I32Const(align as i32));
    init.instruction(&Instruction::Call(alloc));
    init.instruction(&Instruction::GlobalSet(base));
    // The provider allocator returns 0 on failure; trap during instantiation
    // instead of letting the plugin run against an invalid base.
    init.instruction(&Instruction::GlobalGet(base));
    init.instruction(&Instruction::I32Eqz);
    init.instruction(&Instruction::If(BlockType::Empty));
    init.instruction(&Instruction::Unreachable);
    init.instruction(&Instruction::End);
    if align > 1 {
        init.instruction(&Instruction::GlobalGet(base));
        init.instruction(&Instruction::I32Const((align - 1) as i32));
        init.instruction(&Instruction::I32And);
        init.instruction(&Instruction::I32Const(0));
        init.instruction(&Instruction::I32Ne);
        init.instruction(&Instruction::If(BlockType::Empty));
        init.instruction(&Instruction::Unreachable);
        init.instruction(&Instruction::End);
    }
    init.instruction(&Instruction::GlobalGet(base));
    init.instruction(&Instruction::I32Const(0));
    init.instruction(&Instruction::I32Const(size as i32));
    init.instruction(&Instruction::MemoryFill(0));
}

struct Import {
    module: Box<str>,
    name: Box<str>,
    ty: u32,
}

struct ModuleInfo {
    imports: Vec<Import>,
    exports: std::collections::HashMap<Box<str>, u32>,
    types: Vec<FuncType>,
    functions: Vec<u32>,
    table: Option<wasmparser::TableType>,
    needs_data_count: bool,
    stack_pointer: Option<u32>,
    memory: wasmparser::MemoryType,
    start: Option<u32>,
}

impl ModuleInfo {
    fn read(bytes: &[u8], mut side: Option<&mut SideModule>) -> Result<Self> {
        let mut imports = Vec::new();
        let mut exports = std::collections::HashMap::new();
        let mut types = Vec::new();
        let mut functions = Vec::new();
        let mut globals = Vec::new();
        let mut stack_pointer = None;
        let mut table = None;
        let mut memory = None;
        let mut needs_data_count = false;
        let mut start = None;
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::Version { encoding, .. } => {
                    ensure!(encoding == Encoding::Module, "expected a core Wasm module")
                }
                Payload::TypeSection(section) => {
                    types = section
                        .into_iter_err_on_gc_types()
                        .collect::<std::result::Result<_, _>>()?
                }
                Payload::ImportSection(section) => {
                    for import in section.into_imports() {
                        let import = import?;
                        let TypeRef::Func(ty) = import.ty else {
                            let layout = side.as_deref_mut().with_context(|| {
                                format!(
                                    "unsupported provider import {}.{}",
                                    import.module, import.name
                                )
                            })?;
                            if let ("env", "memory", TypeRef::Memory(ty)) =
                                (import.module, import.name, import.ty)
                            {
                                ensure!(memory.replace(ty).is_none(), "multiple plugin memories");
                            } else {
                                layout.import(import)?;
                            }
                            continue;
                        };
                        imports.push(Import {
                            module: import.module.into(),
                            name: import.name.into(),
                            ty,
                        });
                    }
                }
                Payload::FunctionSection(section) => {
                    functions = section.into_iter().collect::<std::result::Result<_, _>>()?
                }
                Payload::TableSection(s) => {
                    ensure!(
                        side.is_none() && s.count() == 1,
                        "expected a single provider table"
                    );
                    let t = s.into_iter().next().unwrap()?;
                    ensure!(
                        !t.ty.table64
                            && !t.ty.shared
                            && t.ty.element_type == wasmparser::RefType::FUNCREF
                            && matches!(t.init, wasmparser::TableInit::RefNull),
                        "expected an ordinary provider funcref table"
                    );
                    table = Some(t.ty);
                }
                Payload::MemorySection(section) => {
                    ensure!(
                        side.is_none() && section.count() == 1,
                        "expected one provider memory"
                    );
                    memory = section.into_iter().next().transpose()?;
                }
                Payload::GlobalSection(section) => {
                    for global in section {
                        globals.push(global?.ty);
                    }
                }
                Payload::ExportSection(section) => {
                    for export in section {
                        let export = export?;
                        ensure!(
                            !export.name.starts_with(TRANSFORM_PREFIX),
                            "reserved transform export {} in input module",
                            export.name
                        );
                        if export.kind == ExternalKind::Func {
                            exports.insert(export.name.into(), export.index);
                        } else if side.is_none()
                            && export.kind == ExternalKind::Global
                            && export.name == "__stack_pointer"
                        {
                            stack_pointer = Some(export.index);
                        }
                    }
                }
                Payload::ElementSection(section) => {
                    if let Some(side) = side.as_deref() {
                        for element in section {
                            side.elements(element?)?;
                        }
                    }
                }
                Payload::DataCountSection { .. } => needs_data_count = true,
                Payload::DataSection(section) => {
                    if let Some(layout) = side.as_deref_mut() {
                        needs_data_count |= section.count() != 0;
                        for (i, segment) in section.into_iter().enumerate() {
                            layout.data(i as u32, segment?)?;
                        }
                    }
                }
                Payload::TagSection(_) => bail!("plugin modules cannot define exception tags"),
                Payload::StartSection { func, .. } => start = Some(func),
                _ => {}
            }
        }
        if let Some(i) = stack_pointer {
            let ty = globals
                .get(i as usize)
                .context("invalid provider stack pointer")?;
            ensure!(
                ty.content_type == wasmparser::ValType::I32 && ty.mutable && !ty.shared,
                "expected mutable wasm32 __stack_pointer"
            );
        }
        let memory = memory.context("missing Wasm memory")?;
        ensure!(
            !memory.memory64 && !memory.shared && memory.page_size_log2.is_none(),
            "expected an ordinary wasm32 linear memory"
        );
        Ok(Self {
            imports,
            exports,
            types,
            functions,
            table,
            needs_data_count,
            stack_pointer,
            memory,
            start,
        })
    }

    fn function_type(&self, defined: u32) -> Result<&FuncType> {
        self.functions
            .get(defined as usize)
            .and_then(|i| self.types.get(*i as usize))
            .context("missing function type")
    }

    fn defined_export(&self, name: &str) -> Result<u32> {
        let index = self
            .exports
            .get(name)
            .with_context(|| format!("missing export {name}"))?
            .checked_sub(self.imports.len() as u32)
            .context("re-exported imports are not supported")?;
        self.function_type(index)?;
        Ok(index)
    }
}

fn resolve(guest: &ModuleInfo, provider: &Prepared) -> Result<Vec<u32>> {
    guest
        .imports
        .iter()
        .map(|import| {
            if import.module.as_ref() == PLUGIN_OPTIONS_IMPORT_MODULE {
                ensure!(
                    import.name.as_ref() == PLUGIN_OPTIONS_IMPORT_NAME,
                    "unresolved import {}.{}",
                    import.module,
                    import.name
                );
                let ty = guest
                    .types
                    .get(import.ty as usize)
                    .context("missing import type")?;
                ensure!(
                    ty.params() == [wasmparser::ValType::I32]
                        && ty.results() == [wasmparser::ValType::I64],
                    "incompatible signature for {}",
                    import.name
                );
                return Ok(0);
            }
            ensure!(
                import.module.as_ref() == "swc_ast",
                "unresolved import {}.{}",
                import.module,
                import.name
            );
            let index = match import.name.as_ref() {
                "swc_provider_heap_alloc" => provider.heap.alloc,
                "swc_provider_heap_dealloc" => provider.heap.dealloc,
                "swc_provider_heap_realloc" => provider.heap.realloc,
                name => provider.info.defined_export(name)?,
            };
            let ty = provider.info.function_type(index)?;
            ensure!(
                Some(ty) == guest.types.get(import.ty as usize)
                    && ty
                        .params()
                        .iter()
                        .chain(ty.results())
                        .all(|t| !t.is_reference_type()),
                "incompatible signature for {}",
                import.name
            );
            Ok(HOST_FUNCTIONS + index)
        })
        .collect()
}

#[derive(Default)]
struct Indices<'a> {
    bindings: &'a [Binding],
    memory_base: u32,
    stack_pointer: u32,
    table_base: u32,
    plugin_index: u32,
    rewrite_options_call: bool,
    ref_funcs: HashSet<u32>,
    imports: Vec<u32>,
    functions: u32,
    types: u32,
    globals: u32,
    data: u32,
    elements: u32,
}

impl Reencode for Indices<'_> {
    type Error = Infallible;

    fn function_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        let n = self.imports.len() as u32;
        Ok(if i < n {
            self.imports[i as usize]
        } else {
            self.functions + i - n
        })
    }
    fn type_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        Ok(self.types + i)
    }
    fn global_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        match self.bindings.get(i as usize) {
            Some(Binding::Stack) => Ok(self.stack_pointer),
            Some(Binding::MemoryBase) => Ok(self.memory_base),
            Some(Binding::TableBase) => Err(Error::InvalidConstExpr),
            None => Ok(self.globals + (i - self.bindings.len() as u32)),
        }
    }
    fn instruction<'a>(&mut self, op: Operator<'a>) -> Result<Instruction<'a>, Error<Self::Error>> {
        if let Operator::GlobalGet { global_index } = op
            && self.bindings.get(global_index as usize) == Some(&Binding::TableBase)
        {
            return Ok(Instruction::I32Const(self.table_base as i32));
        }
        if let Operator::RefFunc { function_index } = op {
            self.ref_funcs.insert(function_index);
        }
        reencode::utils::instruction(self, op)
    }
    fn data_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        Ok(self.data + i)
    }
    fn element_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        Ok(self.elements + i)
    }
}

#[derive(Default)]
struct Sections {
    imports: ImportSection,
    exports: ExportSection,
    memories: MemorySection,
    needs_data_count: bool,
    types: TypeSection,
    functions: FunctionSection,
    tables: TableSection,
    globals: GlobalSection,
    elements: ElementSection,
    code: CodeSection,
    data: DataSection,
    names: NameMap,
}

fn i32_global(mutable: bool) -> GlobalType {
    GlobalType {
        val_type: ValType::I32,
        mutable,
        shared: false,
    }
}

impl Sections {
    // A plugin global initialized from a base global cannot remain a constant
    // expression after merging, so initialize it from the start function.
    fn relocated_global(
        &mut self,
        map: &mut Indices,
        g: wasmparser::Global<'_>,
        init: &mut Function,
    ) -> Result<()> {
        let mut ty = map.global_type(g.ty)?;
        let zero = match ty.val_type {
            ValType::I32 => ConstExpr::i32_const(0),
            ValType::I64 => ConstExpr::i64_const(0),
            ValType::F32 => ConstExpr::f32_const(0.0.into()),
            ValType::F64 => ConstExpr::f64_const(0.0.into()),
            ValType::V128 => ConstExpr::v128_const(0),
            ValType::Ref(t) if t.nullable => ConstExpr::ref_null(t.heap_type),
            _ => bail!("unsupported relocatable global type"),
        };
        let index = self.globals.len();
        ty.mutable = true;
        self.globals.global(ty, &zero);
        let mut ops = g.init_expr.get_operators_reader();
        while !ops.is_end_then_eof() {
            init.instruction(&map.instruction(ops.read()?)?);
        }
        init.instruction(&Instruction::GlobalSet(index));
        Ok(())
    }

    fn plugin_elements(
        &mut self,
        map: &mut Indices,
        section: wasmparser::ElementSectionReader<'_>,
    ) -> Result<()> {
        for element in section {
            let wasmparser::Element { kind, items, .. } = element?;
            let items = map.element_items(items)?;
            match kind {
                wasmparser::ElementKind::Active {
                    table_index,
                    offset_expr,
                } => {
                    let offset = layout::offset(offset_expr, map.bindings, Binding::TableBase)?;
                    let base = map
                        .table_base
                        .checked_add(offset)
                        .context("plugin table overflow")?;
                    self.elements
                        .active(table_index, &ConstExpr::i32_const(base as i32), items);
                }
                wasmparser::ElementKind::Passive => {
                    self.elements.passive(items);
                }
                wasmparser::ElementKind::Declared => {
                    self.elements.declared(items);
                }
            }
        }
        Ok(())
    }

    fn plugin_data(
        &mut self,
        map: &mut Indices,
        section: wasmparser::DataSectionReader<'_>,
        init: &mut Function,
    ) -> Result<()> {
        for datum in section {
            let wasmparser::Data { kind, data, .. } = datum?;
            let index = self.data.len();
            match kind {
                wasmparser::DataKind::Active {
                    memory_index,
                    offset_expr,
                } => {
                    ensure!(memory_index == 0, "expected data in the shared memory");
                    let offset = layout::offset(offset_expr, map.bindings, Binding::MemoryBase)?;
                    let len = u32::try_from(data.len())?;
                    self.data.passive(data.iter().copied());
                    if len != 0 {
                        init.instruction(&Instruction::GlobalGet(map.memory_base));
                        if offset != 0 {
                            init.instruction(&Instruction::I32Const(offset as i32));
                            init.instruction(&Instruction::I32Add);
                        }
                        init.instruction(&Instruction::I32Const(0));
                        init.instruction(&Instruction::I32Const(len as i32));
                        init.instruction(&Instruction::MemoryInit {
                            mem: 0,
                            data_index: index,
                        });
                        init.instruction(&Instruction::DataDrop(index));
                        self.needs_data_count = true;
                    }
                }
                wasmparser::DataKind::Passive => {
                    self.data.passive(data.iter().copied());
                }
            }
        }
        Ok(())
    }

    fn function(&mut self, mut body: Function, params: &[ValType], results: &[ValType]) -> u32 {
        let index = self.functions.len();
        self.functions.function(self.types.len());
        self.types
            .ty()
            .function(params.iter().copied(), results.iter().copied());
        body.instruction(&Instruction::End);
        self.code.function(&body);
        index
    }

    fn add(
        &mut self,
        info: &ModuleInfo,
        bytes: &[u8],
        map: &mut Indices,
        mut start: Option<&mut Function>,
    ) -> Result<()> {
        self.needs_data_count |= info.needs_data_count;
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::TypeSection(s) => map.parse_type_section(&mut self.types, s)?,
                Payload::FunctionSection(s) => {
                    map.parse_function_section(&mut self.functions, s)?
                }
                Payload::GlobalSection(s) => {
                    for g in s {
                        let g = g?;
                        if let Some(init) = start.as_deref_mut()
                            && g.init_expr
                                .get_operators_reader()
                                .into_iter()
                                .any(|op| matches!(op, Ok(Operator::GlobalGet { .. })))
                        {
                            self.relocated_global(map, g, init)?;
                        } else {
                            map.parse_global(&mut self.globals, g)?;
                        }
                    }
                }
                Payload::ElementSection(s) => {
                    if start.is_some() {
                        self.plugin_elements(map, s)?;
                    } else {
                        map.parse_element_section(&mut self.elements, s)?;
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    map.parse_body(&mut self.code, body)?;
                }
                Payload::DataSection(s) => {
                    if let Some(init) = start.as_deref_mut() {
                        self.plugin_data(map, s, init)?;
                    } else {
                        map.parse_data_section(&mut self.data, s)?;
                    }
                }
                Payload::CustomSection(s) => {
                    // Preserve backtrace names, but not DWARF with stale offsets.
                    if let KnownCustom::Name(names) = s.as_known() {
                        for entry in names {
                            if let Name::Function(names) = entry? {
                                for name in names {
                                    let name = name?;
                                    if name.index >= info.imports.len() as u32 {
                                        self.names
                                            .append(map.function_index(name.index)?, name.name);
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        // An export can be the only declaration for ref.func. Keep the declaration
        // without exposing the export or shifting this module's element indices.
        if !map.ref_funcs.is_empty() {
            let mut funcs = Vec::new();
            for &index in info.exports.values() {
                if map.ref_funcs.contains(&index) {
                    funcs.push(map.function_index(index)?);
                }
            }
            if !funcs.is_empty() {
                funcs.sort_unstable();
                funcs.dedup();
                self.elements
                    .declared(wasm_encoder::Elements::Functions(funcs.into()));
            }
        }
        Ok(())
    }
}

impl Indices<'_> {
    fn parse_body(
        &mut self,
        code: &mut CodeSection,
        body: wasmparser::FunctionBody<'_>,
    ) -> Result<()> {
        let mut function = self.new_function_with_parsed_locals(&body)?;
        let mut reader = body.get_operators_reader()?;
        while !reader.eof() {
            let op = reader.read()?;
            let host_call = self.rewrite_options_call
                && match op {
                    Operator::Call { function_index } | Operator::ReturnCall { function_index } => {
                        self.function_index(function_index)? == 0
                    }
                    _ => false,
                };
            if host_call {
                function.instruction(&Instruction::Drop);
                function.instruction(&Instruction::I32Const(self.plugin_index as i32));
                match op {
                    Operator::Call { .. } => function.instruction(&Instruction::Call(0)),
                    Operator::ReturnCall { .. } => {
                        function.instruction(&Instruction::ReturnCall(0))
                    }
                    _ => unreachable!(),
                };
            } else {
                function.instruction(&self.instruction(op)?);
            }
        }
        code.function(&function);
        Ok(())
    }

    fn call_init(&mut self, init: &mut Function, info: &ModuleInfo, index: u32) -> Result<()> {
        let local = index
            .checked_sub(info.imports.len() as u32)
            .context("expected a defined initializer")?;
        let ty = info.function_type(local)?;
        ensure!(
            ty.params().is_empty() && ty.results().is_empty(),
            "expected a () -> () initializer"
        );
        init.instruction(&Instruction::Call(self.function_index(index)?));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
