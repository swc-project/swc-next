# swc_ecma_ast

## Safe Branded API

- **Single unified representation**: Parameterize AST storage, handles, and visitor/traversal traits by a brand `B` defaulting to `brand::Brand<'static>`. Keep safe monotonic operations generic over `B` instead of duplicating generated wrapper types or type aliases.
- **Soundness boundary**: Restrict any operation that breaks storage monotonicity, mutates a node's concrete kind in place, constructs handles from raw indices/offsets, or inserts unvalidated source-backed metadata strictly to `Brand<'static>`. Never expose mutable branded access on read-only borrowed ASTs.
- **Minimal `brand` surface**: Keep `pub mod brand` limited to `Brand<'id>`, `Guard<'id>`, and `guard!`; hide macro internals in `#[doc(hidden)] pub mod __private` and keep internal helpers private.
- **Integration tests only**: Put tests for the branded safe API in `tests/` rather than unit tests inside `src/brand.rs` so they exercise only the public encapsulation boundary.
