//! In-process zero-copy native transform plugin host.
//!
//! Native plugins receive direct mutable access to the host's `AstCtx` in place
//! (zero AST copies on read or write) and forward heap allocations to the host's
//! global allocator so `Allocator` arena growth is always freed by the same
//! allocator. Compatibility is gated by `ABI_VERSION` and `NATIVE_ABI_FINGERPRINT`.

use std::{
    alloc::{Layout, alloc, alloc_zeroed, dealloc, realloc},
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

use libloading::Library;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::AstCtx;
use swc_next_plugin::abi::{
    ABI_VERSION, Bytes, HostApi, InitFn, NATIVE_ABI_FINGERPRINT, TransformFn,
};

pub use swc_next_plugin::Stage as PluginStage;

use super::v1::{self, Hooks, Stage};
use crate::js::{JsOutput, JsTransformApiOptions};

static PLUGINS: LazyLock<Mutex<HashMap<PathBuf, TransformFn>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

thread_local! {
    static THREAD_PLUGINS: RefCell<HashMap<PathBuf, TransformFn>> = RefCell::new(HashMap::new());
}

/// One native transform plugin pass, addressed by an absolute shared library path.
pub struct NativePlugin<P> {
    pub path: P,
    pub config: String,
    pub stage: PluginStage,
}

static HOST_API: HostApi = HostApi {
    abi_version: ABI_VERSION,
    _reserved: 0,
    native_abi_fingerprint: NATIVE_ABI_FINGERPRINT,
    size: size_of::<HostApi>(),
    alloc: host_alloc,
    alloc_zeroed: host_alloc_zeroed,
    dealloc: host_dealloc,
    realloc: host_realloc,
    config: host_config,
    filename: host_filename,
    stage: host_stage,
    ast_ctx: host_ast_ctx,
    mark_modified: host_mark_modified,
    set_error: host_set_error,
    clock_ns: host_clock_ns,
    record_logic_ns: host_record_logic_ns,
    record_edits: host_record_edits,
};

struct Context<'ast, 'arena> {
    ast: &'ast mut AstCtx<'arena>,
    filename: Option<&'ast str>,
    config: &'ast str,
    stage: u32,
    changed: bool,
    error: Option<String>,
}

unsafe extern "C" fn host_alloc(size: usize, align: usize) -> *mut u8 {
    let Ok(layout) = Layout::from_size_align(size, align) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

unsafe extern "C" fn host_alloc_zeroed(size: usize, align: usize) -> *mut u8 {
    let Ok(layout) = Layout::from_size_align(size, align) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc_zeroed(layout) }
}

unsafe extern "C" fn host_dealloc(ptr: *mut u8, size: usize, align: usize) {
    if let Ok(layout) = Layout::from_size_align(size, align) {
        unsafe { dealloc(ptr, layout) };
    }
}

unsafe extern "C" fn host_realloc(
    ptr: *mut u8,
    old_size: usize,
    align: usize,
    new_size: usize,
) -> *mut u8 {
    let Ok(layout) = Layout::from_size_align(old_size, align) else {
        return std::ptr::null_mut();
    };
    unsafe { realloc(ptr, layout, new_size) }
}

unsafe extern "C" fn host_config(handle: *mut c_void) -> Bytes {
    let context = unsafe { &*handle.cast::<Context<'_, '_>>() };
    Bytes {
        ptr: context.config.as_ptr(),
        len: context.config.len(),
    }
}

unsafe extern "C" fn host_filename(handle: *mut c_void) -> Bytes {
    let context = unsafe { &*handle.cast::<Context<'_, '_>>() };
    match context.filename {
        Some(filename) => Bytes {
            ptr: filename.as_ptr(),
            len: filename.len(),
        },
        None => Bytes::EMPTY,
    }
}

unsafe extern "C" fn host_stage(handle: *mut c_void) -> u32 {
    let context = unsafe { &*handle.cast::<Context<'_, '_>>() };
    context.stage
}

unsafe extern "C" fn host_ast_ctx(handle: *mut c_void) -> *mut c_void {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    std::ptr::from_mut(context.ast).cast()
}

unsafe extern "C" fn host_mark_modified(handle: *mut c_void) {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    context.changed = true;
}

unsafe extern "C" fn host_set_error(handle: *mut c_void, ptr: *const u8, len: usize) {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    if len == 0 || ptr.is_null() {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    context.error = Some(String::from_utf8_lossy(bytes).into_owned());
}

unsafe extern "C" fn host_clock_ns() -> u64 {
    #[cfg(feature = "transform_plugin_timing")]
    return super::plugin_timing::now();
    #[cfg(not(feature = "transform_plugin_timing"))]
    0
}

unsafe extern "C" fn host_record_logic_ns(_duration: u64) {
    #[cfg(feature = "transform_plugin_timing")]
    super::plugin_timing::logic(_duration);
}

unsafe extern "C" fn host_record_edits(_count: u64) {
    #[cfg(feature = "transform_plugin_timing")]
    super::plugin_timing::edit_count(_count);
}

fn load(path: &Path) -> Result<TransformFn, String> {
    if !path.is_absolute() {
        return Err("expected an absolute library path".into());
    }
    if let Some(transform) = THREAD_PLUGINS.with(|cache| cache.borrow().get(path).copied()) {
        return Ok(transform);
    }
    if let Some(&transform) = PLUGINS.lock().unwrap().get(path) {
        THREAD_PLUGINS.with(|cache| {
            cache.borrow_mut().insert(path.to_owned(), transform);
        });
        return Ok(transform);
    }
    let library = unsafe { Library::new(path) }.map_err(|error| error.to_string())?;
    let init = unsafe { library.get::<InitFn>(b"swc_next_plugin_init_v2\0") }
        .map_err(|error| format!("missing swc_next_plugin_init_v2: {error}"))?;
    let mut transform = None;
    let status = unsafe { init(&HOST_API, &mut transform) };
    if status != 0 {
        return Err(format!("initialization failed (status {status})"));
    }
    let transform =
        transform.ok_or_else(|| "initialization did not provide a transform callback".to_owned())?;
    let mut plugins = PLUGINS.lock().unwrap();
    let final_transform = if let Some(&existing) = plugins.get(path) {
        existing
    } else {
        // Keep the loaded shared library alive for the lifetime of the process.
        let _ = Box::leak(Box::new(library));
        plugins.insert(path.to_owned(), transform);
        transform
    };
    drop(plugins);
    THREAD_PLUGINS.with(|cache| {
        cache.borrow_mut().insert(path.to_owned(), final_transform);
    });
    Ok(final_transform)
}

fn run_plugin(
    plugin: &NativePlugin<impl AsRef<Path>>,
    stage: u32,
    filename: Option<&str>,
    ast: &mut AstCtx<'_>,
) -> Result<bool, String> {
    let path = plugin.path.as_ref();
    let with_path =
        |message: String| format!("Native transform plugin {}: {message}", path.display());
    let transform = load(path).map_err(with_path)?;
    let mut context = Context {
        ast,
        filename,
        config: &plugin.config,
        stage,
        changed: false,
        error: None,
    };
    let status = unsafe { transform(&HOST_API, (&raw mut context).cast()) };
    if let Some(error) = context.error {
        return Err(with_path(error));
    }
    if status != 0 {
        return Err(with_path(format!("transform failed (status {status})")));
    }
    Ok(context.changed)
}

struct NativeHooks<'a, P> {
    plugins: &'a [NativePlugin<P>],
    filename: Option<String>,
}

impl<P: AsRef<Path>> Hooks for NativeHooks<'_, P> {
    const HAS_BEFORE_CODEGEN: bool = true;
    type Error = String;

    fn run_plugins<'a>(
        &mut self,
        stage: Stage,
        ast: &mut AstCtx<'a>,
        _allocator: &'a Allocator,
    ) -> Result<bool, String> {
        let target_stage = match stage {
            Stage::AfterParse => PluginStage::AfterParse,
            Stage::BeforeCodegen => PluginStage::BeforeCodegen,
        };
        let mut changed = false;
        for plugin in self.plugins {
            if plugin.stage != target_stage {
                continue;
            }
            #[cfg(feature = "transform_plugin_timing")]
            let result = super::plugin_timing::stage(|| {
                run_plugin(plugin, target_stage as u32, self.filename.as_deref(), ast)
            });
            #[cfg(not(feature = "transform_plugin_timing"))]
            let result = run_plugin(plugin, target_stage as u32, self.filename.as_deref(), ast);
            changed |= result?;
        }
        Ok(changed)
    }
}

/// Run trusted native plugins in order, mutating the host AST directly in place.
/// Syntax and compiler diagnostics are returned in `JsOutput`; plugin failures are `Err`.
///
/// # Safety
/// All libraries must be trusted, built with a matching `rustc` and `swc_next_plugin`
/// ABI fingerprint, and uphold the native plugin contract.
pub unsafe fn transform_js_with_native_plugins<P: AsRef<Path>>(
    source: &str,
    options: JsTransformApiOptions,
    plugins: &[NativePlugin<P>],
) -> Result<JsOutput, String> {
    let filename = options
        .transformer
        .as_ref()
        .and_then(|transformer| transformer.filename.clone())
        .or_else(|| options.filename.clone());
    v1::transform_with_hooks::<true, _>(
        source,
        options,
        &mut NativeHooks { plugins, filename },
    )
}
