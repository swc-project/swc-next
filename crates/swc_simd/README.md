# swc_next_simd

This crate makes the subset of `std::simd` used by this workspace available on
stable Rust. It follows the standard library's API and semantics while portable
SIMD remains unstable.

It uses [`fearless_simd`](https://crates.io/crates/fearless_simd) for native SIMD
instructions on x86-64, AArch64 with NEON, and WebAssembly with SIMD128, and scalar
operations elsewhere, providing a consistent interface across targets.

The `search` module scans long inputs with the widest SIMD level of the running CPU.
On x86-64, it selects SSE2, SSE4.2, AVX2, or AVX-512 at run time, so no build flags
are necessary. Each search is compiled once for each level, which increases the binary
size on x86-64.

Once portable SIMD is stabilized, `std::simd` will be a drop-in replacement for
this compatibility layer. The crate can then re-export the standard library's
types and traits without requiring changes to callers.
