# swc_ecma_ast

## Safe API

- **Parity with the raw API**: Keep `swc_next_ecma_ast::safe` (behind `feature = "safe"`, not forwarded to `swc_next`) aligned 1:1 in capabilities and naming with the raw AST API (`Ast`, `Key<'id, T>`, `*Data<'id>`, `GetSpan`, `SetSpan`, `CloneIn`, `Visit`/`VisitMut`, `Traverse`/`TraverseMut`, `SubRange`, string pool, and manual node methods such as `BigIntLiteral::value`). Whenever adding, modifying, or removing a monotonic raw API, update `safe` and `tasks/ast_tools/src/generator/safe_ast.rs` together.
- **Minimal public surface**: Do not add extra convenience wrappers, duplicate inherent methods, extra type aliases, or unnecessary public traits in `safe` that do not exist in the raw API. Keep internal branding helpers (`Brand`, sealed sub-range traits) private and avoid exposing unnecessary unsafe escape hatches inside `safe`.
- **Soundness exclusions**: Never expose non-monotonic or unchecked raw operations (`set_data`, `replace_data`, `truncate`, `from_source_range`, `from_node_id_unchecked`) through `safe`, and never allow mutable branded access (`with_mut`, `borrow_mut`, `open`) on read-only borrowed FFI ASTs.
- **Report non-trivial gaps**: If any raw API cannot be simply and cleanly aligned for any reason, report it explicitly instead of silently omitting it or introducing complex workarounds.
- **Integration tests only**: Add tests for `safe` only as integration tests in `tests/safe.rs` (not unit tests in `src/safe.rs`) to verify the public API works end-to-end while enforcing encapsulation.
