# Native transform plugins (experimental)

Build a shared library for the host's OS and architecture against
[`swc_next_transform_plugin.h`](./swc_next_transform_plugin.h). For example, on macOS:

```sh
clang -std=c11 -dynamiclib -I crates/swc/include \
  npm/core/test/fixtures/native-transform-plugin.c -o /tmp/swc-next-numbers.dylib
```

The example increments numeric literals. In Node.js, pass its absolute path
to `transformSync` as `nativePlugins: ["/tmp/swc-next-numbers.dylib"]`.

- Export `swc_next_plugin_init_v1`. Check `abi_version` and that `size` covers the
  last API field you use before reading it; initialize the output function
  pointer and return zero on success. Nonzero init or transform statuses fail
  the transform. ABI v1 fields are append-only; a size check does not promise
  compatibility with later experimental ABI versions.
- Use the API table received by each transform with that call's context. The
  context and returned literal slice are borrowed for that call on its calling
  thread only. Do not free or retain them. Positions are UTF-8 byte offsets
  into the original source, with an exclusive end.
- `numeric_literals` collects a read-only snapshot on first use. Submit a
  batch of indexes into that slice with `replace_numeric_literals`. Edits are
  copied before the host call returns; replacement values must be finite and
  nonnegative (excluding negative zero). The host applies edits in submission
  order only if the plugin succeeds and every batch is valid. Each plugin sees
  the previous plugin's edits.
- For structural edits, size-check through `submit_edits`. `ast_snapshot`
  exposes a borrowed, pass-local AST snapshot; `submit_edits` copies one
  batch using the [wire format](./wasm-transform-plugins.md). The host rejects
  mixing that batch with legacy numeric edits. Snapshot construction, edit
  validation and AST application are host work, not plugin business logic.
  The trailing timing hooks are for instrumented builds only; ordinary hosts
  return zero and ignore timing records.
- Libraries run in-process, are cached by absolute path per binding instance
  (including initialization errors), and are never unloaded. Restart the process
  to reload a changed library. Different binding instances can initialize the
  same library independently, and transforms can run concurrently. Don't unwind
  across C; invalid pointers or native crashes can take down the process.
