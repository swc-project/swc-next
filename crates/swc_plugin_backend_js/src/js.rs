use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    sync::Arc,
};

use anyhow::{Context, Result, bail, ensure};
use swc_next_bridge::wasm::{IntoWasmResult, error_result};
use swc_next_plugin_runtime::{Value, compose::Prepared};

use crate::abi;

thread_local! {
    static REGISTRY: RefCell<HashMap<u32, Weak<JsState>>> = RefCell::new(HashMap::new());
}

pub(crate) struct JsState {
    pub id: u32,
    _provider: Arc<Prepared>,
    pub datas: Vec<String>,
    pub busy: Cell<bool>,
}

impl JsState {
    pub(crate) fn register(id: u32, datas: Vec<String>, provider: Arc<Prepared>) -> Rc<Self> {
        let state = Rc::new(Self {
            id,
            _provider: provider,
            datas,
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

#[unsafe(export_name = "__swc_plugin_js_host_call")]
pub extern "C" fn host_call(instance_id: u32, index: u32) -> u32 {
    match dispatch_host_call(instance_id, index) {
        Ok(value) => value.to_le_bytes().to_vec().into_wasm_result(),
        Err(error) => error_result(&format!("{error:#}")),
    }
}

fn dispatch_host_call(instance_id: u32, index: u32) -> Result<u64> {
    let state = lookup(instance_id)?;
    ensure!(
        !state.busy.get(),
        "nested host import is not supported for Wasm plugin instance"
    );
    state.busy.set(true);
    let _guard = BusyGuard(&state.busy);
    plugin_options(&state, index)
}

fn plugin_options(state: &JsState, index: u32) -> Result<u64> {
    let option = state
        .datas
        .get(index as usize)
        .with_context(|| format!("unknown Wasm plugin index {index}"))?;
    let len = u32::try_from(option.len())
        .ok()
        .filter(|len| *len <= i32::MAX as u32)
        .context("Wasm plugin options exceed ABI limits")?;
    let pointer = abi::call_export(
        state.id,
        "swc_provider_heap_alloc",
        &[Value::I32(len.max(1)), Value::I32(1)],
    )?
    .context("Wasm plugin heap allocation returned no value")?;
    let Value::I32(pointer) = pointer else {
        bail!("expected i32 result from Wasm function");
    };
    if pointer == 0 {
        bail!("invalid plugin options allocation");
    }
    if len != 0 {
        abi::write_memory(state.id, pointer, option.as_bytes())?;
    }
    Ok(u64::from(pointer) | (u64::from(len) << 32))
}
