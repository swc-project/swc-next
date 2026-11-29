use std::ffi::c_void;

use crate::logic;

type Transform = unsafe extern "C" fn(*const Api, *mut c_void) -> i32;

#[repr(C)]
pub struct Api {
    abi: u32,
    size: usize,
    numeric_literals: unsafe extern "C" fn(*mut c_void, *mut *const c_void) -> usize,
    replace_numeric_literals: unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> i32,
    snapshot: unsafe extern "C" fn(*mut c_void, *mut *const u8) -> usize,
    submit: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> i32,
    clock: unsafe extern "C" fn() -> u64,
    record: unsafe extern "C" fn(u64),
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn swc_next_plugin_init_v1(
    api: *const Api,
    callback: *mut Option<Transform>,
) -> i32 {
    let required = if cfg!(instrument) {
        size_of::<Api>()
    } else {
        std::mem::offset_of!(Api, clock)
    };
    if unsafe { (*api).abi != 1 || (*api).size < required } {
        return 1;
    }
    unsafe { callback.write(Some(transform)) };
    0
}

unsafe extern "C" fn transform(api: *const Api, context: *mut c_void) -> i32 {
    let mut pointer = std::ptr::null();
    let length = unsafe { ((*api).snapshot)(context, &mut pointer) };
    if pointer.is_null() {
        return 1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(pointer, length) };
    #[cfg(instrument)]
    let start = unsafe { ((*api).clock)() };
    let output = logic::run(bytes);
    #[cfg(instrument)]
    unsafe {
        ((*api).record)(((*api).clock)() - start)
    };
    if output.is_empty() {
        return 0;
    }
    unsafe { ((*api).submit)(context, output.as_ptr(), output.len()) }
}
