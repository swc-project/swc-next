import type {
  ExportAllDeclaration,
  ExportDefaultDeclaration,
  ExportNamedDeclaration,
  ImportDeclaration,
  ImportExpression,
  MetaProperty,
} from "./index.js";

/** Union of static ECMAScript export declaration AST nodes. */
export type ExportDeclaration =
  | ExportNamedDeclaration
  | ExportDefaultDeclaration
  | ExportAllDeclaration;

/** Syntactic ECMAScript module AST index for a parsed file. */
export interface ModuleRecord {
  /**
   * Whether the file contains explicit ESM syntax (`import` / `export`
   * declarations or `import.meta`). Dynamic `import()` alone does not set this
   * to `true`.
   */
  readonly hasModuleSyntax: boolean;
  /** Top-level static `import` declaration nodes in source order. */
  readonly imports: readonly ImportDeclaration[];
  /** Top-level static `export` and re-export declaration nodes in source order. */
  readonly exports: readonly ExportDeclaration[];
  /** Dynamic `import(...)` expression nodes anywhere in the file, in source order. */
  readonly dynamicImports: readonly ImportExpression[];
  /** `import.meta` meta-property nodes anywhere in the file, in source order. */
  readonly importMetas: readonly MetaProperty[];
}
