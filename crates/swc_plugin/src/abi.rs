//! ABI definitions shared between SWC Next hosts and transform plugins.

use core::ffi::c_void;

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, AstCtx};

/// Current experimental general-purpose plugin ABI version.
pub const ABI_VERSION: u32 = 2;

/// Layout fingerprint of the underlying `swc_next_ecma_ast` native tables (used by Wasm).
pub const AST_LAYOUT_FINGERPRINT: u64 = swc_next_ecma_ast::ffi2::AST_LAYOUT_FINGERPRINT;

/// Strict Rust ABI fingerprint for direct in-place `&mut AstCtx` native plugins.
///
/// Mixes the compiler version (`rustc -vV`), AST schema fingerprint, and key
/// Rust struct sizes/alignments so mismatched native binaries fail cleanly at init.
pub const NATIVE_ABI_FINGERPRINT: u64 = {
    const fn parse_u64(s: &str) -> u64 {
        let bytes = s.as_bytes();
        let mut value = 0_u64;
        let mut i = 0;
        while i < bytes.len() {
            value = value.wrapping_mul(10).wrapping_add((bytes[i] - b'0') as u64);
            i += 1;
        }
        value
    }
    const fn mix(mut hash: u64, value: u64) -> u64 {
        hash ^= value;
        hash = hash.wrapping_mul(0x1000_0000_01b3);
        hash
    }
    let mut hash = parse_u64(env!("SWC_NEXT_RUSTC_HASH"));
    hash = mix(hash, AST_LAYOUT_FINGERPRINT);
    hash = mix(hash, size_of::<AstCtx<'static>>() as u64);
    hash = mix(hash, align_of::<AstCtx<'static>>() as u64);
    hash = mix(hash, size_of::<Ast<'static>>() as u64);
    hash = mix(hash, align_of::<Ast<'static>>() as u64);
    hash = mix(hash, size_of::<Allocator>() as u64);
    hash = mix(hash, align_of::<Allocator>() as u64);
    hash
};

/// High bit of the Wasm transform return length marking a UTF-8 error message.
pub const WASM_ERROR_FLAG: u32 = 0x8000_0000;

/// Borrowed byte slice across the C ABI boundary.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Bytes {
    pub ptr: *const u8,
    pub len: usize,
}

impl Bytes {
    pub const EMPTY: Self = Self {
        ptr: core::ptr::null(),
        len: 0,
    };

    /// # Safety
    /// `self.ptr` must be valid for reads of `self.len` bytes for `'a` when `len > 0`.
    pub unsafe fn as_slice<'a>(self) -> &'a [u8] {
        if self.len == 0 || self.ptr.is_null() {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

pub type TransformFn = unsafe extern "C" fn(*const HostApi, *mut c_void) -> i32;
pub type InitFn = unsafe extern "C" fn(*const HostApi, *mut Option<TransformFn>) -> i32;

/// Host callback table passed to in-process native plugins.
///
/// Native plugins mutate the host's `AstCtx` directly in place with zero copies
/// and forward heap allocations to the host's global allocator so `Allocator`
/// arena chunks are always allocated and freed by the same allocator.
#[repr(C)]
pub struct HostApi {
    pub abi_version: u32,
    pub _reserved: u32,
    pub native_abi_fingerprint: u64,
    pub size: usize,
    pub alloc: unsafe extern "C" fn(size: usize, align: usize) -> *mut u8,
    pub alloc_zeroed: unsafe extern "C" fn(size: usize, align: usize) -> *mut u8,
    pub dealloc: unsafe extern "C" fn(ptr: *mut u8, size: usize, align: usize),
    pub realloc: unsafe extern "C" fn(
        ptr: *mut u8,
        old_size: usize,
        align: usize,
        new_size: usize,
    ) -> *mut u8,
    pub config: unsafe extern "C" fn(*mut c_void) -> Bytes,
    pub filename: unsafe extern "C" fn(*mut c_void) -> Bytes,
    pub stage: unsafe extern "C" fn(*mut c_void) -> u32,
    pub ast_ctx: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub mark_modified: unsafe extern "C" fn(*mut c_void),
    pub set_error: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    pub clock_ns: unsafe extern "C" fn() -> u64,
    pub record_logic_ns: unsafe extern "C" fn(u64),
    pub record_edits: unsafe extern "C" fn(u64),
}
