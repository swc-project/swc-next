const WASM_ERROR_FLAG: u32 = 0x8000_0000;

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_abi() -> u32 {
    if cfg!(invalid_abi) { 99 } else { 2 }
}

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_ast_fingerprint() -> u64 {
    if cfg!(invalid_fingerprint) { 0 } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_alloc(length: u32) -> *mut u8 {
    Box::into_raw(vec![0_u64; (length as usize).div_ceil(8).max(1)].into_boxed_slice()).cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn swc_next_plugin_transform(
    _pointer: *const u8,
    _ast_len: u32,
    _filename_len: u32,
    _config_len: u32,
    _stage: u32,
) -> u64 {
    (u64::from(WASM_ERROR_FLAG | 1) << 32) | 1
}
