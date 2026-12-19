//! Link the provider code needed by a secondary plugin without duplicating the heap or statics.

use std::borrow::Cow;

use wasm_encoder::{
    EntityType, ExportKind, ExportSection,
    reencode::{Error, Reencode},
};
use wasmparser::{FunctionBody, Operator, Parser, Payload, TypeSectionReader};
use wasmtime::{Result, error::Context};

use super::{HeapExports, Prepared, Sections};

struct Body {
    wasm: FunctionBody<'static>,
    calls: Vec<u32>,
    shared: bool,
}

pub(super) struct Library {
    types: TypeSectionReader<'static>,
    bodies: Vec<Body>,
}

impl Library {
    pub fn read(bytes: &'static [u8], heap: &HeapExports, stack: u32) -> Result<Self> {
        let mut types = None;
        let mut bodies = Vec::new();
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::TypeSection(s) => types = Some(s),
                Payload::CodeSectionEntry(wasm) => {
                    let mut calls = Vec::new();
                    let mut shared = false;
                    for op in wasm.get_operators_reader()? {
                        match op? {
                            Operator::Call { function_index }
                            | Operator::ReturnCall { function_index } => calls.push(function_index),
                            // These instructions observe state belonging to the original instance.
                            Operator::GlobalGet { global_index }
                            | Operator::GlobalSet { global_index }
                                if global_index != stack =>
                            {
                                shared = true
                            }
                            Operator::MemoryInit { .. }
                            | Operator::DataDrop { .. }
                            | Operator::TableInit { .. }
                            | Operator::ElemDrop { .. }
                            | Operator::RefFunc { .. } => shared = true,
                            _ => {}
                        }
                    }
                    calls.sort_unstable();
                    calls.dedup();
                    bodies.push(Body {
                        wasm,
                        calls,
                        shared,
                    });
                }
                _ => {}
            }
        }
        // Provider code can call the same private allocator helpers as the public
        // heap entry points. Keep that entire implementation in the first module.
        let mut seen = vec![false; bodies.len()];
        let mut pending = vec![heap.alloc, heap.dealloc, heap.realloc];
        while let Some(i) = pending.pop() {
            let body = bodies
                .get_mut(i as usize)
                .context("invalid provider call target")?;
            if !std::mem::replace(&mut seen[i as usize], true) {
                body.shared = true;
                pending.extend_from_slice(&body.calls);
            }
        }
        Ok(Self {
            types: types.context("missing provider types")?,
            bodies,
        })
    }

    pub fn body(&self, index: u32) -> &FunctionBody<'static> {
        &self.bodies[index as usize].wasm
    }

    fn shared_name(index: u32, heap: &HeapExports) -> Cow<'static, str> {
        match index {
            i if i == heap.alloc => "swc_provider_heap_alloc".into(),
            i if i == heap.dealloc => "swc_provider_heap_dealloc".into(),
            i if i == heap.realloc => "swc_provider_heap_realloc".into(),
            _ => format!("__swc_func_{index}").into(),
        }
    }

    pub fn export_shared(&self, exports: &mut ExportSection, heap: &HeapExports) {
        for (i, body) in self.bodies.iter().enumerate() {
            if body.shared {
                exports.export(
                    &Self::shared_name(i as u32, heap),
                    ExportKind::Func,
                    i as u32,
                );
            }
        }
    }

    /// Copy the transitive provider callees of this plugin, stopping at imports
    /// from the first linked module. Provider data and table entries already live
    /// at their original addresses in the shared memory and table; do not replay them.
    pub fn link(
        &self,
        provider: &Prepared,
        roots: &[u32],
        sections: &mut Sections,
    ) -> Result<Bindings> {
        let mut used = vec![false; self.bodies.len()];
        let mut pending = roots.to_vec();
        while let Some(i) = pending.pop() {
            let body = self
                .bodies
                .get(i as usize)
                .context("invalid provider function index")?;
            if !std::mem::replace(&mut used[i as usize], true) && !body.shared {
                pending.extend_from_slice(&body.calls);
            }
        }
        let mut funcs = vec![u32::MAX; self.bodies.len()];
        let mut imported = 0;
        for (i, body) in self.bodies.iter().enumerate() {
            if used[i] && body.shared {
                sections.imports.import(
                    super::PRIMARY,
                    &Self::shared_name(i as u32, &provider.heap),
                    EntityType::Function(provider.info.functions[i]),
                );
                funcs[i] = imported;
                imported += 1;
            }
        }
        let mut next = imported;
        for (i, body) in self.bodies.iter().enumerate() {
            if used[i] && !body.shared {
                funcs[i] = next;
                next += 1;
            }
        }
        let mut map = LibraryMap {
            funcs: &funcs,
            stack: provider.stack_pointer,
        };
        map.parse_type_section(&mut sections.types, self.types.clone())?;
        for (i, body) in self.bodies.iter().enumerate() {
            if used[i] && !body.shared {
                sections.functions.function(provider.info.functions[i]);
                map.parse_function_body(&mut sections.code, body.wasm.clone())?;
            }
        }
        Ok(Bindings {
            imports: roots.iter().map(|&i| funcs[i as usize]).collect(),
            imported,
            first_guest: next,
        })
    }
}

pub(super) struct Bindings {
    pub imports: Vec<u32>,
    pub imported: u32,
    pub first_guest: u32,
}

struct LibraryMap<'a> {
    funcs: &'a [u32],
    stack: u32,
}

impl Reencode for LibraryMap<'_> {
    type Error = std::io::Error;
    fn function_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        self.funcs
            .get(i as usize)
            .copied()
            .filter(|&f| f != u32::MAX)
            .ok_or_else(|| Error::UserError(std::io::Error::other("unresolved provider call")))
    }
    fn global_index(&mut self, i: u32) -> Result<u32, Error<Self::Error>> {
        // Global zero of a secondary module is the imported provider stack pointer.
        if i == self.stack {
            Ok(0)
        } else {
            Err(Error::UserError(std::io::Error::other(
                "unresolved provider global",
            )))
        }
    }
}
