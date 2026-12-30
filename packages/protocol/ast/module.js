// Internal SWC Next transport; this API and format do not follow semver.

const EMPTY = Object.freeze([]);

/**
 * Build a syntactic `ModuleRecord` indexing the module-related AST nodes of a
 * decoded ESTree `Program`.
 */
export function buildModuleRecord(program, rawDynamicImports, rawImportMetas) {
  let imports;
  let exports;
  const body = program.body;

  for (let i = 0; i < body.length; i++) {
    const stmt = body[i];
    switch (stmt.type) {
      case "ImportDeclaration":
        if (imports === undefined) imports = [stmt];
        else imports.push(stmt);
        break;
      case "ExportNamedDeclaration":
      case "ExportDefaultDeclaration":
      case "ExportAllDeclaration":
        if (exports === undefined) exports = [stmt];
        else exports.push(stmt);
        break;
    }
  }

  const finalImports = imports ?? EMPTY;
  const finalExports = exports ?? EMPTY;
  const dynamicImports =
    rawDynamicImports === undefined || rawDynamicImports.length === 0
      ? EMPTY
      : rawDynamicImports;
  const importMetas =
    rawImportMetas === undefined || rawImportMetas.length === 0
      ? EMPTY
      : rawImportMetas;

  return {
    hasModuleSyntax:
      finalImports.length > 0 || finalExports.length > 0 || importMetas.length > 0,
    imports: finalImports,
    exports: finalExports,
    dynamicImports,
    importMetas,
  };
}
