import type {
  ExportAllDeclaration,
  ExportNamedDeclaration,
  ImportDeclaration,
  ImportDefaultSpecifier,
  ImportExpression,
  JsPlugin,
  ModuleExportName,
  StringLiteral,
} from "@swc-next/core";
import { renderTemplate } from "./template.js";

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L37>
 */
export type Transform = string | readonly (readonly [string, string])[];

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L22>
 */
export interface PackageConfig {
  transform: Transform;
  preventFullImport?: boolean;
  handleDefaultImport?: boolean;
  handleNamespaceImport?: boolean;
  skipDefaultConversion?: boolean;
  style?: string;
}

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L16>
 */
export type Config = Record<string, PackageConfig>;

interface CompiledMemberRule {
  regex: RegExp;
  template: string;
}

interface CompiledPackageRule {
  regex: RegExp;
  config: PackageConfig;
  memberRules?: CompiledMemberRule[];
}

function compileAnchoredRegex(pattern: string, allowWildcard = false): RegExp {
  if (allowWildcard && pattern === "*") {
    return /^.*$/;
  }
  const anchored =
    !pattern.startsWith("^") && !pattern.endsWith("$")
      ? `^${pattern}$`
      : pattern;
  return new RegExp(anchored);
}

function getExportName(name: ModuleExportName): string {
  return name.type === "Identifier" ? name.name : name.value;
}

function createStringLiteral(
  value: string,
  start = 0,
  end = 0,
): StringLiteral {
  return {
    type: "Literal",
    value,
    raw: JSON.stringify(value),
    start,
    end,
  };
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L65>
class Rewriter {
  readonly key: string;
  readonly rule: CompiledPackageRule;
  readonly group: readonly string[];

  constructor(key: string, rule: CompiledPackageRule, group: readonly string[]) {
    this.key = key;
    this.rule = rule;
    this.group = group;
  }

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L85>
  newPath(nameStr?: string): string {
    const { transform } = this.rule.config;
    if (typeof transform === "string") {
      return renderTemplate(transform, {
        matches: this.group,
        member: nameStr,
      });
    }

    const memberRules = this.rule.memberRules!;
    if (nameStr !== undefined) {
      for (let i = 0; i < memberRules.length; i++) {
        const entry = memberRules[i];
        const match = entry.regex.exec(nameStr);
        if (match !== null) {
          const memberMatches = Array.from(match, (item) => item ?? "");
          return renderTemplate(entry.template, {
            matches: this.group,
            member: nameStr,
            memberMatches,
          });
        }
      }
    }

    throw new Error(
      `missing transform for import '${nameStr ?? ""}' of package '${this.key}'`,
    );
  }

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L247>
  rewriteImport(oldDecl: ImportDeclaration): ImportDeclaration[] {
    if (oldDecl.importKind === "type" || oldDecl.attributes.length > 0) {
      return [oldDecl];
    }

    if (oldDecl.specifiers.length === 0) {
      const nextPath = this.newPath(undefined);
      return [
        {
          ...oldDecl,
          source: createStringLiteral(
            nextPath,
            oldDecl.source.start,
            oldDecl.source.end,
          ),
        },
      ];
    }

    const { config } = this.rule;
    const out: ImportDeclaration[] = [];

    for (const spec of oldDecl.specifiers) {
      if (spec.type === "ImportSpecifier") {
        if (spec.importKind === "type") {
          out.push({ ...oldDecl, specifiers: [spec] });
          continue;
        }
        const nameStr = getExportName(spec.imported);
        const nextPath = this.newPath(nameStr);
        const specifier = config.skipDefaultConversion
          ? spec
          : ({
              type: "ImportDefaultSpecifier",
              local: spec.local,
              start: spec.start,
              end: spec.end,
            } satisfies ImportDefaultSpecifier);

        out.push({
          type: "ImportDeclaration",
          specifiers: [specifier],
          source: createStringLiteral(nextPath),
          attributes: [],
          phase: null,
          start: oldDecl.start,
          end: oldDecl.end,
        });

        if (config.style !== undefined) {
          const stylePath = this.newPath(`${nameStr}/${config.style}`);
          out.push({
            type: "ImportDeclaration",
            specifiers: [],
            source: createStringLiteral(stylePath),
            attributes: [],
            phase: null,
            start: oldDecl.start,
            end: oldDecl.end,
          });
        }
      } else if (
        spec.type === "ImportNamespaceSpecifier" &&
        config.handleNamespaceImport
      ) {
        const nextPath = this.newPath(spec.local.name);
        out.push({
          type: "ImportDeclaration",
          specifiers: [spec],
          source: createStringLiteral(nextPath),
          attributes: [],
          phase: null,
          start: oldDecl.start,
          end: oldDecl.end,
        });
      } else if (
        spec.type === "ImportDefaultSpecifier" &&
        config.handleDefaultImport
      ) {
        const nextPath = this.newPath(spec.local.name);
        out.push({
          type: "ImportDeclaration",
          specifiers: [spec],
          source: createStringLiteral(nextPath),
          attributes: [],
          phase: null,
          start: oldDecl.start,
          end: oldDecl.end,
        });
      } else if (config.preventFullImport) {
        throw new Error(
          `import from '${this.key}' causes the entire module to be imported`,
        );
      } else {
        return [oldDecl];
      }
    }

    return out;
  }

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L171>
  rewriteExport(oldDecl: ExportNamedDeclaration): ExportNamedDeclaration[] {
    if (oldDecl.exportKind === "type" || oldDecl.attributes.length > 0) {
      return [oldDecl];
    }

    const { config } = this.rule;
    const out: ExportNamedDeclaration[] = [];

    for (const spec of oldDecl.specifiers) {
      if (spec.exportKind === "type") {
        out.push({ ...oldDecl, specifiers: [spec] });
        continue;
      }
      const nameStr = getExportName(spec.exported);
      const nextPath = this.newPath(nameStr);
      const specifier = config.skipDefaultConversion
        ? spec
        : {
            type: "ExportSpecifier" as const,
            local: {
              type: "Identifier" as const,
              name: "default",
              start: 0,
              end: 0,
            },
            exported: spec.exported,
            start: spec.start,
            end: spec.end,
          };

      out.push({
        type: "ExportNamedDeclaration",
        declaration: null,
        specifiers: [specifier],
        source: createStringLiteral(nextPath),
        attributes: [],
        start: oldDecl.start,
        end: oldDecl.end,
      });
    }

    return out;
  }

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L469>
  rewriteExportAll(oldDecl: ExportAllDeclaration): ExportAllDeclaration {
    if (oldDecl.exportKind === "type" || oldDecl.attributes.length > 0) {
      return oldDecl;
    }

    if (oldDecl.exported !== null) {
      if (this.rule.config.handleNamespaceImport) {
        const nextPath = this.newPath(getExportName(oldDecl.exported));
        return {
          ...oldDecl,
          source: createStringLiteral(
            nextPath,
            oldDecl.source.start,
            oldDecl.source.end,
          ),
        };
      }
      if (this.rule.config.preventFullImport) {
        throw new Error(
          `export from '${this.key}' causes the entire module to be imported`,
        );
      }
      return oldDecl;
    }

    const nextPath = this.newPath(undefined);
    return {
      ...oldDecl,
      source: createStringLiteral(
        nextPath,
        oldDecl.source.start,
        oldDecl.source.end,
      ),
    };
  }
}

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L496>
 * WASM plugin entry: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/src/lib.rs#L8>
 */
export function transformImports(config: Config): JsPlugin {
  const packages: CompiledPackageRule[] = Object.entries(config).map(
    ([pattern, pkgConfig]) => ({
      regex: compileAnchoredRegex(pattern),
      config: pkgConfig,
      memberRules: Array.isArray(pkgConfig.transform)
        ? pkgConfig.transform.map(([memberPattern, template]) => ({
            regex: compileAnchoredRegex(memberPattern, true),
            template,
          }))
        : undefined,
    }),
  );

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L344>
  const shouldRewrite = (name: string): Rewriter | null => {
    for (let i = 0; i < packages.length; i++) {
      const rule = packages[i];
      const match = rule.regex.exec(name);
      if (match !== null) {
        const group = Array.from(match, (item) => item ?? "");
        return new Rewriter(name, rule, group);
      }
    }
    return null;
  };

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L364>
  const handleDynamicImport = (node: ImportExpression): string | null => {
    const { source } = node;
    let specifier: string | undefined;
    if (source.type === "Literal" && typeof source.value === "string") {
      specifier = source.value;
    } else if (
      source.type === "TemplateLiteral" &&
      source.expressions.length === 0 &&
      source.quasis.length === 1 &&
      source.quasis[0].value.cooked !== null
    ) {
      specifier = source.quasis[0].value.cooked;
    }
    if (specifier === undefined) return null;

    const rewriter = shouldRewrite(specifier);
    return rewriter ? rewriter.newPath(undefined) : null;
  };

  return {
    name: "@swc-next/plugin-transform-imports",
    stage: "afterParse",
    visitor: {
      // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L397>
      ImportExpression(node) {
        const newModule = handleDynamicImport(node);
        if (newModule !== null) {
          node.source = createStringLiteral(
            newModule,
            node.source.start,
            node.source.end,
          );
        }
      },

      // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L407>
      Program(program) {
        const newItems: typeof program.body = [];
        let changed = false;

        for (const item of program.body) {
          if (item.type === "ImportDeclaration") {
            const rewriter = shouldRewrite(item.source.value);
            if (rewriter !== null) {
              newItems.push(...rewriter.rewriteImport(item));
              changed = true;
              continue;
            }
          } else if (
            item.type === "ExportNamedDeclaration" &&
            item.source !== null
          ) {
            const rewriter = shouldRewrite(item.source.value);
            if (rewriter !== null) {
              newItems.push(...rewriter.rewriteExport(item));
              changed = true;
              continue;
            }
          } else if (item.type === "ExportAllDeclaration") {
            const rewriter = shouldRewrite(item.source.value);
            if (rewriter !== null) {
              newItems.push(rewriter.rewriteExportAll(item));
              changed = true;
              continue;
            }
          }
          newItems.push(item);
        }

        if (changed) {
          program.body = newItems;
        }
      },
    },
  };
}

export default transformImports;
