# React Compiler conformance

`fixture/` contains all 25 original SWC frontend inputs, plus regression cases for optional chaining, TypeScript exports and function signatures. The signatures and type-only import expectations were emitted by the original SWC frontend. The native suite uses the original compiler modes. Compile-pass cases must compile without diagnostics; the binding-renames case must report `incompatible-library` and still compile its sibling component. Skip-pass cases must produce no changes, diagnostics or events in both infer and annotation mode. Build-pass cases exercise conversion even if the compiler declines to emit.

The native oracle reparses actual and expected output with Next and compares the complete reprinted programs, using decoded JSX text rather than entity spelling. The original inputs are unchanged. Six differences from the upstream harness are intentional:

- Next rejects the bare TS instantiation `box.makeValue<T>` as an assignment target and returns an empty recovery program. Only when this is the sole diagnostic at that target, the build-pass test substitutes `box.makeValue as typeof box.makeValue<T>` and checks conversion of the complete module. A change to accept the original syntax runs it directly.
- The import-attributes expectation retains the input's quoted `"type"` key. Both forms have the same key value.
- `captured_body_binding.tsx` expects parentheses around the object returned by the arrow in `setErrors`. Without them the original output's spread is invalid JavaScript.
- `jsx_text_entities.tsx` keeps the entity-derived space in `Trimmed` as `{" "}`, matching the Next JSX transform. The original SWC frontend trims it.
- `jsx.tsx` keeps `{...dashboard.actions}` as a spread child instead of an expression child, matching the Next JSX transform. The original SWC frontend drops the spread.
- `expressions_and_patterns.tsx` prints the `__proto__` property key as a quoted string to preserve prototype-setter semantics after React Compiler shorthand normalization.

Run `cargo test --locked -p swc_next_ecma_react_compiler` for native conformance. Debug test builds skip the two `long-call-chains` inputs and `mode-annotation/input/plain.js`, which contains the same deep chain. Unoptimized HIR lowering exhausts the stack on these three inputs. Use `--release` for full coverage, including a separate adapter round trip on a 2 MiB thread stack for the ordinary and optional call chains that the compiler normally skips. The Wasm ABI has no option or diagnostic channel: the host integration test compares the actual guest against native defaults on every input, including those whose native fixtures select a different mode. It reuses one worker and executes the emitted access and grouping regressions in Node 24+. The chain test runs the React Compiler and identifier-renaming plugins in both orders, comparing independently relinked modules in one shared-memory worker with separate workers.

Build the identifier-renaming guest with the `cargo rustc` command in [Plugin transforms](../../../../tasks/benchmark/README.md#plugin-transforms), then run:

```sh
pnpm --filter @swc-next/react-compiler build:wasm
SWC_VISITOR_WASM="$PWD/target/wasm32-unknown-unknown/wasm-release/benchmark_wasm_plugin.wasm" \
REACT_COMPILER_WASM="$PWD/plugins/wasm/react-compiler/dist/react-compiler.wasm" \
  cargo test --release --locked -p swc_next_ecma_react_compiler --features wasm_plugin_tests --test wasm -- --ignored
```
