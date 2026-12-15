use std::collections::{HashMap, HashSet, hash_map::Entry};

use wasm_encoder::{CodeSection, Function, Instruction, ValType, reencode::Reencode};
use wasmparser::{FunctionBody, Operator, Parser, Payload};
use wasmtime::Result;

use super::{Indices, ModuleInfo};

/// Maximum number of operators in an accessor body that is inlined at each
/// call site. The body is spliced into the caller, so keep the code growth
/// bounded for functions that are called from many places.
const MAX_INLINE_OPS: usize = 32;

/// Wasmtime stops inlining once the caller's accumulated SSA value count
/// reaches `inlining_sum_size_threshold` (2000 by default). At link time we
/// do not have Cranelift's value counts, so use call counts as a proxy:
/// an accessor with many call sites is likely to exhaust that budget in a
/// large visitor, while small or rarely called accessors are already handled
/// by Wasmtime's own inliner.
const ACCESSOR_CALLS_THRESHOLD: u32 = 32;

struct Accessor<'a> {
    params: Vec<ValType>,
    body: Vec<Operator<'a>>,
}

#[derive(Default)]
pub(super) struct Accessors<'a>(HashMap<u32, Accessor<'a>>);

impl<'a> Accessors<'a> {
    pub(super) fn find(
        provider: &ModuleInfo,
        provider_bytes: &'a [u8],
        guest_bytes: &[u8],
        imports: &[u32],
    ) -> Result<Self> {
        let selected = candidates(guest_bytes, imports)?;
        if selected.is_empty() {
            return Ok(Self::default());
        }
        let mut found = HashMap::new();
        let mut defined = 0;
        for payload in Parser::new(0).parse_all(provider_bytes) {
            if let Payload::CodeSectionEntry(body) = payload? {
                if selected.contains(&defined)
                    && let Some(accessor) = accessor(provider, body, defined)?
                {
                    found.insert(defined, accessor);
                }
                defined += 1;
            }
        }
        Ok(Self(found))
    }

    pub(super) fn encode_body(
        &self,
        code: &mut CodeSection,
        map: &mut Indices,
        body: FunctionBody<'_>,
        params: u32,
    ) -> Result<()> {
        if self.0.is_empty() {
            map.parse_function_body(code, body)?;
            return Ok(());
        }
        let mut locals = Vec::new();
        let mut next_local = params;
        for local in body.get_locals_reader()? {
            let (count, ty) = local?;
            locals.push((count, map.val_type(ty)?));
            next_local += count;
        }
        let mut scratch = HashMap::new();
        for op in body.get_operators_reader()? {
            if let Some((target, _)) = self.selected_call(&op?, map)
                && let Entry::Vacant(slot) = scratch.entry(target)
            {
                let accessor = &self.0[&target];
                slot.insert(next_local);
                next_local += accessor.params.len() as u32;
                locals.extend(accessor.params.iter().map(|&ty| (1, ty)));
            }
        }
        let mut function = Function::new(locals);
        for op in body.get_operators_reader()? {
            let op = op?;
            if let Some((target, tail)) = self.selected_call(&op, map) {
                let accessor = &self.0[&target];
                let first = scratch[&target];
                // Consume the arguments exactly once, then run the leaf using
                // those temporaries and the shared default memory.
                for offset in (0..accessor.params.len() as u32).rev() {
                    function.instruction(&Instruction::LocalSet(first + offset));
                }
                for op in &accessor.body {
                    let instruction = match *op {
                        Operator::LocalGet { local_index } => {
                            Instruction::LocalGet(first + local_index)
                        }
                        _ => map.instruction(op.clone())?,
                    };
                    function.instruction(&instruction);
                }
                if tail {
                    function.instruction(&Instruction::Return);
                }
            } else {
                function.instruction(&map.instruction(op)?);
            }
        }
        code.function(&function);
        Ok(())
    }

    fn selected_call(&self, op: &Operator<'_>, map: &Indices) -> Option<(u32, bool)> {
        let (index, tail) = match *op {
            Operator::Call { function_index } => (function_index, false),
            Operator::ReturnCall { function_index } => (function_index, true),
            _ => return None,
        };
        let resolved = *map.imports.get(index as usize)?;
        self.0.contains_key(&resolved).then_some((resolved, tail))
    }
}

fn candidates(bytes: &[u8], imports: &[u32]) -> Result<HashSet<u32>> {
    let mut total: HashMap<u32, u32> = HashMap::new();
    for payload in Parser::new(0).parse_all(bytes) {
        let Payload::CodeSectionEntry(body) = payload? else {
            continue;
        };
        for op in body.get_operators_reader()? {
            let function_index = match op? {
                Operator::Call { function_index } | Operator::ReturnCall { function_index } => {
                    function_index
                }
                _ => continue,
            };
            let Some(&provider) = imports.get(function_index as usize) else {
                continue;
            };
            *total.entry(provider).or_default() += 1;
        }
    }
    Ok(total
        .into_iter()
        .filter_map(|(index, count)| (count >= ACCESSOR_CALLS_THRESHOLD).then_some(index))
        .collect())
}

fn accessor<'a>(
    provider: &ModuleInfo,
    body: FunctionBody<'a>,
    defined: u32,
) -> Result<Option<Accessor<'a>>> {
    let ty = &provider.types[provider.functions[defined as usize] as usize];
    let mut params = Vec::with_capacity(ty.params().len());
    for ty in ty.params() {
        match ty {
            wasmparser::ValType::I32 => params.push(ValType::I32),
            wasmparser::ValType::I64 => params.push(ValType::I64),
            _ => return Ok(None),
        }
    }
    if body.get_locals_reader()?.get_count() != 0 {
        return Ok(None);
    }
    let mut ops = body
        .get_operators_reader()?
        .into_iter()
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if !matches!(ops.pop(), Some(Operator::End)) || ops.len() > MAX_INLINE_OPS {
        return Ok(None);
    }
    if !ops.iter().all(|op| inlinable_operator(op, params.len())) {
        return Ok(None);
    }
    Ok(Some(Accessor { params, body: ops }))
}

fn inlinable_operator(op: &Operator<'_>, params: usize) -> bool {
    match op {
        Operator::LocalGet { local_index } => (*local_index as usize) < params,
        Operator::Nop
        | Operator::Drop
        | Operator::Select
        | Operator::I32Const { .. }
        | Operator::I64Const { .. }
        | Operator::F32Const { .. }
        | Operator::F64Const { .. }
        | Operator::I32Eqz
        | Operator::I32Eq
        | Operator::I32Ne
        | Operator::I32LtS
        | Operator::I32LtU
        | Operator::I32GtS
        | Operator::I32GtU
        | Operator::I32LeS
        | Operator::I32LeU
        | Operator::I32GeS
        | Operator::I32GeU
        | Operator::I64Eqz
        | Operator::I64Eq
        | Operator::I64Ne
        | Operator::I64LtS
        | Operator::I64LtU
        | Operator::I64GtS
        | Operator::I64GtU
        | Operator::I64LeS
        | Operator::I64LeU
        | Operator::I64GeS
        | Operator::I64GeU
        | Operator::I32Clz
        | Operator::I32Ctz
        | Operator::I32Popcnt
        | Operator::I32Add
        | Operator::I32Sub
        | Operator::I32Mul
        | Operator::I32DivS
        | Operator::I32DivU
        | Operator::I32RemS
        | Operator::I32RemU
        | Operator::I32And
        | Operator::I32Or
        | Operator::I32Xor
        | Operator::I32Shl
        | Operator::I32ShrS
        | Operator::I32ShrU
        | Operator::I32Rotl
        | Operator::I32Rotr
        | Operator::I64Clz
        | Operator::I64Ctz
        | Operator::I64Popcnt
        | Operator::I64Add
        | Operator::I64Sub
        | Operator::I64Mul
        | Operator::I64DivS
        | Operator::I64DivU
        | Operator::I64RemS
        | Operator::I64RemU
        | Operator::I64And
        | Operator::I64Or
        | Operator::I64Xor
        | Operator::I64Shl
        | Operator::I64ShrS
        | Operator::I64ShrU
        | Operator::I64Rotl
        | Operator::I64Rotr
        | Operator::I32WrapI64
        | Operator::I64ExtendI32S
        | Operator::I64ExtendI32U
        | Operator::I32Extend8S
        | Operator::I32Extend16S
        | Operator::I64Extend8S
        | Operator::I64Extend16S
        | Operator::I64Extend32S
        | Operator::I32Load { .. }
        | Operator::I64Load { .. }
        | Operator::F32Load { .. }
        | Operator::F64Load { .. }
        | Operator::I32Load8S { .. }
        | Operator::I32Load8U { .. }
        | Operator::I32Load16S { .. }
        | Operator::I32Load16U { .. }
        | Operator::I64Load8S { .. }
        | Operator::I64Load8U { .. }
        | Operator::I64Load16S { .. }
        | Operator::I64Load16U { .. }
        | Operator::I64Load32S { .. }
        | Operator::I64Load32U { .. }
        | Operator::I32Store { .. }
        | Operator::I64Store { .. }
        | Operator::F32Store { .. }
        | Operator::F64Store { .. }
        | Operator::I32Store8 { .. }
        | Operator::I32Store16 { .. }
        | Operator::I64Store8 { .. }
        | Operator::I64Store16 { .. }
        | Operator::I64Store32 { .. } => true,
        _ => false,
    }
}
