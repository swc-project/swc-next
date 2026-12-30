---
title: JavaScript plugins
description: Write synchronous JavaScript AST plugins for transformSync, including stage selection, AST edits, and opt-in semantic scope analysis.
---

# JavaScript plugins

JavaScript plugins let you inspect and rewrite ESTree-compatible ASTs during `transformSync` using the same synchronous visitor hooks as [`walk`](/guide/walk).

## A minimal plugin

A plugin is a plain object with a `name` and a `visitor`:

```js
import { transformSync } from "@swc-next/core";

const removeDebugger = {
  name: "remove-debugger",
  visitor: {
    DebuggerStatement(_node, ctx) {
      if (ctx.index !== null) ctx.remove();
      else ctx.replace({ type: "EmptyStatement" });
    },
  },
};

const output = transformSync("const answer: number = 42; debugger;", {
  filename: "input.ts",
  plugins: [removeDebugger],
});

console.log(output.code); // const answer = 42;
```

Visitor hooks must be synchronous. Use `ctx` methods (`replace`, `remove`, `insertBefore`, `insertAfter`, `skip`, `stop`) for structural edits, or mutate scalar fields such as `Identifier.name` directly. See the [Walk API](/api/javascript/walk) for all hook forms and [AST types](/api/javascript/types) for node shapes.

## Choosing a stage

Set `stage` to control whether your plugin runs before or after SWC Next's built-in transforms:

- **`"afterParse"` (default)** — runs right after parsing, before TypeScript erasure, JSX lowering, and syntax downleveling. Use this when you need to inspect or rewrite original source syntax (JSX elements, TypeScript annotations, ES imports, or user-authored statements).
- **`"beforeCodegen"`** — runs after all built-in transforms, right before code generation. Use this to post-process the post-transform AST (for example, adding a header or rewriting lowered output; TypeScript or JSX syntax remains if those transforms are disabled).

```js
const addBanner = {
  name: "add-banner",
  stage: "beforeCodegen",
  visitor: {
    Program(node) {
      node.body.unshift({
        type: "ExpressionStatement",
        expression: { type: "Literal", value: "use strict" },
        directive: "use strict",
      });
    },
  },
};
```

## Scope-aware transforms (`semantic: true`)

Syntax-only matching is easy to trick with shadowed variables. For example, removing every `console.log(...)` call would accidentally break this code:

```js
function logWith(console) {
  console.log("keep me"); // local parameter, not global console
}
console.log("remove me"); // global console
```

Set `semantic: true` on your plugin to receive read-only scope, binding, and reference helpers on `ctx`:

```js
const removeGlobalConsole = {
  name: "remove-global-console",
  semantic: true,
  visitor: {
    ExpressionStatement(node, ctx) {
      if (node.expression.type !== "CallExpression") return;
      const { callee } = node.expression;
      if (
        callee.type === "MemberExpression" &&
        callee.object.type === "Identifier" &&
        callee.object.name === "console" &&
        ctx.bindingOf(callee.object) === null
      ) {
        if (ctx.index !== null) ctx.remove();
        else ctx.replace({ type: "EmptyStatement" });
      }
    },
  },
};
```

Because `ctx.bindingOf(callee.object)` returns `null` for unresolved globals and a `Binding` object for the local parameter, only the global `console.log("remove me")` call is removed.

### Tracking bindings and generating safe names

You can inspect declarations with `ctx.bindingOf()` and generate collision-free identifiers with `ctx.scope.generateUidIdentifier()` (or `ctx.scope.generateUid()`):

```js
const aliasUsedImports = {
  name: "alias-used-imports",
  semantic: true,
  visitor: {
    ImportDeclaration(node, ctx) {
      if (node.source.value !== "http-client") return;

      for (const spec of node.specifiers) {
        if (spec.type !== "ImportSpecifier") continue;

        const binding = ctx.bindingOf(spec.local);
        const hasValueRef = binding?.references.some((ref) => !ref.isType);
        // Skip type-only or unused imports
        if (!binding?.isValue || !hasValueRef) continue;

        const helperId = ctx.scope.generateUidIdentifier(spec.local.name);
        ctx.insertAfter({
          type: "VariableDeclaration",
          kind: "const",
          declarations: [
            {
              type: "VariableDeclarator",
              id: helperId,
              init: { type: "Identifier", name: spec.local.name },
            },
          ],
        });
      }
    },
  },
};
```

See the [Semantic API](/api/javascript/semantic) for `ctx.scope`, `ctx.bindingOf`, `ctx.declarationOf`, `ctx.referenceOf`, and the full `Scope`, `Binding`, `BindingDeclaration`, and `Reference` reference.

:::note
Semantic data is a **read-only snapshot** taken at the start of your plugin's pass. Editing the AST during the walk does not update the snapshot mid-pass, and newly created nodes return `null`. Generated UIDs avoid collisions with identifiers in the snapshot and with earlier `generateUid` calls in the same pass.
:::

## Designing plugins for performance

Pass scheduling affects both users and authors (see [Using plugins](/guide/plugins/using-plugins#how-plugins-are-scheduled) for the full model):

- **Only enable `semantic: true` when needed.** Every semantic plugin starts a new Rust ↔ JS pass and triggers fresh semantic analysis. Non-semantic plugins can share the current AST transfer pass with neighboring plugins in the same stage.
- **Stay friendly to `mergePlugins`.** Users can fuse non-semantic plugins into one shared walk with `mergePlugins`. Calling `ctx.stop()` or skipping large subtrees with `ctx.skip()` will also stop or skip any other plugin merged into that walk, so avoid them unless necessary.

## Errors, source maps, and comments

- **Errors**: When any plugin is active, syntax errors, enabled `parser.semanticErrors` (checked both before and after the `"afterParse"` stage), and built-in transform errors throw a `SyntaxError` with a `.diagnostics` array instead of returning in `output.diagnostics`.
- **Source maps**: When `sourceMap: true`, existing nodes that you move still map back to their original source locations. Newly constructed nodes have no original source span.
- **Comments**: Existing comments stay anchored to their original source positions and do not automatically move with relocated nodes.
