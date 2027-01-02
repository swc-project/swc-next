# Transformer roadmap

The [design](design.md) targets ES2015 and later. The priorities below cover
production use within that range. Lazy CommonJS loading and options that
require file access remain outside this work.

## Preserve observable behavior

- [Top-level resource disposal](../src/plugins/explicit_resource_management/program.rs)
  and [SystemJS registration](../src/module/systemjs/hoist.rs) can move an
  exported `const` into a shared `var`. An early read can yield `undefined`
  and a later reassignment can succeed. Run the same cases through both
  paths. Require `ReferenceError` on the early read and `TypeError` on
  reassignment, then cover cycles between modules.
- When decorator lowering is off, a **decorated field**
  can survive on a target that lacks class fields. Define which combinations
  to lower and which to diagnose. Check initialization order, private access
  and replacement classes together.
- Reduce [fixture differences](../../../tasks/testsuite/snapshots)
  to execution cases for receiver binding, side effects and iterator closing.
  Check comments and source maps where generated wrappers move expressions.

## Make host requirements explicit

A [syntax target](../src/features/mod.rs) alone cannot decide these cases.

- Preserved modules can retain `import()`, `import.meta`, import attributes
  and quoted export names. Check these against each output format. Treat
  hashbang support as a host requirement.
- Compare the [CommonJS `import.meta.resolve` helper](../../../packages/helpers/esm/_module_meta.js)
  with Node's ESM resolver for conditional `exports` and `#imports`.
  `require.resolve` can select the `require` target or reject an `import`-only
  entry. Resolving paths with `new URL` skips symlink resolution and accepts
  encoded path separators.
- Lowering `for await` or `await using` at module scope can leave top-level
  `await`. Verify asynchronous execution with native modules and SystemJS,
  and diagnostics for synchronous wrappers.
- Replacing `123n` with `BigInt("123")` still needs a runtime implementation.
  A `RegExp` constructor still needs support for the pattern and flags.
  Test [helpers](../../../packages/helpers) with loaders that consume the ESM
  entry point through `require`. Measure what survives bundling in each format.

## Verify the public path

- Compare [output checks](../tests/README.md#output-checks) and
  [execution results](../../../tasks/testsuite/snapshots/transform_v2_ecma_exec.snap)
  separately. Successful parsing alone cannot establish runtime equivalence.
- [Compare V1 and V2](../../../tasks/benchmark/README.md#instructions-and-profiles)
  from a parsed AST to a tree ready for code generation. Include the cost of
  collecting facts when evaluating subtree skips and verify identical code,
  maps and diagnostics.
- The [JavaScript bridge](../../swc/src/js/transformer/bridge/mod.rs) still
  uses V1. Before making V2 available there, verify option encoding, feature
  overrides and diagnostics end to end against the [Rust entry point](../../swc/src/js/transformer/v2.rs).
