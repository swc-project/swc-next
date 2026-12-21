use std::{collections::HashMap, convert::Infallible};

use sha2::{Digest, Sha256};
use wasm_encoder::{
    CodeSection, ConstExpr, DataCountSection, DataSection, ElementSection, EntityType, ExportKind,
    ExportSection, Function, FunctionSection, GlobalSection, GlobalType, ImportSection,
    Instruction, MemorySection, Module, NameMap, NameSection, StartSection, TableSection,
    TypeSection, ValType,
    reencode::{self, Error, Reencode},
};
use wasmparser::{
    Encoding, ExternalKind, FuncType, KnownCustom, Name, Operator, Parser, Payload, TypeRef,
};
use wasmtime::{Result, bail, ensure, error::Context};

use self::{
    inline::Accessors,
    layout::{Binding, SideModule},
    library::Library,
};

mod inline;
mod layout;
mod library;

pub(super) use layout::Allocation;
pub(super) const PRIMARY: &str = "swc_main";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Main,
    Side,
}

impl Role {
    pub fn at(index: usize) -> Self {
        if index == 0 { Self::Main } else { Self::Side }
    }
}

pub(super) fn allocation(guest: &[u8]) -> Result<Allocation> {
    Ok(SideModule::read_header(guest)?.allocation())
}

pub(super) struct Prepared {
    bytes: &'static [u8],
    info: ModuleInfo,
    stack_pointer: u32,
    heap: HeapExports,
    library: Library,
    // Local provider code uses absolute addresses into the first module's statics.
    // Import its stack under a fingerprinted name so even a loader of saved .wasm
    // files cannot accidentally bind to another build with a different layout.
    stack_export: String,
}

// Bound once for the whole chain, including allocator functions the first
// guest may not import. Later guests alias these indices, not guest wrappers.
struct HeapExports {
    alloc: u32,
    dealloc: u32,
    realloc: u32,
}

pub(super) fn prepare(bytes: &'static [u8]) -> Result<Prepared> {
    let info = ModuleInfo::read(bytes, None)?;
    ensure!(
        info.imports.is_empty(),
        "the main AST provider must be self-contained"
    );
    let stack_pointer = info
        .stack_pointer
        .context("missing provider __stack_pointer")?;
    let heap = HeapExports {
        alloc: info.defined_export("swc_provider_heap_alloc")?,
        dealloc: info.defined_export("swc_provider_heap_dealloc")?,
        realloc: info.defined_export("swc_provider_heap_realloc")?,
    };
    let library = Library::read(bytes, &heap, stack_pointer)?;
    Ok(Prepared {
        library,
        stack_export: format!("__swc_stack_{}", super::hex(&Sha256::digest(bytes))),
        heap,
        info,
        bytes,
        stack_pointer,
    })
}

pub(super) fn relink(provider: &Prepared, bytes: &[u8], role: Role) -> Result<Vec<u8>> {
    let main = &provider.info;
    let mut side = SideModule::read_header(bytes).context("expected a PIC Wasm side module")?;
    let guest = ModuleInfo::read(bytes, Some(&mut side))?;
    let roots = resolve(&guest, provider)?;
    let entry = guest.defined_export("swc_guest_transform")?;
    let ty = guest.function_type(entry)?;
    ensure!(
        ty.params() == [wasmparser::ValType::I32; 2] && ty.results() == [wasmparser::ValType::I32],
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

    let mut sections = Sections::default();
    let mut init = Function::new([]);
    let (mut map, external_funcs) = match role {
        Role::Main => {
            let mut memory = main.memory;
            let initial = main
                .memory
                .initial
                .max(u64::from(side.size).div_ceil(65536))
                .max(guest.memory.initial);
            let maximum = match (main.memory.maximum, guest.memory.maximum) {
                (Some(provider), Some(guest)) => {
                    ensure!(provider <= guest, "incompatible plugin memory limits");
                    Some(provider)
                }
                (Some(provider), None) => Some(provider),
                (None, Some(guest)) => Some(guest),
                (None, None) => None,
            };
            ensure!(
                maximum.is_none_or(|max| initial <= max),
                "incompatible plugin memory limits"
            );
            memory.initial = initial;
            memory.maximum = maximum;
            (
                sections.main_indices(provider, &side, &roots, &mut init, memory.into())?,
                0,
            )
        }
        Role::Side => sections.side_indices(provider, &guest, &side, &roots)?,
    };
    let accessors = Accessors::find(provider, bytes, &roots, &map.imports, external_funcs)?;
    // In a secondary module immutable base imports remain valid in native Wasm
    // constant expressions. Only the owner allocates its own statics during start.
    sections.add(
        &guest,
        bytes,
        &mut map,
        &accessors,
        (role == Role::Main).then_some(&mut init),
    )?;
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
    let start = StartSection {
        function_index: external_funcs + sections.function(init, &[], &[]),
    };
    sections.exports.export(
        "swc_guest_transform",
        ExportKind::Func,
        map.functions + entry,
    );
    let mut names = NameSection::new();
    names.functions(&sections.names);
    let mut module = Module::new();
    if role == Role::Side {
        // Preserve allocation requirements, not stale input import/export metadata.
        module.section(&side.allocation().header());
    }
    module.section(&sections.types);
    if !sections.imports.is_empty() {
        module.section(&sections.imports);
    }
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
        .section(&start)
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
    Ok(module.finish())
}

struct Import {
    module: Box<str>,
    name: Box<str>,
    ty: u32,
}

struct ModuleInfo {
    imports: Vec<Import>,
    exports: HashMap<Box<str>, u32>,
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
        let mut exports = HashMap::new();
        let mut types = Vec::new();
        let mut functions = Vec::new();
        let mut globals = None;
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
                Payload::GlobalSection(section) => globals = Some(section),
                Payload::ExportSection(section) => {
                    for export in section {
                        let export = export?;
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
                .context("missing provider globals")?
                .into_iter()
                .nth(i as usize)
                .context("invalid provider stack pointer")??
                .ty;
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
            Ok(index)
        })
        .collect()
}

#[derive(Clone, Copy)]
enum TableBase {
    Fixed(u32),
    Imported(u32),
}
impl Default for TableBase {
    fn default() -> Self {
        Self::Fixed(0)
    }
}

#[derive(Default)]
struct Indices<'a> {
    bindings: &'a [Binding],
    memory_base: u32,
    stack_pointer: u32,
    table_base: TableBase,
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
            Some(_) => Err(Error::InvalidConstExpr),
            None => Ok(self.globals + (i - self.bindings.len() as u32)),
        }
    }
    fn instruction<'a>(&mut self, op: Operator<'a>) -> Result<Instruction<'a>, Error<Self::Error>> {
        if let Operator::GlobalGet { global_index } = op
            && self.bindings.get(global_index as usize) == Some(&Binding::TableBase)
        {
            return Ok(match self.table_base {
                TableBase::Fixed(base) => Instruction::I32Const(base as i32),
                TableBase::Imported(i) => Instruction::GlobalGet(i),
            });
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
    fn main_indices<'a>(
        &mut self,
        provider: &Prepared,
        side: &'a SideModule,
        roots: &[u32],
        init: &mut Function,
        memory: wasm_encoder::MemoryType,
    ) -> Result<Indices<'a>> {
        let main = &provider.info;
        self.add(
            main,
            provider.bytes,
            &mut Indices::default(),
            &Accessors::default(),
            None,
        )?;
        self.memories.memory(memory);
        let (table, table_base) = side.main_table(main.table)?;
        self.tables.table(table);
        self.exports.export("memory", ExportKind::Memory, 0);
        self.exports.export(
            &provider.stack_export,
            ExportKind::Global,
            provider.stack_pointer,
        );
        self.exports
            .export("__indirect_function_table", ExportKind::Table, 0);
        for name in [
            "swc_provider_host_abi_version",
            "swc_provider_host_alloc_descriptor",
            "swc_provider_host_prepare_input",
            "swc_provider_host_commit_input",
            "swc_provider_host_describe_output",
        ] {
            self.exports
                .export(name, ExportKind::Func, main.defined_export(name)?);
        }
        provider
            .library
            .export_shared(&mut self.exports, &provider.heap);
        if let Some(start) = main.start {
            Indices::default().call_init(init, main, start)?;
        }
        let base = self.globals.len();
        self.globals
            .global(i32_global(true), &ConstExpr::i32_const(0));
        side.initialize(init, provider.heap.alloc, base, self.data.len());
        Ok(Indices {
            bindings: &side.bindings,
            memory_base: base,
            stack_pointer: provider.stack_pointer,
            table_base: TableBase::Fixed(table_base),
            globals: self.globals.len(),
            functions: self.functions.len(),
            types: self.types.len(),
            data: self.data.len(),
            elements: self.elements.len(),
            imports: roots.to_vec(),
        })
    }

    fn side_indices<'a>(
        &mut self,
        provider: &Prepared,
        guest: &ModuleInfo,
        side: &'a SideModule,
        roots: &[u32],
    ) -> Result<(Indices<'a>, u32)> {
        self.imports
            .import(PRIMARY, "memory", EntityType::Memory(guest.memory.into()));
        self.imports.import(
            PRIMARY,
            "__indirect_function_table",
            EntityType::Table(wasm_encoder::TableType {
                element_type: wasm_encoder::RefType::FUNCREF,
                table64: false,
                minimum: side.table.map_or(0, |t| t.initial),
                maximum: None,
                shared: false,
            }),
        );
        self.imports
            .import(PRIMARY, &provider.stack_export, i32_global(true));
        self.imports
            .import("env", "__memory_base", i32_global(false));
        self.imports
            .import("env", "__table_base", i32_global(false));
        let bindings = provider.library.link(provider, roots, self)?;
        Ok((
            Indices {
                bindings: &side.bindings,
                stack_pointer: 0,
                memory_base: 1,
                table_base: TableBase::Imported(2),
                globals: 3,
                functions: bindings.first_guest,
                types: self.types.len(),
                imports: bindings.imports,
                ..Indices::default()
            },
            bindings.imported,
        ))
    }
    // A side module may initialize a global from __memory_base. After linking,
    // that base is assigned by the allocator, not a valid Wasm constant expression.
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
        accessors: &Accessors<'_>,
        mut start: Option<&mut Function>,
    ) -> Result<()> {
        self.needs_data_count |= info.needs_data_count;
        let mut defined = 0;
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
                Payload::ElementSection(s) => map.parse_element_section(&mut self.elements, s)?,
                Payload::CodeSectionEntry(body) => {
                    let params = info.function_type(defined)?.params().len() as u32;
                    accessors.encode_body(&mut self.code, map, body, params)?;
                    defined += 1;
                }
                Payload::DataSection(s) if start.is_some() => {
                    // The guest allocation address is not known until the start function runs.
                    for segment in s {
                        self.data.passive(segment?.data.iter().copied());
                    }
                }
                Payload::DataSection(s) => map.parse_data_section(&mut self.data, s)?,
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
        Ok(())
    }
}

impl Indices<'_> {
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
