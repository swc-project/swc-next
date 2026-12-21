//! Layout of LLVM PIC plugins before relinking. The [WebAssembly dynamic linking ABI]
//! defines the `dylink.0` section and the `env.__stack_pointer`, `env.__memory_base`,
//! and `env.__table_base` imports.
//!
//! [WebAssembly dynamic linking ABI]: https://github.com/WebAssembly/tool-conventions/blob/b4f708d1b3f0e8d9a238eb07c202c6bdab9c8ba1/DynamicLinking.md

use wasm_encoder::{CustomSection, Encode};
use wasmparser::{
    DataKind, Dylink0Subsection, ElementItems, ElementKind, Import, KnownCustom, Operator, Parser,
    Payload, TypeRef,
};
use wasmtime::{Result, bail, ensure, error::Context};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Binding {
    Stack,
    MemoryBase,
    TableBase,
}

#[derive(Clone, Copy)]
pub(in super::super) struct Allocation {
    pub memory_size: u32,
    pub memory_align: u32,
    pub table_size: u32,
    pub table_align: u32,
}

impl Allocation {
    pub fn header(self) -> CustomSection<'static> {
        let mut mem_info = Vec::new();
        for n in [
            self.memory_size,
            self.memory_align.trailing_zeros(),
            self.table_size,
            self.table_align.trailing_zeros(),
        ] {
            n.encode(&mut mem_info);
        }
        let mut data = vec![1]; // dylink.0 MemInfo subsection
        mem_info.encode(&mut data);
        CustomSection {
            name: "dylink.0".into(),
            data: data.into(),
        }
    }
}

pub(super) struct SideModule {
    pub bindings: Vec<Binding>,
    pub table: Option<wasmparser::TableType>,
    table_align: u32,
    table_size: u32,
    pub size: u32,
    align: u32,
}

impl SideModule {
    pub fn read_header(bytes: &[u8]) -> Result<Self> {
        // The tool-conventions ABI places dylink.0 first, immediately after the header.
        let Some(Payload::CustomSection(s)) = Parser::new(0).parse_all(bytes).nth(1).transpose()?
        else {
            bail!("missing plugin dylink.0 header");
        };
        let KnownCustom::Dylink0(s) = s.as_known() else {
            bail!("expected plugin dylink.0 header")
        };
        let mut mem = None;
        for sub in s {
            match sub? {
                Dylink0Subsection::MemInfo(info) => {
                    ensure!(mem.replace(info).is_none(), "duplicate plugin layout")
                }
                Dylink0Subsection::Needed(libs) => {
                    ensure!(libs.is_empty(), "unsupported plugin dependencies")
                }
                _ => {}
            }
        }
        let mem = mem.context("missing plugin layout")?;
        let align = 1u32
            .checked_shl(mem.memory_alignment)
            .context("invalid plugin alignment")?;
        ensure!(
            mem.memory_size
                .checked_next_multiple_of(align)
                .is_some_and(|n| n <= i32::MAX as u32),
            "plugin statics exceed wasm32 allocation limits"
        );
        let table_align = 1u32
            .checked_shl(mem.table_alignment)
            .context("invalid plugin table alignment")?;
        Ok(Self {
            bindings: Vec::new(),
            table: None,
            table_align,
            table_size: mem.table_size,
            size: mem.memory_size,
            align,
        })
    }

    pub fn allocation(&self) -> Allocation {
        Allocation {
            memory_size: self.size,
            memory_align: self.align,
            table_size: self.table_size,
            table_align: self.table_align,
        }
    }

    pub fn import(&mut self, import: Import<'_>) -> Result<()> {
        ensure!(
            import.module != "GOT.func",
            "PIC plugins that take the address of imported functions are not supported (GOT.func {})",
            import.name
        );
        ensure!(
            import.module == "env",
            "unexpected plugin import {}.{}",
            import.module,
            import.name
        );
        match (import.name, import.ty) {
            ("__indirect_function_table", TypeRef::Table(t)) => {
                ensure!(
                    self.table.is_none()
                        && !t.table64
                        && !t.shared
                        && t.element_type == wasmparser::RefType::FUNCREF,
                    "expected one wasm32 indirect function table"
                );
                self.table = Some(t);
            }
            (name, TypeRef::Global(ty)) => {
                let binding = match name {
                    "__stack_pointer" => Binding::Stack,
                    "__memory_base" => Binding::MemoryBase,
                    "__table_base" => Binding::TableBase,
                    _ => bail!("unsupported plugin global env.{name}"),
                };
                ensure!(
                    ty.content_type == wasmparser::ValType::I32
                        && !ty.shared
                        && ty.mutable == (binding == Binding::Stack),
                    "unexpected type for env.{name}"
                );
                self.bindings.push(binding);
            }
            _ => bail!("unsupported plugin import env.{}", import.name),
        }
        Ok(())
    }

    pub fn data(&mut self, _i: u32, segment: wasmparser::Data<'_>) -> Result<()> {
        let DataKind::Active {
            memory_index,
            offset_expr,
        } = segment.kind
        else {
            return Ok(());
        };
        ensure!(memory_index == 0, "expected data in the shared memory");
        let offset = self.offset(offset_expr, Binding::MemoryBase)?;
        let len = u32::try_from(segment.data.len())?;
        ensure!(
            offset.checked_add(len).is_some_and(|end| end <= self.size),
            "data exceeds plugin allocation"
        );
        Ok(())
    }

    fn offset(&self, expr: wasmparser::ConstExpr<'_>, base: Binding) -> Result<u32> {
        let mut ops = expr.get_operators_reader();
        ensure!(
            matches!(ops.read()?, Operator::GlobalGet { global_index } if self.bindings.get(global_index as usize) == Some(&base)),
            "expected a base-relative plugin segment"
        );
        let offset = if ops.is_end_then_eof() {
            0
        } else {
            let Operator::I32Const { value } = ops.read()? else {
                bail!("expected a constant segment offset")
            };
            ensure!(
                matches!(ops.read()?, Operator::I32Add),
                "expected a base-relative plugin segment"
            );
            value as u32
        };
        ensure!(ops.is_end_then_eof(), "invalid plugin segment offset");
        Ok(offset)
    }

    pub fn elements(&self, element: wasmparser::Element<'_>) -> Result<()> {
        if let ElementKind::Active {
            table_index,
            offset_expr,
        } = element.kind
        {
            let len = match element.items {
                ElementItems::Functions(f) => f.count(),
                ElementItems::Expressions(_, e) => e.count(),
            };
            let offset = self.offset(offset_expr, Binding::TableBase)?;
            ensure!(
                self.table.is_some()
                    && table_index.unwrap_or(0) == 0
                    && offset
                        .checked_add(len)
                        .is_some_and(|end| end <= self.table_size),
                "elements exceed plugin table range"
            );
        }
        Ok(())
    }
}
