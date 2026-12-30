import type { Identifier, Node } from "./index.js";

export type ScopeKind =
  | "global"
  | "module"
  | "function"
  | "block"
  | "class"
  | "staticBlock"
  | "with"
  | "tsModule";

export type BindingKind =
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

/**
 * Target declaration space accessed by an identifier reference:
 * - `"value"`: value expressions, `typeof x` queries, and ambient value positions
 * - `"type"`: type positions (e.g. `: T`)
 * - `"namespace"`: qualified name prefixes (e.g. `N.T`) and `import A = N.M`
 * - `"any"`: space-agnostic references (e.g. `export { X }`, `export type { X }`)
 */
export type ReferenceSpace = "value" | "type" | "namespace" | "any";

/** Per-declaration metadata for a single declaration site of a binding. */
export interface BindingDeclaration<TNode = Node> {
  /** Declaration AST node (same object as the corresponding entry in `Binding.declarations`). */
  readonly node: TNode;
  /** Coarse declaration kind of this specific declaration site. */
  readonly kind: BindingKind;
  /** Whether this declaration is visible in value space (including ambient declarations such as `declare const`). */
  readonly isValue: boolean;
  /** Whether this declaration is visible in TypeScript type space. */
  readonly isType: boolean;
  /** Whether this declaration is visible in TypeScript namespace space. */
  readonly isNamespace: boolean;
  /**
   * Whether this declaration is ambient (`declare` or `.d.ts`) or a bodyless
   * TypeScript function overload signature (e.g. `function f(x: string): void;`).
   *
   * `false` for regular declarations, including non-ambient `type` and `interface` declarations.
   */
  readonly isAmbient: boolean;
}

/** A single identifier reference site in the semantic model. */
export interface Reference<TNode = Node> {
  /** Referencing `Identifier` / `JSXIdentifier` AST node. */
  readonly node: TNode | undefined;
  /** Enclosing lexical scope of this reference. */
  readonly scope: Scope<TNode>;
  /** Resolved binding, or `null` when unresolved (e.g. a global reference). */
  readonly binding: Binding<TNode> | null;
  /** Declaration AST nodes of `binding` targeted by this reference in source order (empty when unresolved). */
  readonly declarations: readonly TNode[];
  /** Whether evaluating this reference reads the binding. */
  readonly isRead: boolean;
  /** Whether evaluating this reference writes to the binding. */
  readonly isWrite: boolean;
  /** Whether this reference is type-only (erased with TypeScript types, e.g. `: T`, `typeof x`, `export type { x }`). */
  readonly isType: boolean;
  /** Target declaration space accessed by this reference, independent of `isType` and `isRead`/`isWrite`. */
  readonly space: ReferenceSpace;
}

/** A declared binding in the semantic model. */
export interface Binding<TNode = Node> {
  /** Immutable original binding name captured at snapshot time. */
  readonly name: string;
  /** Coarse declaration kind of this binding. */
  readonly kind: BindingKind;
  /** Primary declaration AST node (typically an `Identifier`, or `TSEnumMember` for enum members). */
  readonly node: TNode | undefined;
  /** All declaration AST nodes contributing to this binding in source order (e.g. TS overloads or merged declarations). */
  readonly declarations: readonly TNode[];
  /** Scope owning this binding's primary declaration. */
  readonly scope: Scope<TNode>;
  /** All resolved references targeting this binding in source order. */
  readonly references: readonly Reference<TNode>[];
  /** Whether this binding has at least one resolved reference. */
  readonly isReferenced: boolean;
  /** Whether this binding has no write references and at most one runtime value declaration. */
  readonly isConstant: boolean;
  /** Whether this binding is visible in value space (including ambient declarations; check `declarationOf(node)?.isAmbient` to exclude them). */
  readonly isValue: boolean;
  /** Whether this binding is visible in TypeScript type space. */
  readonly isType: boolean;
  /** Whether this binding is visible in TypeScript namespace space. */
  readonly isNamespace: boolean;
}

/**
 * A lexical scope in the semantic model.
 *
 * Scope lookups (`bindings`, `getBinding`, `getOwnBinding`) walk only lexical
 * declarations and parent scopes in value space. They do not project members
 * across merged TypeScript `enum` or `namespace` blocks; use
 * `Semantic.bindingOf` or `Semantic.referenceOf` for fully resolved references.
 */
export interface Scope<TNode = Node> {
  /** Coarse lexical scope kind. */
  readonly kind: ScopeKind;
  /** AST node that created this scope. */
  readonly node: TNode | undefined;
  /** Enclosing parent scope, or `null` at the root. */
  readonly parent: Scope<TNode> | null;
  /** Top-level program scope. */
  readonly root: Scope<TNode>;
  /** Value-space bindings declared directly in this lexical scope (lazily built). */
  readonly bindings: ReadonlyMap<string, Binding<TNode>>;

  /** Look up a value-space binding by walking up the lexical scope chain. */
  getBinding(name: string): Binding<TNode> | null;
  /** Whether a value-space binding named `name` is visible along the lexical scope chain. */
  hasBinding(name: string): boolean;
  /** Look up a value-space binding declared directly in this lexical scope. */
  getOwnBinding(name: string): Binding<TNode> | null;
  /** Whether this lexical scope directly declares a value-space binding named `name`. */
  hasOwnBinding(name: string): boolean;

  /** Generate a file-wide collision-free identifier name (does not mutate AST). */
  generateUid(name?: string): string;
  /** Generate an ESTree `Identifier` node with a unique name (does not mutate AST). */
  generateUidIdentifier(name?: string): Identifier;
}

/** Read-only semantic snapshot attached to a parsed AST. */
export interface Semantic<TNode = Node> {
  /** Top-level program scope. */
  readonly rootScope: Scope<TNode>;
  /** Parent AST node containing `node`, or `null` for the root program or unrelated nodes. */
  parentOf(node: TNode): TNode | null;
  /** Scope created directly by `node`, or `null` if `node` does not create a scope. */
  scopeOf(node: TNode): Scope<TNode> | null;
  /** Reference record for an identifier reference node, or `null` otherwise. */
  referenceOf(node: TNode): Reference<TNode> | null;
  /** Binding declared or referenced by `node`, or `null` if unresolved or unrelated. */
  bindingOf(node: TNode): Binding<TNode> | null;
  /** Per-declaration metadata for a declaration AST node, or `null` for non-declarations or unrelated nodes. */
  declarationOf(node: TNode): BindingDeclaration<TNode> | null;
  /** All lexical scopes in the file (lazily materialized). */
  readonly scopes: readonly Scope<TNode>[];
  /** All declared bindings in the file (lazily materialized). */
  readonly bindings: readonly Binding<TNode>[];
  /** All identifier references in the file (lazily materialized). */
  readonly references: readonly Reference<TNode>[];
}
