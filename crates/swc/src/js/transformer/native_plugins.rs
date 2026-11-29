//! In-process, experimental C ABI for v1 transform plugins. See
//! `include/swc_next_transform_plugin.h` and its accompanying README.

use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

use libloading::Library;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, AstCtx, GetSpan, NumericLiteral, Visit};

use super::plugin_edits::{MAX_MESSAGE, Snapshot};
use super::v1::{self, Hooks, Stage};
use crate::js::{JsOutput, JsTransformApiOptions};

type TransformFn = unsafe extern "C" fn(*const HostApi, *mut c_void) -> i32;
type InitFn = unsafe extern "C" fn(*const HostApi, *mut Option<TransformFn>) -> i32;
type PluginEntry = Arc<OnceLock<Result<TransformFn, String>>>;

static PLUGINS: LazyLock<Mutex<HashMap<PathBuf, PluginEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[repr(C)]
struct HostApi {
    abi_version: u32,
    size: usize,
    numeric_literals: unsafe extern "C" fn(*mut c_void, *mut *const Literal) -> usize,
    replace_numeric_literals: unsafe extern "C" fn(*mut c_void, *const Edit, usize) -> i32,
    ast_snapshot: unsafe extern "C" fn(*mut c_void, *mut *const u8) -> usize,
    submit_edits: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> i32,
    clock_ns: unsafe extern "C" fn() -> u64,
    record_logic_ns: unsafe extern "C" fn(u64),
}

static HOST_API: HostApi = HostApi {
    abi_version: 1,
    size: size_of::<HostApi>(),
    numeric_literals,
    replace_numeric_literals,
    ast_snapshot,
    submit_edits,
    clock_ns,
    record_logic_ns,
};

#[repr(C)]
struct Literal {
    start: u32,
    end: u32,
    value: f64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Edit {
    index: usize,
    value: f64,
}

struct Literals<'ast, 'arena> {
    ast: &'ast Ast<'arena>,
    nodes: Vec<NumericLiteral>,
    records: Vec<Literal>,
}

impl<'arena> Visit<'arena> for Literals<'_, 'arena> {
    fn ast(&self) -> &Ast<'arena> {
        self.ast
    }

    fn visit_numeric_literal(&mut self, node: NumericLiteral) {
        let span = node.span(self.ast);
        self.nodes.push(node);
        self.records.push(Literal {
            start: span.start,
            end: span.end,
            value: node.value(self.ast),
        });
    }
}

struct Context<'ast, 'arena> {
    ast: &'ast AstCtx<'arena>,
    literals: Option<Literals<'ast, 'arena>>,
    edits: Vec<Edit>,
    error: Option<&'static str>,
    snapshot: Option<Snapshot>,
    packet: Option<Vec<u8>>,
}

unsafe extern "C" fn ast_snapshot(handle: *mut c_void, output: *mut *const u8) -> usize {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    if output.is_null() || !output.is_aligned() {
        context.error = Some("invalid AST snapshot output pointer");
        return 0;
    }
    if context.snapshot.is_none() {
        match Snapshot::collect(context.ast) {
            Ok(snapshot) => context.snapshot = Some(snapshot),
            Err(error) => {
                context.error = Some(error);
                return 0;
            }
        }
    }
    let bytes = &context.snapshot.as_ref().unwrap().bytes;
    unsafe { output.write(bytes.as_ptr()) };
    bytes.len()
}

unsafe extern "C" fn submit_edits(handle: *mut c_void, packet: *const u8, size: usize) -> i32 {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    if packet.is_null()
        || size > MAX_MESSAGE
        || context.snapshot.is_none()
        || context.packet.is_some()
    {
        context.error = Some("invalid AST edit submission");
        return 1;
    }
    context.packet = Some(unsafe { std::slice::from_raw_parts(packet, size) }.to_vec());
    0
}

unsafe extern "C" fn clock_ns() -> u64 {
    #[cfg(feature = "transform_plugin_timing")]
    return super::plugin_timing::now();
    #[cfg(not(feature = "transform_plugin_timing"))]
    0
}

unsafe extern "C" fn record_logic_ns(_duration: u64) {
    #[cfg(feature = "transform_plugin_timing")]
    super::plugin_timing::logic(_duration);
}

unsafe extern "C" fn numeric_literals(handle: *mut c_void, output: *mut *const Literal) -> usize {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    if output.is_null() || !output.is_aligned() {
        context.error = Some("invalid numeric literal output pointer");
        return 0;
    }
    let literals = context.literals.get_or_insert_with(|| {
        let mut literals = Literals {
            ast: unsafe { context.ast.ast() },
            nodes: Vec::new(),
            records: Vec::new(),
        };
        literals.visit_program(context.ast.root_program());
        literals
    });
    let records = if literals.records.is_empty() {
        std::ptr::null()
    } else {
        literals.records.as_ptr()
    };
    unsafe { output.write(records) };
    literals.records.len()
}

unsafe extern "C" fn replace_numeric_literals(
    handle: *mut c_void,
    edits: *const Edit,
    count: usize,
) -> i32 {
    let context = unsafe { &mut *handle.cast::<Context<'_, '_>>() };
    if count == 0 {
        return 0;
    }
    let len = context
        .literals
        .as_ref()
        .map_or(0, |literals| literals.records.len());
    if edits.is_null() || !edits.is_aligned() || count > len {
        context.error = Some("invalid numeric edit batch");
        return 1;
    }
    let edits = unsafe { std::slice::from_raw_parts(edits, count) };
    if edits
        .iter()
        .any(|edit| edit.index >= len || !edit.value.is_finite() || edit.value.is_sign_negative())
    {
        context.error = Some("invalid numeric edit index or value");
        return 1;
    }
    context.edits.extend_from_slice(edits);
    0
}

fn load(path: &Path) -> Result<TransformFn, String> {
    if !path.is_absolute() {
        return Err("expected an absolute library path".into());
    }
    let entry = {
        let mut plugins = PLUGINS.lock().unwrap();
        Arc::clone(plugins.entry(path.to_owned()).or_default())
    };
    entry
        .get_or_init(|| {
            let library = unsafe { Library::new(path) }.map_err(|error| error.to_string())?;
            let library = Box::leak(Box::new(library));
            let init = unsafe { library.get::<InitFn>(b"swc_next_plugin_init_v1\0") }
                .map_err(|error| format!("missing swc_next_plugin_init_v1: {error}"))?;
            let mut transform = None;
            let status = unsafe { init(&HOST_API, &mut transform) };
            if status != 0 {
                return Err(format!("initialization failed (status {status})"));
            }
            transform.ok_or_else(|| "initialization did not provide a transform callback".into())
        })
        .clone()
}

fn run_plugin(path: &Path, ast: &mut AstCtx<'_>) -> Result<bool, String> {
    let with_path =
        |message: String| format!("Native transform plugin {}: {message}", path.display());
    let transform = load(path).map_err(with_path)?;
    let mut context = Context {
        ast,
        literals: None,
        edits: Vec::new(),
        error: None,
        snapshot: None,
        packet: None,
    };
    let status = unsafe { transform(&HOST_API, (&raw mut context).cast()) };
    if let Some(error) = context.error {
        return Err(with_path(error.into()));
    }
    if status != 0 {
        return Err(with_path(format!("transform failed (status {status})")));
    }
    if let Some(packet) = context.packet {
        if !context.edits.is_empty() {
            return Err(with_path(
                "cannot mix numeric and generic edits in a pass".into(),
            ));
        }
        return context
            .snapshot
            .unwrap()
            .apply(ast, &packet)
            .map_err(with_path);
    }
    if context.edits.is_empty() {
        return Ok(false);
    }
    let nodes = context.literals.unwrap().nodes;
    let edits = context.edits;
    let ast = unsafe { ast.ast_mut() };
    for edit in edits {
        nodes[edit.index].set_value(ast, edit.value);
    }
    Ok(true)
}

struct NativeHooks<'paths, P>(&'paths [P]);

impl<P: AsRef<Path>> Hooks for NativeHooks<'_, P> {
    const HAS_BEFORE_CODEGEN: bool = false;
    type Error = String;

    fn run_plugins<'a>(
        &mut self,
        _stage: Stage,
        ast: &mut AstCtx<'a>,
        _allocator: &'a Allocator,
    ) -> Result<bool, String> {
        let mut changed = false;
        for path in self.0 {
            #[cfg(feature = "transform_plugin_timing")]
            let result = super::plugin_timing::stage(|| run_plugin(path.as_ref(), ast));
            #[cfg(not(feature = "transform_plugin_timing"))]
            let result = run_plugin(path.as_ref(), ast);
            changed |= result?;
        }
        Ok(changed)
    }
}

/// Run trusted native plugins in order after parsing and before built-in transforms.
/// Each library must be supplied by absolute path and implement the v1 C ABI.
/// Syntax and compiler diagnostics are returned in `JsOutput`; plugin failures are `Err`.
///
/// # Safety
/// All libraries must be trusted and uphold the ABI contract, including pointer
/// lifetimes and concurrent use. Their code runs with full access to the host process.
pub unsafe fn transform_js_with_native_plugins<P: AsRef<Path>>(
    source: &str,
    options: JsTransformApiOptions,
    paths: &[P],
) -> Result<JsOutput, String> {
    v1::transform_with_hooks::<true, _>(source, options, &mut NativeHooks(paths))
}
