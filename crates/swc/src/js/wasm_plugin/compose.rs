use wasm_encoder::{
    Component, ConstExpr, ExportKind, ExportSection, GlobalSection, GlobalType, ImportSection,
    MemorySection, MemoryType, Module, RawSection, TableSection, TableType, ValType,
    reencode::{Reencode, RoundtripReencoder},
};
use wasmparser::{BinaryReader, DataKind, Encoding, Operator, Parser, Payload, TypeRef};
use wasmtime::{Result, ensure, error::Context, format_err};

const MEMORY_IMPORT: &str = "swc_ast_memory";
const TEMPLATE: &str = include_str!("component.wat");

pub(super) fn template() -> Result<Vec<u8>> {
    Ok(wat::parse_str(TEMPLATE)?)
}

pub(super) fn compose(template: &[u8], provider: &Prepared, guest: &[u8]) -> Result<Vec<u8>> {
    let guest = prepare(guest).context("preparing the plugin")?;
    ensure!(
        provider.stack == guest.stack,
        "the AST provider and plugin must use the same stack size"
    );
    // The guest allocator's heap begins after the guest's static data.
    ensure!(
        provider.data_end <= guest.data_start,
        "plugin static data overlaps the AST provider (link the plugin with --global-base=1114112)"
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

    let mut tables = TableSection::new();
    tables.table(TableType {
        element_type: wasm_encoder::RefType::FUNCREF,
        minimum: 3,
        maximum: Some(3),
        table64: false,
        shared: false,
    });
    let mut memories = MemorySection::new();
    memories.memory(MemoryType {
        minimum: initial,
        maximum,
        ..guest.memory.into()
    });
    let mut globals = GlobalSection::new();
    globals.global(stack_type(), &ConstExpr::i32_const(guest.stack));
    let mut exports = ExportSection::new();
    exports.export("allocators", ExportKind::Table, 0);
    exports.export("memory", ExportKind::Memory, 0);
    exports.export("sp", ExportKind::Global, 0);
    let mut storage = Module::new();
    storage
        .section(&tables)
        .section(&memories)
        .section(&globals)
        .section(&exports);

    // The first three core modules in the template are placeholders.
    let storage = storage.finish();
    let mut modules = [&provider.bytes, &guest.bytes, &storage].into_iter();
    let mut component = Component::new();
    let mut reader = BinaryReader::new(&template[8..], 8);
    while !reader.eof() {
        let id = reader.read_u8()?;
        let len = reader.read_var_u32()? as usize;
        let data = reader.read_bytes(len)?;
        let data = if id == 1 {
            modules.next().map_or(data, Vec::as_slice)
        } else {
            data
        };
        component.section(&RawSection { id, data });
    }
    Ok(component.finish())
}

pub(super) struct Prepared {
    bytes: Vec<u8>,
    memory: wasmparser::MemoryType,
    stack: i32,
    data_start: u32,
    data_end: u32,
}

pub(super) fn prepare(bytes: &[u8]) -> Result<Prepared> {
    let mut sections = Vec::new();
    let mut imports = ImportSection::new();
    let mut globals = GlobalSection::new();
    let mut memory = None;
    let mut stack = None;
    let mut data_start = None;
    let mut data_end = 0;
    let mut reencoder = RoundtripReencoder;

    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload?;
        if let Some((id, range)) = payload.as_section() {
            let range = usize::try_from(range.start)?..usize::try_from(range.end)?;
            sections.push(RawSection {
                id,
                data: bytes.get(range).context("Wasm section is out of bounds")?,
            });
        }
        match payload {
            Payload::Version { encoding, .. } => {
                ensure!(encoding == Encoding::Module, "expected a core Wasm module");
            }
            Payload::ImportSection(reader) => {
                for import in reader.into_imports() {
                    let import = import?;
                    ensure!(
                        !matches!(import.ty, TypeRef::Memory(_) | TypeRef::Global(_)),
                        "plugin modules must define their memory and stack pointer"
                    );
                    imports.import(
                        import.module,
                        import.name,
                        reencoder.entity_type(import.ty)?,
                    );
                }
            }
            Payload::MemorySection(reader) => {
                ensure!(reader.count() == 1, "expected one Wasm memory");
                let ty = reader.into_iter().next().unwrap()?;
                ensure!(
                    !ty.memory64 && !ty.shared && ty.page_size_log2.is_none(),
                    "expected an ordinary wasm32 linear memory"
                );
                memory = Some(ty);
            }
            Payload::GlobalSection(reader) => {
                let mut definitions = reader.into_iter();
                let first = definitions.next().context("missing Wasm stack pointer")??;
                ensure!(
                    first.ty.content_type == wasmparser::ValType::I32
                        && first.ty.mutable
                        && !first.ty.shared,
                    "expected the stack pointer as the first Wasm global"
                );
                stack = Some(constant_i32(first.init_expr)?);
                for global in definitions {
                    let global = global?;
                    globals.global(
                        reencoder.global_type(global.ty)?,
                        &reencoder.const_expr(global.init_expr)?,
                    );
                }
            }
            Payload::StartSection { .. } => {
                return Err(format_err!(
                    "plugin modules must use swc_ast_transform as their entry point"
                ));
            }
            Payload::DataSection(reader) => {
                for data in reader {
                    let data = data?;
                    if let DataKind::Active {
                        memory_index,
                        offset_expr,
                    } = data.kind
                        && !data.data.is_empty()
                    {
                        ensure!(
                            memory_index == 0,
                            "expected static data in the only Wasm memory"
                        );
                        let start = constant_i32(offset_expr)? as u32;
                        let end = start
                            .checked_add(u32::try_from(data.data.len())?)
                            .context("Wasm static data overflow")?;
                        data_start = Some(data_start.map_or(start, |old: u32| old.min(start)));
                        data_end = data_end.max(end);
                    }
                }
            }
            _ => {}
        }
    }

    let stack = stack.context("missing Wasm stack pointer")?;
    let memory = memory.context("missing Wasm memory")?;
    let data_start = data_start.context("missing Wasm static data")?;
    ensure!(
        stack > 0 && data_start >= stack as u32,
        "the Wasm stack must precede static data"
    );
    imports.import(MEMORY_IMPORT, "memory", MemoryType::from(memory));
    imports.import(MEMORY_IMPORT, "sp", stack_type());

    // Move memory zero and global zero into imports. Their indexes, and every
    // index referenced by the original code and data, stay the same.
    let mut module = Module::new();
    let mut inserted_imports = false;
    for section in sections {
        if !inserted_imports && section.id >= 2 {
            module.section(&imports);
            inserted_imports = true;
        }
        match section.id {
            2 | 5 => {}
            6 if !globals.is_empty() => {
                module.section(&globals);
            }
            6 => {}
            _ => {
                module.section(&section);
            }
        }
    }

    Ok(Prepared {
        bytes: module.finish(),
        memory,
        stack,
        data_start,
        data_end,
    })
}

fn stack_type() -> GlobalType {
    GlobalType {
        val_type: ValType::I32,
        mutable: true,
        shared: false,
    }
}

fn constant_i32(expression: wasmparser::ConstExpr<'_>) -> Result<i32> {
    let mut operators = expression.get_operators_reader();
    let Operator::I32Const { value } = operators.read()? else {
        return Err(format_err!("expected a constant wasm32 address"));
    };
    ensure!(
        matches!(operators.read()?, Operator::End) && operators.eof(),
        "expected a constant wasm32 address"
    );
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module_at(offset: u32) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module (memory 18) (global (mut i32) (i32.const 1048576))
                (data (i32.const {offset}) "x"))"#
        ))
        .unwrap()
    }

    #[test]
    fn shared_layout() {
        let template = template().unwrap();
        let provider = prepare(&module_at(1048576)).unwrap();

        let guest = module_at(1114112);
        assert!(compose(&template, &provider, &guest).is_ok());

        let guest = module_at(1048576);
        assert!(compose(&template, &provider, &guest).is_err());
    }
}
