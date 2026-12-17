# `@swc-next/semantic`

Lazy, read-only semantic snapshot over SWC Next binary semantic buffers (`@swc-next/protocol/semantic`) for JavaScript transform plugins.

## Capabilities

- Zero-copy construction over a serialized semantic buffer.
- Lazily instantiated `Scope`, `Binding`, and `Reference` views.
- Value-space lexical scope lookup (`getBinding`, `hasBinding`, `getOwnBinding`, `hasOwnBinding`) with `arguments` barrier handling.
- Direct AST-node binding lookup (`bindingOf(node)`), constant/reference inspection (`isConstant`, `isReferenced`, `references`, `isValue`, `isType`), and file-wide collision-free UID generation (`generateUid`, `generateUidIdentifier`).

## Usage

```ts
import { createSemantic } from "@swc-next/semantic";

const semantic = createSemantic(buffer, {
  resolver: {
    getNode: (nodeId) => nodes[nodeId],
    getNodeId: (node) => nodeIds.get(node),
    getNodeName: (nodeId) => names[nodeId],
  },
});

const binding = semantic.rootScope.getBinding("foo");
if (binding && binding.isValue && !binding.isReferenced) {
  // unused value binding
}
```

## Limitations

- Read-only snapshot of the Rust semantic analysis pass; mutating AST nodes in JavaScript does not incrementally update bindings or references.
- Name-based lookups (`getBinding`, `bindings`, `generateUid`) require a `resolver` that resolves node names.
