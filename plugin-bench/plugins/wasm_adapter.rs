use crate::logic;

#[cfg(instrument)]
#[link(wasm_import_module = "swc_next_bench")]
unsafe extern "C" {
    fn clock() -> u64;
    fn record(duration: u64);
}

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_abi() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_alloc(length: u32) -> *mut u8 {
    Box::into_raw(vec![0; length as usize].into_boxed_slice()).cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn swc_next_plugin_transform(
    pointer: *const u8,
    ast_len: usize,
    _config_len: usize,
) -> u64 {
    let bytes = unsafe { std::slice::from_raw_parts(pointer, ast_len) };
    #[cfg(instrument)]
    let start = unsafe { clock() };
    let output = logic::run(bytes);
    #[cfg(instrument)]
    unsafe {
        record(clock() - start)
    };
    let length = output.len() as u64;
    if length == 0 {
        return 0;
    }
    (length << 32) | u64::from(Box::into_raw(output.into_boxed_slice()).cast::<u8>() as u32)
}
