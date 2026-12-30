---
title: Semantic
description: Read-only scopes, bindings, references, and UID generation shared by parseSync and JavaScript plugins.
---

# Semantic

The semantic API exposes read-only scope, declaration, and reference information for JavaScript and TypeScript ASTs. Its types (`Semantic`, `Scope`, `Binding`, `BindingDeclaration`, `Reference`, `ScopeKind`, `BindingKind`, `ReferenceSpace`) are re-exported by `@swc-next/core`, `@swc-next/parser`, `@swc-next/transformer`, their WebAssembly packages, and `@swc-next/types/semantic`.

## Obtaining semantic data

Semantic analysis is opt-in and available from two entry points:

- **[`parseSync`](/api/javascript/parser#semantic)**: pass `{ semantic: true }` to receive a `Semantic` snapshot on `result.semantic`.
- **[JavaScript plugins](/guide/plugins/javascript#scope-aware-transforms-semantic-true)**: set `semantic: true` on a plugin to access `ctx.scope`, `ctx.bindingOf(node)`, `ctx.declarationOf(node)`, and `ctx.referenceOf(node)` on `PluginContext`.

```js
import { parseSync } from "@swc-next/core";

const { semantic } = parseSync("const count = 1; console.log(count);", {
  semantic: true,
});

const binding = semantic.rootScope.getOwnBinding("count");
binding?.isConstant; // true
binding?.references.length; // 1

const globals = semantic.references
  .filter((ref) => ref.binding === null)
  .map((ref) => ref.node?.name);
// ["console"]
```

## Snapshot semantics

- **Read-only and lazy**: scopes, bindings, references, and scope-binding maps are computed lazily on first access.
- **Frozen at capture time**: mutating the AST (for example, inside a plugin pass) does not update the snapshot mid-pass, and newly constructed AST nodes return `null` from `parentOf`, `scopeOf`, `bindingOf`, `declarationOf`, and `referenceOf`.

## Semantic

Returned as `result.semantic` by `parseSync(source, { semantic: true })`:

```ts
interface Semantic<TNode = Node> {
  readonly rootScope: Scope<TNode>;
  parentOf(node: TNode): TNode | null;
  scopeOf(node: TNode): Scope<TNode> | null;
  referenceOf(node: TNode): Reference<TNode> | null;
  bindingOf(node: TNode): Binding<TNode> | null;
  declarationOf(node: TNode): BindingDeclaration<TNode> | null;
  readonly scopes: readonly Scope<TNode>[];
  readonly bindings: readonly Binding<TNode>[];
  readonly references: readonly Reference<TNode>[];
}
```

| Member | Behavior |
| --- | --- |
| `rootScope` | Top-level program `Scope`. |
| `parentOf(node)` | Returns the parent AST node containing `node`, or `null` for the root program or unrelated nodes. |
| `scopeOf(node)` | Returns the `Scope` created directly by `node`, or `null` if `node` does not create a scope. |
| `bindingOf(node)` | Returns the `Binding` declared or referenced by an `Identifier` / `JSXIdentifier`, or `null` for unresolved globals, property names, or newly created nodes. |
| `declarationOf(node)` | Returns per-declaration metadata (`BindingDeclaration`) for a declaration AST node (such as an entry of `binding.declarations` or `ref.declarations`), or `null` for reference sites, non-declarations, or newly created nodes. |
| `referenceOf(node)` | Returns the `Reference` for a reference `Identifier` / `JSXIdentifier`, or `null` for declarations, property names, labels, or newly created nodes. |
| `scopes`, `bindings`, `references` | Lazily materialized arrays of all scopes, bindings, and references in the file. |

## Scope

Represents a lexical scope in the file. Value-space lookup methods only search value bindings (skipping TypeScript type-only bindings):

```ts
type ScopeKind =
  | "global"
  | "module"
  | "function"
  | "block"
  | "class"
  | "staticBlock"
  | "with"
  | "tsModule";

interface Scope<TNode = Node> {
  readonly kind: ScopeKind;
  readonly node: TNode | undefined;
  readonly parent: Scope<TNode> | null;
  readonly root: Scope<TNode>;
  readonly bindings: ReadonlyMap<string, Binding<TNode>>;

  getBinding(name: string): Binding<TNode> | null;
  hasBinding(name: string): boolean;
  getOwnBinding(name: string): Binding<TNode> | null;
  hasOwnBinding(name: string): boolean;

  generateUid(name?: string): string;
  generateUidIdentifier(name?: string): Identifier;
}
```

| Member | Behavior |
| --- | --- |
| `kind` | Coarse lexical scope kind. |
| `node` | AST node that created this scope. |
| `parent` | Enclosing parent scope, or `null` at the root. |
| `root` | Top-level program scope. |
| `bindings` | Value-space bindings declared directly in this scope (lazily built). |
| `getBinding(name)` / `hasBinding(name)` | Look up a value-space binding by walking up the lexical scope chain. |
| `getOwnBinding(name)` / `hasOwnBinding(name)` | Look up a value-space binding declared directly in this scope. |
| `generateUid(name?)` | Generate an identifier name that avoids collisions with identifiers in the snapshot and earlier `generateUid` calls (does not mutate the AST). |
| `generateUidIdentifier(name?)` | Generate an ESTree `Identifier` node using `generateUid(name)` (does not mutate the AST). |

```js
import { parseSync } from "@swc-next/core";

const { program, semantic } = parseSync(
  "const _tmp = 1; function run(x) { return x + _tmp; }",
  { semantic: true },
);

const fnScope = semantic.scopeOf(program.body[1]);
fnScope.kind; // "function"
fnScope.hasOwnBinding("x"); // true
fnScope.hasOwnBinding("_tmp"); // false (declared in parent scope)
fnScope.hasBinding("_tmp"); // true (found via scope chain)

fnScope.generateUid("tmp"); // "_tmp2" (`_tmp` is already used)
fnScope.generateUid("tmp"); // "_tmp3"
```

## Binding

Represents a declared binding in a scope:

```ts
type BindingKind =
  | "var"
  | "let"
  | "const"
  | "param"
  | "catch"
  | "function"
  | "class"
  | "import"
  | "enum"
  | "namespace"
  | "type";

interface Binding<TNode = Node> {
  readonly name: string;
  readonly kind: BindingKind;
  readonly node: TNode | undefined;
  readonly declarations: readonly TNode[];
  readonly scope: Scope<TNode>;
  readonly references: readonly Reference<TNode>[];
  readonly isReferenced: boolean;
  readonly isConstant: boolean;
  readonly isValue: boolean;
  readonly isType: boolean;
  readonly isNamespace: boolean;
}
```

| Field | Meaning |
| --- | --- |
| `name` | Immutable original identifier spelling captured at snapshot time. |
| `kind` | Coarse declaration kind. |
| `node` | Primary declaration `Identifier` AST node. |
| `declarations` | All declaration AST nodes contributing to this binding in source order (such as TypeScript overloads or merged declarations). |
| `scope` | Scope owning the primary declaration. |
| `references` | All resolved references targeting this binding in source order. |
| `isReferenced` | `true` when `references.length > 0`. |
| `isConstant` | `true` when the binding has no write references and at most one runtime value declaration. |
| `isValue` | `true` when visible in value space (including ambient declarations such as `declare const`). |
| `isType` | `true` when visible in TypeScript type space. |
| `isNamespace` | `true` when visible in TypeScript namespace space. |

```js
import { parseSync } from "@swc-next/core";

const { semantic } = parseSync(
  "type Id = number; let count: Id = 0; count += 1; const unused = 42;",
  { lang: "ts", semantic: true },
);

const count = semantic.rootScope.getOwnBinding("count");
count.kind; // "let"
count.isReferenced; // true
count.isConstant; // false (reassigned by `count += 1`)
count.isValue; // true

const unused = semantic.rootScope.getOwnBinding("unused");
unused.isReferenced; // false
unused.isConstant; // true

const idType = semantic.bindings.find((b) => b.name === "Id");
idType.kind; // "type"
idType.isValue; // false
idType.isType; // true
```

## BindingDeclaration

Represents per-declaration metadata for a single declaration site (returned by `semantic.declarationOf(node)` or `ctx.declarationOf(node)`). Useful when a binding has merged TypeScript declarations or overloads whose individual declarations differ in `kind`, space visibility, or ambient status:

```ts
interface BindingDeclaration<TNode = Node> {
  readonly node: TNode;
  readonly kind: BindingKind;
  readonly isValue: boolean;
  readonly isType: boolean;
  readonly isNamespace: boolean;
  readonly isAmbient: boolean;
}
```

| Field | Meaning |
| --- | --- |
| `node` | Declaration AST node (identical to the corresponding entry in `binding.declarations`). |
| `kind` | Coarse declaration kind of this specific declaration site. |
| `isValue` | `true` when this declaration is visible in value space (including ambient declarations such as `declare const`). |
| `isType` | `true` when this declaration is visible in TypeScript type space. |
| `isNamespace` | `true` when this declaration is visible in TypeScript namespace space. |
| `isAmbient` | `true` when this declaration is ambient or declaration-only in the semantic model: declarations inside `declare` / `.d.ts` contexts and bodyless TypeScript function overload signatures (`TSDeclareFunction`, even without an explicit `declare` keyword). |

```js
import { parseSync } from "@swc-next/core";

const { semantic } = parseSync(
  "function format(x: string): void; function format(x: unknown) {}",
  { lang: "ts", semantic: true },
);

const binding = semantic.rootScope.getOwnBinding("format");
binding.declarations.map((node) => {
  const decl = semantic.declarationOf(node);
  return { kind: decl.kind, isValue: decl.isValue, isAmbient: decl.isAmbient };
});
// [
//   { kind: "function", isValue: true, isAmbient: true  },
//   { kind: "function", isValue: true, isAmbient: false },
// ]
```

## Reference

Represents a single identifier reference site:

```ts
type ReferenceSpace = "value" | "type" | "namespace" | "any";

interface Reference<TNode = Node> {
  readonly node: TNode | undefined;
  readonly scope: Scope<TNode>;
  readonly binding: Binding<TNode> | null;
  readonly declarations: readonly TNode[];
  readonly isRead: boolean;
  readonly isWrite: boolean;
  readonly isType: boolean;
  readonly space: ReferenceSpace;
}
```

| Field | Meaning |
| --- | --- |
| `node` | Referencing `Identifier` / `JSXIdentifier` AST node. |
| `scope` | Enclosing lexical scope of the reference. |
| `binding` | Resolved `Binding`, or `null` when unresolved (such as a global reference). |
| `declarations` | Declaration AST nodes of `binding` targeted by this reference in source order (empty when unresolved). Disambiguates merged TypeScript declarations by the reference's target space. |
| `isRead` | `true` when evaluating this reference reads the binding. |
| `isWrite` | `true` when evaluating this reference writes to the binding. |
| `isType` | `true` when this reference is type-only (erased with TypeScript types, such as `: T`, `typeof x`, or `export type { x }`). |
| `space` | Target declaration space accessed by this reference (`"value"`, `"type"`, `"namespace"`, or `"any"`), orthogonal to `isType` and `isRead`/`isWrite`. |

```js
import { parseSync } from "@swc-next/core";

const { semantic } = parseSync("let total = 0; total += step;", {
  semantic: true,
});

semantic.references.map((ref) => ({
  name: ref.node?.name,
  resolved: ref.binding !== null,
  read: ref.isRead,
  write: ref.isWrite,
}));
// [
//   { name: "total", resolved: true,  read: true, write: true  },
//   { name: "step",  resolved: false, read: true, write: false },
// ]
```
