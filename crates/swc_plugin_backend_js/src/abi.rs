use anyhow::{Context, Result, anyhow, bail, ensure};
use swc_next_plugin_runtime::Value;

#[link(wasm_import_module = "swc_wasm_plugin_js_backend")]
unsafe extern "C" {
    // JSPI suspends this Wasm stack until the host has written the result.
    // Callers enter through a promising export; the C ABI stays synchronous.
    fn js_runtime_instantiate(
        wasm_ptr: u32,
        wasm_len: u32,
        options_ptr: u32,
        options_len: u32,
        result_ptr: u32,
    );
    fn js_runtime_has_export(id: u32, name_ptr: u32, name_len: u32, result_ptr: u32);
    fn js_runtime_call0(id: u32, name_ptr: u32, name_len: u32, result_ptr: u32);
    fn js_runtime_call1(id: u32, name_ptr: u32, name_len: u32, a0: u32, result_ptr: u32);
    fn js_runtime_call2(id: u32, name_ptr: u32, name_len: u32, a0: u32, a1: u32, result_ptr: u32);
    fn js_runtime_call8(
        id: u32,
        name_ptr: u32,
        name_len: u32,
        a0: u32,
        a1: u32,
        a2: u32,
        a3: u32,
        a4: u32,
        a5: u32,
        a6: u32,
        a7: u32,
        result_ptr: u32,
    );
    fn js_runtime_read_memory(id: u32, offset: u32, len: u32, dest_ptr: u32, result_ptr: u32);
    fn js_runtime_write_memory(id: u32, offset: u32, len: u32, src_ptr: u32, result_ptr: u32);
    fn js_runtime_drop(id: u32);
    fn js_runtime_now_ms() -> f64;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct JsResult {
    tag: u32,
    lo: u32,
    hi: u32,
    reserved: u32,
}

impl JsResult {
    fn new() -> Self {
        Self {
            tag: u32::MAX,
            lo: 0,
            hi: 0,
            reserved: 0,
        }
    }
}

pub(crate) fn instantiate(wasm: &[u8], datas: &[String]) -> Result<u32> {
    let wasm_len = u32::try_from(wasm.len()).context("Wasm module exceeds u32")?;
    ensure!(
        datas.iter().all(|data| data.len() <= i32::MAX as usize),
        "Wasm plugin options exceed ABI limits"
    );
    let options = serde_json::to_vec(datas).context("encoding plugin options")?;
    let options_len = u32::try_from(options.len()).context("plugin options exceed u32")?;
    let mut result = JsResult::new();
    unsafe {
        js_runtime_instantiate(
            wasm.as_ptr() as u32,
            wasm_len,
            options.as_ptr() as u32,
            options_len,
            result_ptr(&mut result),
        );
    }
    expect_i32(result)
}

pub(crate) fn has_export(id: u32, name: &str) -> Result<bool> {
    let name_len = u32::try_from(name.len()).context("export name exceeds u32")?;
    let mut result = JsResult::new();
    unsafe {
        js_runtime_has_export(id, name.as_ptr() as u32, name_len, result_ptr(&mut result));
    }
    Ok(expect_i32(result)? != 0)
}

pub(crate) fn call_export(id: u32, name: &str, args: &[Value]) -> Result<Option<Value>> {
    ensure!(
        matches!(args.len(), 0 | 1 | 2 | 8),
        "exported Wasm function arity {} is not supported",
        args.len()
    );
    let mut raw = [0u32; 8];
    for (index, value) in args.iter().enumerate() {
        match *value {
            Value::I32(value) => raw[index] = value,
            Value::I64(_) => {
                bail!("i64 parameters are not supported by the JavaScript Wasm runtime")
            }
        }
    }
    let name_len = u32::try_from(name.len()).context("export name exceeds u32")?;
    let name_ptr = name.as_ptr() as u32;
    let mut result = JsResult::new();
    let result_ptr = result_ptr(&mut result);
    unsafe {
        match args.len() {
            0 => js_runtime_call0(id, name_ptr, name_len, result_ptr),
            1 => js_runtime_call1(id, name_ptr, name_len, raw[0], result_ptr),
            2 => js_runtime_call2(id, name_ptr, name_len, raw[0], raw[1], result_ptr),
            8 => js_runtime_call8(
                id, name_ptr, name_len, raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6],
                raw[7], result_ptr,
            ),
            _ => unreachable!(),
        }
    }
    decode_result(result)
}

pub(crate) fn read_memory(id: u32, offset: u32, buf: &mut [u8]) -> Result<()> {
    let len = u32::try_from(buf.len()).context("memory read overflow")?;
    let dest = if buf.is_empty() {
        0
    } else {
        buf.as_mut_ptr() as u32
    };
    let mut result = JsResult::new();
    unsafe {
        js_runtime_read_memory(id, offset, len, dest, result_ptr(&mut result));
    }
    expect_void(result)
}

pub(crate) fn write_memory(id: u32, offset: u32, bytes: &[u8]) -> Result<()> {
    let len = u32::try_from(bytes.len()).context("memory write overflow")?;
    let src = if bytes.is_empty() {
        0
    } else {
        bytes.as_ptr() as u32
    };
    let mut result = JsResult::new();
    unsafe {
        js_runtime_write_memory(id, offset, len, src, result_ptr(&mut result));
    }
    expect_void(result)
}

pub(crate) fn drop_instance(id: u32) {
    unsafe { js_runtime_drop(id) };
}

pub(crate) fn now_ms() -> f64 {
    unsafe { js_runtime_now_ms() }
}

fn expect_i32(result: JsResult) -> Result<u32> {
    match decode_result(result)? {
        Some(Value::I32(value)) => Ok(value),
        _ => bail!("expected i32 result from JavaScript runtime"),
    }
}

fn expect_void(result: JsResult) -> Result<()> {
    ensure!(
        decode_result(result)?.is_none(),
        "expected void result from JavaScript runtime"
    );
    Ok(())
}

fn decode_result(result: JsResult) -> Result<Option<Value>> {
    ensure!(result.reserved == 0, "invalid JavaScript runtime result");
    match result.tag {
        0 => Ok(None),
        1 => Ok(Some(Value::I32(result.lo))),
        2 => Ok(Some(Value::I64(
            u64::from(result.lo) | (u64::from(result.hi) << 32),
        ))),
        3 => Err(take_error(result.lo, result.hi)),
        _ => bail!("JavaScript runtime did not produce a valid result"),
    }
}

fn take_error(pointer: u32, length: u32) -> anyhow::Error {
    if length == 0 {
        if pointer != 0 {
            unsafe { swc_next_bridge::wasm::free(pointer) };
        }
        return anyhow!("JavaScript runtime error");
    }
    if pointer == 0 {
        return anyhow!("JavaScript runtime error (allocation failed)");
    }
    let header = unsafe { *(pointer as *const u32) };
    if header != length {
        return anyhow!("invalid JavaScript runtime error allocation");
    }
    let bytes =
        unsafe { std::slice::from_raw_parts((pointer as *const u8).add(4), length as usize) };
    let message = String::from_utf8_lossy(bytes).into_owned();
    unsafe { swc_next_bridge::wasm::free(pointer) };
    anyhow!("{message}")
}

fn result_ptr(result: &mut JsResult) -> u32 {
    std::ptr::from_mut(result) as u32
}
