# `@swc-next/semantic`

Lazy JavaScript and TypeScript semantic view over SWC Next binary semantic buffers (`@swc-next/protocol/semantic`).

## Capabilities

- Zero-copy construction over a serialized semantic buffer (`SemanticBuffer` or `Uint8Array` / `ArrayBuffer`).
- Lazily instantiated and cached `Scope`, `Binding`, `Declaration`, and `Reference` objects.
- Lexical scope chain lookup with `arguments` barrier handling and TypeScript declaration-space filtering (`value`, `type`, `namespace`, `typeof`, `any`).
- Constant-binding analysis, redeclaration inspection, unresolved global detection, and monotonic `generateUid()`.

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
if (binding && !binding.isReferenced) {
  // unused binding
}
```

## Limitations

- Read-only snapshot of the Rust semantic analysis pass; mutating AST nodes in JavaScript does not incrementally update bindings or references.
- Name-based lookups (`getBinding`, `hasGlobal`, `generateUid`) require a `resolver` that can resolve node names (either via `getNodeName` or `getNode`).
