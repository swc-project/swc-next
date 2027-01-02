# Transformer design

## One lowering traversal

TypeScript, JSX and JavaScript share a [visitor](../src/driver.rs). Consider
this TSX expression on a target that lacks object spread and optional chaining.

```tsx
const view = <Card {...props} title={user?.name as string} />
```

The JSX hook creates a call before the visitor descends into its arguments.
The same traversal can now erase the assertion, lower the optional access
and rewrite the props object. Exit hooks see completed children. A replacement
root reaches later hooks at that node without another walk of its children.

```text
parse → prepare → [analyze] → [shared lowering] → [module conversion] → emit
```

The parser keeps parentheses for V2. [Preparation](../src/normalize.rs)
scans the node table before binding, removes expression parentheses and
flattens nested comma expressions. Retained TypeScript types keep their
grouping. A file that only needs numeric separators removed or directive
strings escaped can go straight to emission.

The same scan [records syntax](../src/normalize/syntax.rs) across the file,
including syntax after the first rewrite. The scan can restrict itself to
parentheses and sequences when nothing consumes the other facts.
[`Transformer::prepare`](../src/lib.rs) returns a transformer for this file
only when more work remains. Diagnostics can still require analysis.

## Decisions at each node

A [feature](../src/features/mod.rs) describes syntax a platform can keep.
Editions and engine queries both produce a set of native capabilities.
[Overrides](../../swc/src/js/transformer/v2.rs) can request or suppress a
rewrite without changing that set.

The initial switches are the intersection of the features found in the
file and the rewrites requested by the target and options. The target
can be shared across files. Each file has its own switches.

The driver fixes the order of hooks. Each node reaches the relevant hooks
in that order, with no separate plug-in selection step. A hook can skip its
own rewrite while the visitor continues into the children. Related features
can decide together when the necessary information becomes available.

A hook that produces new syntax can activate its lowering for subsequent
hooks. For example, [logical assignment](../src/plugins/logical_assignment.rs)
can turn `x ??= value` into `x ?? (x = value)` and activate nullish coalescing.
The next hook at the same node lowers `??` only if the target and overrides
request it. The [isolated example](../examples/logical_assignment) keeps
`??`. The [execution tests](../tests/execute.rs) exercise both outcomes.

[Assumptions](../src/assumptions.rs) describe which behavior the program
can give up. For example, assignment to a public field may invoke an inherited
setter. See the [Babel assumptions](https://babeljs.io/docs/assumptions)
and [loose preset](https://babeljs.io/docs/assumptions#migrating-from-babelpreset-envs-loose-and-spec-modes).

## State that spans rewrites

- A [define](../src/plugins/define) supplies a complete expression in syntax
  the target can run. The visitor inserts it once and skips its subtree.
  Module conversion still rewrites references to imports in that expression.
- Before removing **runtime imports**, [TypeScript](../src/plugins/typescript) needs the
  [JSX factory](../src/plugins/react/pragma.rs).
  A factory can be used even when its name never appears in an expression.
  The scan also identifies enums, namespaces and import aliases that need a
  runtime plan. Ordinary imports use their bound references directly.
- [Class elements](../src/plugins/class) share private names and
  **initialization order**. Decorator metadata may need a type before erasure.
- The [context](../src/context) registers **generated references** in their
  evaluation scope. A temporary in a parameter default must be visible before
  the body runs. A declaration can be queued for later insertion. This lets
  [helpers](../src/context/helpers.rs) share a namespace even when their
  first use is inside a nested function.

## Why module conversion runs last

[Conversion](../src/module) needs the final set of runtime imports and exports,
including dependencies added during lowering. It follows bindings so a local
name cannot accidentally become an import read. Rewriting a named import call
as `(0, dep.fn)()` keeps the call from acquiring `dep` as its receiver.

Preserving modules skips that traversal. See the [roadmap](roadmap.md)
for the remaining limits on module and runtime behavior.
