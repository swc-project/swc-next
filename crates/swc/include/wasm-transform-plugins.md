# Wasm transform plugins (experimental)

The native Node.js `@swc-next/core` and `@swc-next/transformer` bindings accept
ordered `[absolutePath, configString]` pairs in `wasmPlugins`. Config is opaque
UTF-8; the guest can interpret it as JSON or another format. The Rust API is
`swc_next::js::transformer::wasm_plugins::transform_js_with_wasm_plugins`, behind
the `wasm_transform_plugins` feature. This does not accept `.swcrc`, resolve npm
package names, or load upstream SWC binaries.

```sh
rustup target add wasm32-unknown-unknown
rustc --edition=2024 --crate-type=cdylib --target=wasm32-unknown-unknown -O \
  npm/core/test/fixtures/wasm-transform-plugin.rs -o /tmp/swc-next-numbers.wasm
```

```js
import { transformSync } from '@swc-next/core';

const { code } = transformSync('export const answer: number = 20;', {
  filename: 'input.ts',
  wasmPlugins: [
    ['/tmp/swc-next-numbers.wasm', 'add'],
    ['/tmp/swc-next-numbers.wasm', 'double'],
  ],
});
// export const answer = 42;
```

Each entry runs in a fresh Wasmtime instance after parsing and before lowering.
The next entry sees the resulting host AST, not the original input and not the
previous instance's memory. Compiled modules and load/compile errors are cached
by absolute path for the lifetime of the binding; restart to reload a path.
Instances, config, ASTs, and edits are not cached. A parse error skips all
plugins; plugin failures stop the pipeline and surface as an error with the
pass index and path. Built-in diagnostics still use the normal diagnostics
output. Comments and source maps remain host-owned; generated children have no
original source positions. The Wasm host/browser build rejects nonempty
`wasmPlugins`. This option cannot be combined with `plugins` or `nativePlugins`.

Upstream SWC's `swc/src/plugin.rs` serializes a versioned `Program`, then feeds
each executor's output bytes into the next executor. SWC Next follows that
ordering, but keeps a typed host AST and sends a new read-only snapshot for
each pass. A guest returns edit commands, not a serialized Rust AST. No SWC
AST, serialization, plugin macro, runtime imports, or guest ABI are compatible.

No WASI or production host imports are provided. A pass is limited to 100M
Wasmtime fuel, a 512 KiB Wasm stack, one instance and memory, 128 MiB of linear
memory, one table of at most 10,000 elements, a 16 MiB module, and a 32 MiB
message. The message limit applies to the combined input and separately to
output. These are not a wall clock deadline, a module-cache bound, or a
security review. Load only trusted modules and do not allow untrusted input to
choose module paths. The native ABI is not sandboxed at all.

## Wire version 1

Guest exports:

| Export | Wasm signature | Contract |
| --- | --- | --- |
| `memory` | `memory32` | Contiguous guest memory |
| `swc_next_plugin_abi` | `() -> i32` | Returns `1` |
| `swc_next_plugin_alloc` | `(i32) -> i32` | Allocates the combined message; `0` fails |
| `swc_next_plugin_transform` | `(i32, i32, i32) -> i64` | Receives pointer, AST length, and config length. Output pointer in low 32 bits, length in high 32 bits. Zero length means no edits. |

Host writes AST bytes followed by config bytes at the allocated pointer. Output
must remain readable until the call returns; the host copies it and then drops
the instance. No deallocation export is needed. All integers are little-endian,
unpacked by reading bytes, not by casting to an internal compiler struct.

The AST starts with four `u32`s: version, row count, root row ID, string table
length. Each 32-byte record holds eight `u32`s: kind, parent, first, second,
flags, text offset, text length, and a reserved zero. The UTF-8 string table
follows immediately. Row IDs are pass-local and not ordered by traversal. Rows
may be absent (`kind = 0xffffffff`), including rows detached by a prior pass.
Live rows can be traversed once by scanning the table, or indexed by `parent`.
`0xffffffff` denotes a missing reference. The snapshot is a projection: every
reachable node has a row, but unexposed kinds are `OTHER` and do not publish
named fields or payload. Do not use row IDs or parent links as source offsets.

Fields use kinds in [`swc_next_plugin_wire.h`](./swc_next_plugin_wire.h).
`flags & SWC_NEXT_EXPR` marks expression slots, as distinct from typed edges
such as assignment targets. The low flags and child fields are:

| Kind | First | Second | Low flags / text |
| --- | --- | --- | --- |
| Import | source | — | bit 0: type-only or phased |
| Import default | local | — | — |
| Declarator | binding | initializer | — |
| Tagged template | tag | quasi | — |
| Member | object | property | bit 0: computed; bit 1: optional |
| Call | callee | — | bit 0: optional |
| Identifier | — | — | decoded name |
| String | — | — | decoded value; bit 0: value contains lone surrogates, omitted |
| Meta | keyword | property | — |
| JSX opening | name | — | — |
| JSX attribute | name | value | — |
| Unary | argument | — | bit 0: `delete` |
| Parenthesized | expression | — | — |
| Number | low bits | high bits | IEEE 754 double |

A nonempty result starts with the `u32` edit count. Each command starts with a
`u32` opcode and a `u32` target. A string is `u32` byte length followed by
UTF-8; a scalar is a `u32` tag (`NULL`, `FALSE`, `TRUE`, `UTF8`) followed by a
string for `UTF8`. Supported commands:

- `SET_NUMBER`: number target, 64-bit nonnegative finite double payload.
- `REMOVE_ATTRIBUTE`: JSX attribute target, no payload.
- `REPLACE_SCALAR`: member expression target in a replaceable expression slot,
  scalar payload. Chain wrappers, assignment targets, and direct operands of
  `delete` and TypeScript wrappers cannot be replaced.
- `WRAP_TAG`: tagged template target, ASCII method identifier, ASCII object
  property identifier other than `__proto__`, and scalar. Wraps `tag` as
  `tag.method({ property: scalar })`, preserving the template and its expressions.

The host validates the entire buffer before applying it, rejects duplicate
targets and invalid kinds/slots, and leaves detached descendants unreachable.
An alternative result starts with `0xffffffff`, followed by diagnostic UTF-8
(no length field); this fails the transform. Traps, bad pointers, malformed
messages and ABI mismatches also fail it. There is no guest warning stream.
