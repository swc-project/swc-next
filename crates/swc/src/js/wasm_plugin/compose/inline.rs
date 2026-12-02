use std::collections::{HashMap, HashSet, hash_map::Entry};

use wasm_encoder::{CodeSection, Function, Instruction, ValType, reencode::Reencode};
use wasmparser::{FunctionBody, Operator, Parser, Payload};
use wasmtime::{Result, bail, ensure};

use super::{Indices, ModuleInfo};

// These accessors must not depend on the JIT's inlining budget. Select by
// export name rather than function index: LLVM can alias identical bodies.
const INLINE_ACCESSORS: &[&str] = &[
    "ast_array_pattern_get_elements",
    "ast_array_pattern_get_rest",
    "ast_assignment_pattern_get_left",
    "ast_assignment_pattern_get_right",
    "ast_assignment_pattern_set_right",
    "ast_binding_property_get_key",
    "ast_binding_property_get_value",
    "ast_binding_property_set_key",
    "ast_binding_rest_element_get_argument",
    "ast_formal_parameter_set_initializer",
    "ast_jsx_element_get_children",
    "ast_jsx_element_get_opening_element",
    "ast_jsx_fragment_get_children",
    "ast_jsx_fragment_get_opening_fragment",
    "ast_member_expression_set_property",
    "ast_object_pattern_get_properties",
    "ast_object_pattern_get_rest",
    "ast_ts_as_expression_get_expression",
    "ast_ts_as_expression_get_type_annotation",
    "ast_ts_as_expression_set_expression",
    "ast_ts_interface_body_get_body",
    "ast_ts_interface_declaration_get_body",
    "ast_ts_method_signature_get_key",
    "ast_ts_non_null_expression_get_expression",
    "ast_ts_non_null_expression_set_expression",
    "ast_ts_satisfies_expression_get_expression",
    "ast_ts_satisfies_expression_get_type_annotation",
    "ast_ts_satisfies_expression_set_expression",
    "ast_ts_this_parameter_get_type_annotation",
    "ast_ts_type_annotation_get_type_annotation",
    "ast_ts_type_assertion_get_expression",
    "ast_ts_type_assertion_get_type_annotation",
    "ast_ts_type_assertion_set_expression",
    "ast_ts_type_parameter_declaration_get_params",
    "ast_ts_type_parameter_get_name",
    "ast_ts_type_parameter_instantiation_get_params",
];

struct Accessor<'a> {
    params: Vec<ValType>,
    body: Vec<Operator<'a>>,
}

#[derive(Default)]
pub(super) struct Accessors<'a>(HashMap<u32, Accessor<'a>>);

impl<'a> Accessors<'a> {
    pub(super) fn find(provider: &ModuleInfo, bytes: &'a [u8], imports: &[u32]) -> Result<Self> {
        let mut selected: HashSet<_> = INLINE_ACCESSORS
            .iter()
            .filter_map(|&name| {
                provider
                    .exports
                    .get(name)?
                    .checked_sub(provider.imports.len() as u32)
            })
            .filter(|index| imports.contains(index))
            .collect();
        if selected.is_empty() {
            return Ok(Self::default());
        }
        let mut found = HashMap::new();
        let mut defined = 0;
        for payload in Parser::new(0).parse_all(bytes) {
            if let Payload::CodeSectionEntry(body) = payload? {
                if selected.remove(&defined) {
                    let ty = &provider.types[provider.functions[defined as usize] as usize];
                    let params = ty
                        .params()
                        .iter()
                        .map(|ty| match ty {
                            wasmparser::ValType::I32 => Ok(ValType::I32),
                            wasmparser::ValType::I64 => Ok(ValType::I64),
                            _ => bail!("provider accessor {defined} has unsupported parameters"),
                        })
                        .collect::<Result<Vec<_>>>()?;
                    ensure!(
                        body.get_locals_reader()?.get_count() == 0,
                        "provider accessor {defined} has locals"
                    );
                    let mut ops = body
                        .get_operators_reader()?
                        .into_iter()
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    ensure!(
                        matches!(ops.pop(), Some(Operator::End)) && ops.len() <= 24,
                        "provider accessor {defined} is not a small leaf"
                    );
                    for op in &ops {
                        match op {
                            Operator::LocalGet { local_index } => ensure!(
                                (*local_index as usize) < params.len(),
                                "provider accessor reads a non-parameter local"
                            ),
                            Operator::I32Const { .. }
                            | Operator::I64Const { .. }
                            | Operator::I32Add
                            | Operator::I32Sub
                            | Operator::I32Shl
                            | Operator::I32Ne
                            | Operator::I32Load { .. }
                            | Operator::I32Load8U { .. }
                            | Operator::I64Load { .. }
                            | Operator::I32Store { .. }
                            | Operator::I32Store8 { .. }
                            | Operator::I64Store { .. } => {}
                            _ => bail!(
                                "provider accessor {defined} is not a straight-line load/store leaf"
                            ),
                        }
                    }
                    found.insert(defined, Accessor { params, body: ops });
                    if selected.is_empty() {
                        break;
                    }
                }
                defined += 1;
            }
        }
        ensure!(selected.is_empty(), "missing provider accessor bodies");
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
