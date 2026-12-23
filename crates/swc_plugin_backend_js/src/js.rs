use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use swc_next_bridge::wasm::{FromWasmAbi, IntoWasmResult, error_result};
use swc_next_plugin_runtime::{HostContext, HostImport, Value, ValueType};

use crate::abi;

thread_local! {
    static REGISTRY: RefCell<HashMap<u32, Weak<JsState>>> = RefCell::new(HashMap::new());
}

pub(crate) struct JsState {
    pub id: u32,
    pub store_data: RefCell<Box<dyn Any>>,
    pub imports: Vec<HostImport>,
    pub busy: Cell<bool>,
}

impl JsState {
    pub(crate) fn register(
        id: u32,
        store_data: Box<dyn Any>,
        imports: Vec<HostImport>,
    ) -> Rc<Self> {
        let state = Rc::new(Self {
            id,
            store_data: RefCell::new(store_data),
            imports,
            busy: Cell::new(false),
        });
        REGISTRY.with(|registry| {
            registry.borrow_mut().insert(id, Rc::downgrade(&state));
        });
        state
    }
}

impl Drop for JsState {
    fn drop(&mut self) {
        REGISTRY.with(|registry| {
            registry.borrow_mut().remove(&self.id);
        });
        abi::drop_instance(self.id);
    }
}

fn lookup(instance_id: u32) -> Result<Rc<JsState>> {
    REGISTRY
        .with(|registry| registry.borrow().get(&instance_id).and_then(Weak::upgrade))
        .with_context(|| format!("unknown Wasm plugin instance {instance_id}"))
}

struct BusyGuard<'a>(&'a Cell<bool>);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

struct JsHostContext<'a> {
    store_data: &'a mut Box<dyn Any>,
    id: u32,
}

impl HostContext for JsHostContext<'_> {
    fn store_data(&self) -> &dyn Any {
        &**self.store_data
    }

    fn store_data_mut(&mut self) -> &mut dyn Any {
        &mut **self.store_data
    }

    fn read_memory(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        abi::read_memory(self.id, offset, buf)
    }

    fn write_memory(&mut self, offset: u32, bytes: &[u8]) -> Result<()> {
        abi::write_memory(self.id, offset, bytes)
    }

    fn call_export(&mut self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        abi::call_export(self.id, name, args)
    }
}

#[unsafe(export_name = "__swc_plugin_js_host_call")]
pub extern "C" fn host_call(instance_id: u32, import_id: u32, args_pointer: u32) -> u32 {
    match dispatch_host_call(instance_id, import_id, args_pointer) {
        Ok(pointer) => pointer,
        Err(error) => error_result(&format!("{error:#}")),
    }
}

fn dispatch_host_call(instance_id: u32, import_id: u32, args_pointer: u32) -> Result<u32> {
    let state = lookup(instance_id)?;
    ensure!(
        !state.busy.get(),
        "nested host import is not supported for Wasm plugin instance"
    );
    let import = state
        .imports
        .get(import_id as usize)
        .with_context(|| format!("unknown host import {import_id}"))?;
    let bytes = unsafe { Vec::<u8>::from_wasm_abi(args_pointer) }
        .context("invalid host import argument buffer")?;
    let values = decode_args(&bytes, &import.params)?;
    state.busy.set(true);
    let outcome = {
        let _guard = BusyGuard(&state.busy);
        let mut store = state
            .store_data
            .try_borrow_mut()
            .map_err(|_| anyhow!("host import is already running"))?;
        let mut context = JsHostContext {
            store_data: &mut store,
            id: instance_id,
        };
        (import.function)(&mut context, &values)
    };
    let value = outcome?;
    encode_result(&import.results, value)
}

fn decode_args(bytes: &[u8], params: &[ValueType]) -> Result<Vec<Value>> {
    let mut values = Vec::with_capacity(params.len());
    let mut offset = 0usize;
    for param in params {
        match param {
            ValueType::I32 => {
                let end = offset
                    .checked_add(4)
                    .context("host import arguments overflow")?;
                let chunk = bytes
                    .get(offset..end)
                    .context("host import arguments are truncated")?;
                let mut raw = [0u8; 4];
                raw.copy_from_slice(chunk);
                values.push(Value::I32(u32::from_le_bytes(raw)));
                offset = end;
            }
            ValueType::I64 => {
                let end = offset
                    .checked_add(8)
                    .context("host import arguments overflow")?;
                let chunk = bytes
                    .get(offset..end)
                    .context("host import arguments are truncated")?;
                let mut raw = [0u8; 8];
                raw.copy_from_slice(chunk);
                values.push(Value::I64(u64::from_le_bytes(raw)));
                offset = end;
            }
        }
    }
    ensure!(
        offset == bytes.len(),
        "host import arguments have trailing bytes"
    );
    Ok(values)
}

fn encode_result(results: &[ValueType], outcome: Option<Value>) -> Result<u32> {
    match (results, outcome) {
        ([], None) => Ok(().into_wasm_result()),
        ([ValueType::I32], Some(Value::I32(value))) => Ok(value.into_wasm_result()),
        ([ValueType::I64], Some(Value::I64(value))) => {
            Ok(value.to_le_bytes().to_vec().into_wasm_result())
        }
        _ => bail!("host function result does not match signature"),
    }
}
