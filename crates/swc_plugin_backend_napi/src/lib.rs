//! Node-API backend for Wasm plugins instantiated by the host JavaScript engine.

#![cfg(all(not(target_family = "wasm"), target_endian = "little"))]

use std::ptr;

use anyhow::{Context, Result, bail, ensure};
use napi::{
    Env, JsValue, ValueType,
    bindgen_prelude::{
        BigInt, FunctionRef, JsObjectValue, JsValuesTupleIntoVec, Object, ObjectRef, ToNapiValue,
        Unknown,
    },
    sys,
};
use swc_next_plugin_runtime::{BaseInstance, FunctionIndex, Value};

struct Exports {
    env: Env,
    reference: Option<ObjectRef>,
}

impl Exports {
    fn get(&self) -> napi::Result<Object<'_>> {
        self.reference
            .as_ref()
            .expect("live JS exports")
            .get_value(&self.env)
    }
}

impl Drop for Exports {
    fn drop(&mut self) {
        if let Some(reference) = self.reference.take() {
            let _ = reference.unref(&self.env);
        }
    }
}

pub struct NapiInstance {
    exports: Exports,
    functions: Vec<FunctionRef<Args<'static>, Unknown<'static>>>,
    // Plugin exports occupy the first slots, in relink order.
    plugin_count: usize,
}

impl NapiInstance {
    /// # Safety
    /// The instance must be the trusted relinked guest returned by the JS
    /// loader, and `plugin_exports` must be the names returned by that relink.
    /// Use its handles only in this Node environment and release all
    /// of them before environment teardown.
    pub unsafe fn from_instance(
        env: Env,
        instance: Object<'_>,
        plugin_exports: &[String],
    ) -> napi::Result<Self> {
        let exports: Object = instance.get_named_property("exports")?;
        let functions = plugin_exports
            .iter()
            .map(|name| exports.get_named_property(name))
            .collect::<napi::Result<Vec<_>>>()?;
        Ok(Self {
            exports: Exports {
                env,
                reference: Some(exports.create_ref()?),
            },
            plugin_count: functions.len(),
            functions,
        })
    }

    fn with_memory(&self, offset: u32, len: usize, copy: impl FnOnce(*mut u8)) -> Result<()> {
        let memory: Object = self.exports.get()?.get_named_property("memory")?;
        // A guest call (including the options allocator) can grow memory and
        // detach the previous buffer. Do not keep views between calls.
        let buffer: Unknown = memory.get_named_property("buffer")?;
        let mut data = ptr::null_mut();
        let mut size = 0;
        napi::check_status!(unsafe {
            sys::napi_get_arraybuffer_info(
                self.exports.env.raw(),
                buffer.raw(),
                &mut data,
                &mut size,
            )
        })?;
        let offset = offset as usize;
        ensure!(
            offset <= size && len <= size - offset,
            "Wasm memory access out of bounds"
        );
        if len != 0 {
            ensure!(!data.is_null(), "missing Wasm memory buffer");
            // SAFETY: the local handle roots the current, non-shared memory.
            // The copy is within its bounds and does not reenter JavaScript.
            copy(unsafe { data.cast::<u8>().add(offset) });
        }
        Ok(())
    }
}

struct Args<'a>(&'a [Value]);

impl JsValuesTupleIntoVec for Args<'_> {
    fn into_vec(self, env: sys::napi_env) -> napi::Result<Vec<sys::napi_value>> {
        self.0
            .iter()
            .map(|arg| match *arg {
                Value::I32(value) => unsafe { u32::to_napi_value(env, value) },
                Value::I64(_) => Err(napi::Error::from_reason(
                    "i64 parameters are not supported by the JavaScript Wasm runtime",
                )),
            })
            .collect()
    }
}

impl BaseInstance for NapiInstance {
    fn plugins(&self) -> Vec<FunctionIndex> {
        (0..self.plugin_count).map(FunctionIndex::new).collect()
    }

    fn function(&mut self, name: &str) -> Result<FunctionIndex> {
        let function = self
            .exports
            .get()?
            .get_named_property(name)
            .with_context(|| format!("missing Wasm export: {name}"))?;
        let index = FunctionIndex::new(self.functions.len());
        self.functions.push(function);
        Ok(index)
    }

    fn call_function(&mut self, function: FunctionIndex, args: &[Value]) -> Result<Option<Value>> {
        let reference = self
            .functions
            .get(function.index())
            .context("unknown Wasm function index")?;
        let export = reference.borrow_back(&self.exports.env)?;
        let value = export.call(Args(args))?;
        match value.get_type()? {
            ValueType::Undefined => Ok(None),
            ValueType::Number => {
                // SAFETY: the result is a JS number; the ABI permits only i32.
                let n: f64 = unsafe { value.cast()? };
                ensure!(f64::from(n as i32) == n, "unsupported Wasm ABI i32 result");
                Ok(Some(Value::I32(n as i32 as u32)))
            }
            ValueType::BigInt => {
                // SAFETY: JS represents WebAssembly i64 as a signed BigInt.
                let n: BigInt = unsafe { value.cast()? };
                let (n, exact) = n.get_i64();
                ensure!(exact, "unsupported Wasm ABI i64 result");
                Ok(Some(Value::I64(n as u64)))
            }
            _ => bail!("unsupported Wasm ABI result"),
        }
    }

    fn read_memory_buffer(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        self.with_memory(offset, buf.len(), |src| unsafe {
            ptr::copy(src, buf.as_mut_ptr(), buf.len())
        })
    }

    fn write_memory_buffer(&mut self, offset: u32, buf: &[u8]) -> Result<()> {
        self.with_memory(offset, buf.len(), |dst| unsafe {
            ptr::copy(buf.as_ptr(), dst, buf.len())
        })
    }
}
