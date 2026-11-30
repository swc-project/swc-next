//! Native and Wasm plugin adapter entry points invoked by the export macros.

use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering},
};
use std::cell::RefCell;

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, ffi2};

use crate::{
    PluginContext, Stage, TransformPlugin,
    abi::{ABI_VERSION, HostApi, NATIVE_ABI_FINGERPRINT, TransformFn, WASM_ERROR_FLAG},
};

#[cfg(all(feature = "bench_timing", target_family = "wasm"))]
#[link(wasm_import_module = "swc_next_bench")]
unsafe extern "C" {
    fn clock() -> u64;
    fn record(duration: u64);
    fn record_edits(count: u64);
}

static HOST_ALLOC: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static HOST_ALLOC_ZEROED: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static HOST_DEALLOC: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static HOST_REALLOC: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Global allocator for native plugins that forwards heap allocations to the host.
///
/// This guarantees that any `Allocator` arena chunks grown while mutating the
/// host's `AstCtx` in place are allocated and later freed by the same allocator.
pub struct HostAllocator;

unsafe impl GlobalAlloc for HostAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = HOST_ALLOC.load(Ordering::Relaxed);
        if !ptr.is_null() {
            let f: unsafe extern "C" fn(usize, usize) -> *mut u8 =
                unsafe { core::mem::transmute(ptr) };
            unsafe { f(layout.size(), layout.align()) }
        } else {
            unsafe { std::alloc::System.alloc(layout) }
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = HOST_ALLOC_ZEROED.load(Ordering::Relaxed);
        if !ptr.is_null() {
            let f: unsafe extern "C" fn(usize, usize) -> *mut u8 =
                unsafe { core::mem::transmute(ptr) };
            unsafe { f(layout.size(), layout.align()) }
        } else {
            unsafe { std::alloc::System.alloc_zeroed(layout) }
        }
    }

    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let ptr = HOST_DEALLOC.load(Ordering::Relaxed);
        if !ptr.is_null() {
            let f: unsafe extern "C" fn(*mut u8, usize, usize) =
                unsafe { core::mem::transmute(ptr) };
            unsafe { f(block, layout.size(), layout.align()) }
        } else {
            unsafe { std::alloc::System.dealloc(block, layout) }
        }
    }

    #[inline]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let ptr = HOST_REALLOC.load(Ordering::Relaxed);
        if !ptr.is_null() {
            let f: unsafe extern "C" fn(*mut u8, usize, usize, usize) -> *mut u8 =
                unsafe { core::mem::transmute(ptr) };
            unsafe { f(block, layout.size(), layout.align(), new_size) }
        } else {
            unsafe { std::alloc::System.realloc(block, layout, new_size) }
        }
    }
}

/// Validate the host ABI version and strict Rust ABI fingerprint, install the
/// host allocator hooks, and register `transform`.
///
/// # Safety
/// `api` and `transform_out` must be valid, non-null pointers provided by the host.
pub unsafe fn init_native(
    api: *const HostApi,
    transform_out: *mut Option<TransformFn>,
    transform: TransformFn,
) -> i32 {
    if api.is_null() || transform_out.is_null() {
        return 1;
    }
    let required = if cfg!(feature = "bench_timing") {
        size_of::<HostApi>()
    } else {
        core::mem::offset_of!(HostApi, clock_ns)
    };
    let host = unsafe { &*api };
    if host.abi_version != ABI_VERSION
        || host.native_abi_fingerprint != NATIVE_ABI_FINGERPRINT
        || host.size < required
    {
        return 1;
    }
    HOST_ALLOC.store(host.alloc as *mut c_void, Ordering::Release);
    HOST_ALLOC_ZEROED.store(host.alloc_zeroed as *mut c_void, Ordering::Release);
    HOST_DEALLOC.store(host.dealloc as *mut c_void, Ordering::Release);
    HOST_REALLOC.store(host.realloc as *mut c_void, Ordering::Release);
    unsafe { transform_out.write(Some(transform)) };
    0
}

/// Execute `plugin` directly in place on the host's `AstCtx`.
///
/// # Safety
/// `api` and `context` must be valid host pointers for the active transform pass.
pub unsafe fn run_native<P: TransformPlugin>(
    plugin: &P,
    api: *const HostApi,
    context: *mut c_void,
) -> i32 {
    let host = unsafe { &*api };
    let report = |message: &str| unsafe {
        (host.set_error)(context, message.as_ptr(), message.len());
    };

    let ast_ptr = unsafe { (host.ast_ctx)(context) }.cast::<AstCtx<'_>>();
    if ast_ptr.is_null() {
        report("missing host AST context");
        return 1;
    }
    let config_bytes = unsafe { (host.config)(context).as_slice() };
    let Ok(config) = core::str::from_utf8(config_bytes) else {
        report("plugin config is not valid UTF-8");
        return 1;
    };
    let filename_bytes = unsafe { (host.filename)(context).as_slice() };
    let filename = if filename_bytes.is_empty() {
        None
    } else {
        match core::str::from_utf8(filename_bytes) {
            Ok(name) => Some(name),
            Err(_) => {
                report("plugin filename is not valid UTF-8");
                return 1;
            }
        }
    };
    let Some(stage) = Stage::from_raw(unsafe { (host.stage)(context) }) else {
        report("unsupported plugin stage");
        return 1;
    };

    // SAFETY: `init_native` verified `NATIVE_ABI_FINGERPRINT` and the host grants
    // exclusive access to this `AstCtx` for the duration of the pass.
    let ast = unsafe { &mut *ast_ptr };
    let mut ctx = PluginContext::new_in_place(filename, config, stage, ast);

    #[cfg(feature = "bench_timing")]
    let start = unsafe { (host.clock_ns)() };

    let outcome = plugin.transform(&mut ctx);

    #[cfg(feature = "bench_timing")]
    unsafe {
        (host.record_logic_ns)((host.clock_ns)() - start);
        let edits = ctx.edit_count();
        if edits != 0 {
            (host.record_edits)(edits);
        }
    }

    if let Err(error) = outcome {
        report(&error);
        return 1;
    }

    if ctx.is_modified() {
        unsafe { (host.mark_modified)(context) };
    }
    0
}

/// Maximum retained buffer words (4 MiB) per reusable guest I/O buffer before shrinking.
const MAX_RETAINED_WORDS: usize = 512 * 1024;

struct WasmBuffers {
    input: Vec<u64>,
    output: Vec<u64>,
}

impl WasmBuffers {
    const fn new() -> Self {
        Self {
            input: Vec::new(),
            output: Vec::new(),
        }
    }
}

thread_local! {
    static WASM_BUFFERS: RefCell<WasmBuffers> = const { RefCell::new(WasmBuffers::new()) };
}

fn ensure_words(buf: &mut Vec<u64>, words: usize) -> *mut u8 {
    if buf.len() < words {
        buf.resize(words, 0);
    } else if buf.len() > MAX_RETAINED_WORDS && words <= MAX_RETAINED_WORDS {
        buf.truncate(words);
        buf.shrink_to_fit();
    }
    buf.as_mut_ptr().cast::<u8>()
}

/// Allocate (or reuse) an 8-byte aligned buffer in Wasm linear memory for host input.
pub fn wasm_alloc(length: u32) -> *mut u8 {
    let words = (length as usize).div_ceil(8).max(1);
    WASM_BUFFERS.with(|buffers| ensure_words(&mut buffers.borrow_mut().input, words))
}

/// Execute `plugin` inside a Wasm guest pass.
///
/// # Safety
/// `pointer` must point to `ast_len + filename_len + config_len` initialized bytes
/// aligned to 8 bytes in Wasm linear memory.
pub unsafe fn run_wasm<P: TransformPlugin>(
    plugin: &P,
    pointer: *const u8,
    ast_len: u32,
    filename_len: u32,
    config_len: u32,
    stage: u32,
) -> u64 {
    let total = (ast_len as usize)
        .saturating_add(filename_len as usize)
        .saturating_add(config_len as usize);
    let bytes = if total == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(pointer, total) }
    };
    let (ast_bytes, rest) = bytes.split_at(ast_len as usize);
    let (filename_bytes, config_bytes) = rest.split_at(filename_len as usize);

    let config = match core::str::from_utf8(config_bytes) {
        Ok(value) => value,
        Err(_) => return pack_wasm_error("plugin config is not valid UTF-8"),
    };
    let filename = if filename_bytes.is_empty() {
        None
    } else {
        match core::str::from_utf8(filename_bytes) {
            Ok(value) => Some(value),
            Err(_) => return pack_wasm_error("plugin filename is not valid UTF-8"),
        }
    };
    let Some(stage) = Stage::from_raw(stage) else {
        return pack_wasm_error("unsupported plugin stage");
    };

    let borrow_alloc = Allocator::default();
    let borrowed = match unsafe { ffi2::deserialize_unchecked(ast_bytes, &[], &borrow_alloc) } {
        Ok(borrowed) => borrowed,
        Err(error) => return pack_wasm_error(&error.to_string()),
    };
    let owned_alloc = Allocator::default();
    let mut ctx = PluginContext::new_copy_on_write(filename, config, stage, &borrowed, &owned_alloc);

    #[cfg(all(feature = "bench_timing", target_family = "wasm"))]
    let start = unsafe { clock() };

    let outcome = plugin.transform(&mut ctx);

    #[cfg(all(feature = "bench_timing", target_family = "wasm"))]
    unsafe {
        record(clock() - start);
        let edits = ctx.edit_count();
        if edits != 0 {
            record_edits(edits);
        }
    }

    if let Err(error) = outcome {
        return pack_wasm_error(&error);
    }

    let Some(modified) = ctx.into_modified_ast() else {
        return 0;
    };

    let tree = unsafe { modified.ast() };
    let out_len = match ffi2::serialized_ast_len(tree) {
        Ok(len) => len,
        Err(error) => return pack_wasm_error(&error.to_string()),
    };
    if out_len == 0 {
        return 0;
    }

    let words = out_len.div_ceil(8).max(1);
    WASM_BUFFERS.with(|buffers| {
        let mut guard = buffers.borrow_mut();
        let ptr = ensure_words(&mut guard.output, words);
        let dst = unsafe { core::slice::from_raw_parts_mut(ptr, out_len) };
        match ffi2::serialize_ast_into(tree, dst) {
            Ok(written) => (u64::from(written as u32) << 32) | u64::from(ptr as usize as u32),
            Err(error) => {
                drop(guard);
                pack_wasm_error(&error.to_string())
            }
        }
    })
}

fn pack_wasm_error(message: &str) -> u64 {
    let bytes = message.as_bytes();
    let len = bytes.len() as u32;
    let words = bytes.len().div_ceil(8).max(1);
    WASM_BUFFERS.with(|buffers| {
        let mut guard = buffers.borrow_mut();
        let ptr = ensure_words(&mut guard.output, words);
        let dst = unsafe { core::slice::from_raw_parts_mut(ptr, bytes.len()) };
        dst.copy_from_slice(bytes);
        (u64::from(len | WASM_ERROR_FLAG) << 32) | u64::from(ptr as usize as u32)
    })
}
