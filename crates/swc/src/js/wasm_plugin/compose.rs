mod inline;

use std::{
    collections::HashMap,
    convert::Infallible,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use sha2::{Digest, Sha256};
use swc_next_ecma_ast_provider::abi::ABI_VERSION;
use wasm_encoder::{
    CodeSection, ConstExpr, DataCountSection, DataSection, ElementSection, ExportKind,
    ExportSection, FunctionSection, GlobalSection, GlobalType, MemorySection, MemoryType, Module,
    NameMap, NameSection, TableSection, TypeSection, ValType,
    reencode::{Error, Reencode},
};
use wasmparser::{
    DataKind, Encoding, ExternalKind, FuncType, KnownCustom, Name, Operator, Parser, Payload,
    TypeRef,
};
use wasmtime::{Result, bail, ensure, error::Context};

use self::inline::Accessors;

pub(super) struct Prepared {
    bytes: &'static [u8],
    info: ModuleInfo,
    hash: [u8; 32],
}

pub(super) fn prepare_with_hash(bytes: &'static [u8], hash: [u8; 32]) -> Result<Prepared> {
    Ok(Prepared {
        info: ModuleInfo::read(bytes)?,
        hash,
        bytes,
    })
}

/// On-disk cache of linked provider and guest modules.
///
/// The key covers the provider module hash, the AST transfer ABI version and the
/// guest module bytes. A cache hit skips [`compose`] and hands the linked module
/// directly to Wasmtime. Entries are written atomically and are best-effort:
/// I/O errors are treated as cache misses.
pub(super) struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub(super) fn new(wasmtime_cache_dir: &Path) -> Self {
        // Keep linked modules outside Wasmtime's cache directory, whose cleanup
        // removes files it does not recognize as compiled artifacts.
        let parent = wasmtime_cache_dir.parent().unwrap_or(wasmtime_cache_dir);
        Self {
            dir: parent.join("swc-plugin-compose"),
        }
    }

    pub(super) fn key(&self, provider: &Prepared, guest: &[u8]) -> [u8; 32] {
        let guest_hash = Sha256::digest(guest);
        let mut hasher = Sha256::new();
        hasher.update(provider.hash);
        hasher.update(ABI_VERSION.to_le_bytes());
        hasher.update(guest_hash.as_slice());
        let digest = hasher.finalize();
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest);
        key
    }

    pub(super) fn get(&self, key: &[u8; 32]) -> Option<Vec<u8>> {
        fs::read(self.path(key)).ok()
    }

    pub(super) fn put(&self, key: &[u8; 32], bytes: &[u8]) {
        let path = self.path(key);
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let temp = path.with_extension(format!(
            "tmp-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let Ok(mut file) = fs::File::create_new(&temp) else {
            return;
        };
        let written = file.write_all(bytes);
        drop(file);
        if written.is_err() || fs::rename(&temp, &path).is_err() {
            let _ = fs::remove_file(&temp);
        }
    }

    pub(super) fn remove(&self, key: &[u8; 32]) {
        let _ = fs::remove_file(self.path(key));
    }

    fn path(&self, key: &[u8; 32]) -> PathBuf {
        self.dir.join(format!("{}.wasm", hex(key)))
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(super) fn compose(provider: &Prepared, guest_bytes: &[u8]) -> Result<Vec<u8>> {
    let guest = ModuleInfo::read(guest_bytes).context("preparing the plugin")?;
    let (memory, stack) = shared_layout(&provider.info, &guest)?;
    let provider_info = &provider.info;
    let guest_base = provider_info.functions.len() as u32;

    let mut provider_map = Indices {
        imports: resolve(provider_info, &guest, guest_base, true)?,
        ..Indices::default()
    };
    let mut guest_map = Indices {
        imports: resolve(&guest, provider_info, 0, false)?,
        functions: guest_base,
        types: provider_info.types.len() as u32,
        tables: provider_info.tables,
        globals: provider_info.globals - 1,
        data: provider_info.data,
        elements: provider_info.elements,
    };

    let mut sections = Sections::default();
    sections.globals.global(
        GlobalType {
            val_type: ValType::I32,
            mutable: true,
            shared: false,
        },
        &ConstExpr::i32_const(stack),
    );
    let accessors = Accessors::find(
        provider_info,
        provider.bytes,
        guest_bytes,
        &guest_map.imports,
    )?;
    sections.add(
        provider_info,
        provider.bytes,
        &mut provider_map,
        &Accessors::default(),
    )?;
    sections.add(&guest, guest_bytes, &mut guest_map, &accessors)?;

    let mut memories = MemorySection::new();
    memories.memory(memory);
    let mut exports = ExportSection::new();
    exports.export("memory", ExportKind::Memory, 0);
    for name in [
        "swc_ast_abi",
        "swc_ast_allocate_descriptor",
        "swc_ast_reserve",
        "swc_ast_init_from_input_tables",
        "swc_ast_write_result_descriptor",
    ] {
        exports.export(name, ExportKind::Func, provider_info.defined_export(name)?);
    }
    exports.export(
        "swc_ast_transform",
        ExportKind::Func,
        guest_base + guest.defined_export("swc_ast_transform")?,
    );
    let mut names = NameSection::new();
    names.functions(&sections.names);
    let mut module = Module::new();
    module
        .section(&sections.types)
        .section(&sections.functions)
        .section(&sections.tables)
        .section(&memories)
        .section(&sections.globals)
        .section(&exports)
        .section(&sections.elements);
    if provider_info.needs_data_count || guest.needs_data_count {
        module.section(&DataCountSection {
            count: provider_info.data + guest.data,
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
    tables: u32,
    globals: u32,
    elements: u32,
    data: u32,
    needs_data_count: bool,
    memory: wasmparser::MemoryType,
    stack: i32,
    data_start: u32,
    data_end: u32,
}

impl ModuleInfo {
    fn read(bytes: &[u8]) -> Result<Self> {
        let mut imports = Vec::new();
        let mut exports = HashMap::new();
        let mut types = Vec::new();
        let mut functions = Vec::new();
        let (mut tables, mut globals, mut elements, mut data) = (0, 0, 0, 0);
        let mut needs_data_count = false;
        let mut memory = None;
        let mut stack = None;
        let mut heap_base = None;
        let mut data_start = None;
        let mut data_end = 0;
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
                            bail!("unsupported core import {}.{}", import.module, import.name);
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
                Payload::TableSection(section) => tables = section.count(),
                Payload::MemorySection(section) => {
                    ensure!(section.count() == 1, "expected one Wasm memory");
                    let ty = section.into_iter().next().unwrap()?;
                    ensure!(
                        !ty.memory64 && !ty.shared && ty.page_size_log2.is_none(),
                        "expected an ordinary wasm32 linear memory"
                    );
                    memory = Some(ty);
                }
                Payload::GlobalSection(section) => {
                    globals = section.count();
                    let first = section
                        .clone()
                        .into_iter()
                        .next()
                        .context("missing Wasm stack pointer")??;
                    ensure!(
                        first.ty.content_type == wasmparser::ValType::I32
                            && first.ty.mutable
                            && !first.ty.shared,
                        "expected the stack pointer as the first Wasm global"
                    );
                    stack = Some((constant_i32(first.init_expr)?, section));
                }
                Payload::ExportSection(section) => {
                    for export in section {
                        let export = export?;
                        if export.kind == ExternalKind::Func {
                            exports.insert(export.name.into(), export.index);
                        } else if export.kind == ExternalKind::Global
                            && export.name == "__heap_base"
                        {
                            heap_base = Some(export.index);
                        }
                    }
                }
                Payload::ElementSection(section) => elements = section.count(),
                Payload::DataCountSection { .. } => needs_data_count = true,
                Payload::DataSection(section) => {
                    data = section.count();
                    for segment in section {
                        let segment = segment?;
                        if let DataKind::Active {
                            memory_index,
                            offset_expr,
                        } = segment.kind
                            && !segment.data.is_empty()
                        {
                            ensure!(
                                memory_index == 0,
                                "expected static data in the only Wasm memory"
                            );
                            let start = constant_i32(offset_expr)? as u32;
                            let end = start
                                .checked_add(u32::try_from(segment.data.len())?)
                                .context("Wasm static data overflow")?;
                            data_start = Some(data_start.map_or(start, |old: u32| old.min(start)));
                            data_end = data_end.max(end);
                        }
                    }
                }
                Payload::TagSection(_) => bail!("plugin modules cannot define exception tags"),
                Payload::StartSection { .. } => {
                    bail!("plugin modules must use swc_ast_transform as their entry point")
                }
                _ => {}
            }
        }
        let (stack, global_section) = stack.context("missing Wasm stack pointer")?;
        let data_start = match data_start {
            Some(start) => start,
            None => {
                let index = heap_base
                    .context("Wasm modules without static data must export __heap_base")?;
                let global = global_section
                    .into_iter()
                    .nth(index as usize)
                    .context("missing Wasm __heap_base global")??;
                ensure!(
                    global.ty.content_type == wasmparser::ValType::I32
                        && !global.ty.mutable
                        && !global.ty.shared,
                    "expected __heap_base to be a constant wasm32 address"
                );
                constant_i32(global.init_expr)? as u32
            }
        };
        ensure!(
            stack > 0 && data_start >= stack as u32,
            "the Wasm stack must precede static data and the heap"
        );
        Ok(Self {
            imports,
            exports,
            types,
            functions,
            tables,
            globals,
            elements,
            data,
            needs_data_count,
            memory: memory.context("missing Wasm memory")?,
            stack,
            data_start,
            data_end,
        })
    }

    fn defined_export(&self, name: &str) -> Result<u32> {
        let index = *self
            .exports
            .get(name)
            .with_context(|| format!("missing export {name}"))?;
        index
            .checked_sub(self.imports.len() as u32)
            .context("re-exported imports are not supported")
    }
}

fn shared_layout(provider: &ModuleInfo, guest: &ModuleInfo) -> Result<(MemoryType, i32)> {
    ensure!(
        provider.stack == guest.stack,
        "the AST provider and plugin must use the same stack size"
    );
    // Keep the provider before the guest's static data and heap.
    ensure!(
        provider.data_end <= guest.data_start,
        "plugin data or heap overlaps the AST provider (link the plugin with --global-base=1114112)"
    );
    let initial = provider.memory.initial.max(guest.memory.initial);
    let maximum = match (provider.memory.maximum, guest.memory.maximum) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    ensure!(
        maximum.is_none_or(|max| initial <= max),
        "incompatible AST provider and plugin memory sizes"
    );
    Ok((
        MemoryType {
            minimum: initial,
            maximum,
            ..guest.memory.into()
        },
        guest.stack,
    ))
}

fn resolve(
    source: &ModuleInfo,
    target: &ModuleInfo,
    target_base: u32,
    from_provider: bool,
) -> Result<Vec<u32>> {
    source
        .imports
        .iter()
        .map(|import| {
            let export = match (from_provider, import.module.as_ref(), import.name.as_ref()) {
                (false, "swc_ast_v1", name) => name,
                (true, "swc_ast_allocator", "alloc") => "swc_ast_guest_alloc",
                (true, "swc_ast_allocator", "dealloc") => "swc_ast_guest_dealloc",
                (true, "swc_ast_allocator", "realloc") => "swc_ast_guest_realloc",
                _ => bail!("unresolved import {}.{}", import.module, import.name),
            };
            let index = target.defined_export(export)?;
            let source_ty = &source.types[import.ty as usize];
            let target_ty = &target.types[target.functions[index as usize] as usize];
            ensure!(
                source_ty == target_ty
                    && source_ty
                        .params()
                        .iter()
                        .chain(source_ty.results())
                        .all(|ty| !ty.is_reference_type()),
                "incompatible signature for {}.{}",
                import.module,
                import.name
            );
            Ok(target_base + index)
        })
        .collect()
}

#[derive(Default)]
struct Indices {
    imports: Vec<u32>,
    functions: u32,
    types: u32,
    tables: u32,
    globals: u32,
    data: u32,
    elements: u32,
}

impl Reencode for Indices {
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
    fn table_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        Ok(self.tables + i)
    }
    fn global_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        Ok(if i == 0 { 0 } else { self.globals + i })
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
    types: TypeSection,
    functions: FunctionSection,
    tables: TableSection,
    globals: GlobalSection,
    elements: ElementSection,
    code: CodeSection,
    data: DataSection,
    names: NameMap,
}

impl Sections {
    fn add(
        &mut self,
        info: &ModuleInfo,
        bytes: &[u8],
        map: &mut Indices,
        accessors: &Accessors<'_>,
    ) -> Result<()> {
        let mut defined = 0;
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::TypeSection(s) => map.parse_type_section(&mut self.types, s)?,
                Payload::FunctionSection(s) => {
                    map.parse_function_section(&mut self.functions, s)?
                }
                Payload::TableSection(s) => map.parse_table_section(&mut self.tables, s)?,
                Payload::GlobalSection(s) => {
                    // Global zero of both modules is the shared stack pointer.
                    for global in s.into_iter().skip(1) {
                        map.parse_global(&mut self.globals, global?)?;
                    }
                }
                Payload::ElementSection(s) => map.parse_element_section(&mut self.elements, s)?,
                Payload::CodeSectionEntry(body) => {
                    let params = info.types[info.functions[defined] as usize].params().len() as u32;
                    accessors.encode_body(&mut self.code, map, body, params)?;
                    defined += 1;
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

fn constant_i32(expression: wasmparser::ConstExpr<'_>) -> Result<i32> {
    let mut operators = expression.get_operators_reader();
    let Operator::I32Const { value } = operators.read()? else {
        bail!("expected a constant wasm32 address");
    };
    ensure!(
        matches!(operators.read()?, Operator::End) && operators.eof(),
        "expected a constant wasm32 address"
    );
    Ok(value)
}

#[cfg(test)]
mod tests;
