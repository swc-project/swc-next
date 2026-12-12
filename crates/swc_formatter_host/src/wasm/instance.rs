use wasmtime::{Instance, Memory, Store, StoreLimits, StoreLimitsBuilder, WasmParams, WasmResults};

use super::{Result, WasmPlugin};
use crate::FormatContext;

// Store data must be 'static. Bind the borrowed dispatcher only while Wasm
// can call imports, including during module start. Nested synchronous calls
// restore their parent's context on return or unwind.
scoped_tls_hkt::scoped_thread_local!(pub(super) static CONTEXT: for<'a> FormatContext<'a, 'a>);

pub(super) struct State {
    pub response: Vec<u8>,
    limits: StoreLimits,
}

pub(super) struct Guest<'a, 'services> {
    context: FormatContext<'a, 'services>,
    store: Store<State>,
    instance: Instance,
    memory: Memory,
}

impl<'a, 'services> Guest<'a, 'services> {
    pub fn instantiate(plugin: &WasmPlugin, context: FormatContext<'a, 'services>) -> Result<Self> {
        let limits = StoreLimitsBuilder::new()
            .memories(1)
            .memory_size(128 * 1024 * 1024)
            .tables(1)
            .table_elements(100_000)
            .build();
        let state = State {
            response: Vec::new(),
            limits,
        };
        let mut store = Store::new(plugin.pre.module().engine(), state);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(plugin.fuel)?;
        let instance = CONTEXT.set(context, || plugin.pre.instantiate(&mut store))?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or("missing plugin memory")?;
        Ok(Self {
            context,
            store,
            instance,
            memory,
        })
    }

    pub fn call<P: WasmParams, R: WasmResults>(&mut self, name: &str, params: P) -> Result<R> {
        let function = self
            .instance
            .get_typed_func::<P, R>(&mut self.store, name)
            .map_err(|error| format!("invalid plugin export {name}: {error}"))?;
        Ok(CONTEXT.set(self.context, || function.call(&mut self.store, params))?)
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let ptr: u32 = self.call("clear_shared_bytes", u32::try_from(bytes.len())?)?;
        self.memory.write(&mut self.store, ptr as usize, bytes)?;
        Ok(())
    }

    pub fn receive(&mut self, len: u32) -> Result<&[u8]> {
        let ptr: u32 = self.call("get_shared_bytes_ptr", ())?;
        Ok(read(self.memory.data(&self.store), ptr, len)?)
    }

    pub fn text(&mut self, getter: &str) -> Result<&str> {
        let len = self.call(getter, ())?;
        Ok(str::from_utf8(self.receive(len)?)?)
    }
}

pub(super) fn read(memory: &[u8], ptr: u32, len: u32) -> wasmtime::Result<&[u8]> {
    memory
        .get(ptr as usize..)
        .and_then(|tail| tail.get(..len as usize))
        .ok_or_else(|| wasmtime::Error::msg("plugin buffer outside linear memory"))
}
