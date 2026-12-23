import { decodeJsOutput } from "@swc-next/protocol/output";
import type {
  Diagnostic,
  DiagnosticError,
  SourceMap,
} from "@swc-next/protocol/output";
import {
  decodeWithSemantic,
  encodeParseApiOptions,
} from "@swc-next/protocol/parser";
import { SymbolFlags } from "@swc-next/protocol/semantic";
import type { SemanticView } from "@swc-next/protocol/semantic";
import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import init, { parseSync, transformSync } from "../wasm/playground.browser.mjs";
import type {
  CompileRequest,
  CompileResponse,
  Options,
  SemanticBinding,
  SemanticDeclaration,
  SemanticReference,
  SemanticScope,
  SemanticSnapshot,
  SourceRange,
} from "./types";

function rangeOf(node: unknown): SourceRange | undefined {
  if (typeof node !== "object" || node === null) return undefined;
  const record = node as { start?: unknown; end?: unknown };
  if (typeof record.start === "number" && typeof record.end === "number") {
    return { start: record.start, end: record.end };
  }
  return undefined;
}

function typeOf(node: unknown): string | undefined {
  if (typeof node !== "object" || node === null) return undefined;
  const record = node as { type?: unknown };
  return typeof record.type === "string" ? record.type : undefined;
}

function serializeSemantic(semantic: SemanticView): SemanticSnapshot {
  const raw = semantic.raw;
  const start = raw.hideEmptyGlobal ? 1 : 0;
  const scopeCount = raw.scopeCount - start;
  const mapScopeId = (rawId: number) => {
    if (rawId < 0) return -1;
    const mapped = rawId - start;
    return mapped >= 0 && mapped < scopeCount ? mapped : 0;
  };

  const scopeViews = semantic.scopes;
  const scopes: SemanticScope[] = new Array(scopeCount);
  for (let i = 0; i < scopeCount; i++) {
    const rawId = start + i;
    const view = scopeViews[i];
    const parentRaw = raw.scopeParent(rawId);
    const parentId = parentRaw === -1 ? null : mapScopeId(parentRaw);
    const node = view.node;
    scopes[i] = {
      id: i,
      kind: view.kind,
      parentId,
      childrenIds: [],
      bindingIds: [],
      nodeType: typeOf(node),
      range: rangeOf(node),
      strict: raw.isStrictScope(rawId),
      argumentsBarrier: raw.isArgumentsBarrier(rawId),
    };
  }
  for (let i = 0; i < scopeCount; i++) {
    const parentId = scopes[i].parentId;
    if (parentId !== null && parentId >= 0 && parentId < scopeCount) {
      scopes[parentId].childrenIds.push(i);
    }
  }

  const bindingViews = semantic.bindings;
  const bindings: SemanticBinding[] = new Array(raw.symbolCount);
  for (let i = 0; i < raw.symbolCount; i++) {
    const view = bindingViews[i];
    const scopeId = mapScopeId(raw.symbolScope(i));
    const flags = raw.symbolFlagsOf(i);
    const declIds = raw.symbolAllDeclarations(i);
    const declarations: SemanticDeclaration[] = [];
    for (let j = 0; j < declIds.length; j++) {
      const declId = declIds[j];
      const node = semantic.nodesById[raw.declNode(declId)];
      const range = rangeOf(node);
      if (range) {
        declarations.push({
          range,
          scopeId: mapScopeId(raw.declScope(declId)),
        });
      }
    }
    const useCount = raw.symbolUseCount(i);
    const referenceIds: number[] = new Array(useCount);
    for (let j = 0; j < useCount; j++) {
      referenceIds[j] = raw.symbolUseAt(i, j);
    }
    bindings[i] = {
      id: i,
      name: view.name,
      kind: view.kind,
      scopeId,
      range: rangeOf(view.node) ?? declarations[0]?.range,
      declarations,
      referenceIds,
      isReferenced: view.isReferenced,
      isConstant: view.isConstant,
      isValue: view.isValue,
      isType: view.isType,
      isExported: (flags & SymbolFlags.EXPORTED) !== 0,
      isAmbient: (flags & SymbolFlags.AMBIENT) !== 0,
      isRedeclared: raw.isRedeclared(i),
    };
    if (scopeId >= 0 && scopeId < scopeCount) {
      scopes[scopeId].bindingIds.push(i);
    }
  }

  const references: SemanticReference[] = new Array(raw.referenceCount);
  for (let i = 0; i < raw.referenceCount; i++) {
    const nodeId = raw.refNode(i);
    const node = semantic.nodesById[nodeId];
    const symId = raw.refSymbol(i);
    references[i] = {
      id: i,
      name:
        semantic.nodeNames[nodeId] ??
        (typeof node === "object" && node !== null && "name" in node
          ? String((node as { name: unknown }).name)
          : ""),
      scopeId: mapScopeId(raw.refScope(i)),
      bindingId: symId === -1 ? null : symId,
      range: rangeOf(node),
      isRead: raw.isRefRead(i),
      isWrite: raw.isRefWrite(i),
      isType: raw.isTypeRef(i),
    };
  }

  return {
    rootScopeId: mapScopeId(raw.rootScopeId),
    scopes,
    bindings,
    references,
  };
}

const ready = init();
// Attach a rejection handler immediately; each request still receives the error.
void ready.catch(() => {});

function toApiOptions(options: Options) {
  const lang = options.parser.lang;
  const filename = lang === "dts" ? "input.d.ts" : `input.${lang}`;
  const isTs = ["ts", "tsx", "dts"].includes(lang);
  const isJsx = ["jsx", "tsx"].includes(lang);
  const { target, module, typescript, jsx, decorators, assumptions } =
    options.transformer;
  const activeAssumptions = Object.fromEntries(
    Object.entries(assumptions).filter(([, value]) => value),
  );
  return {
    filename,
    comments: options.generator.comments ? "all" : "none",
    parser: {
      lang,
      sourceType: options.parser.sourceType,
      preserveParens: options.parser.preserveParens,
      semanticErrors: options.parser.semanticErrors,
    },
    transformer: {
      target,
      module: { type: module },
      typescript: isTs
        ? typescript.enabled
          ? { verbatimModuleSyntax: typescript.verbatimModuleSyntax }
          : false
        : false,
      jsx: isJsx
        ? jsx.enabled
          ? {
              runtime: jsx.runtime,
              development: jsx.development,
              sourceSelf: jsx.development && jsx.sourceSelf,
            }
          : false
        : false,
      decorators: decorators.enabled
        ? {
            version: decorators.version,
            metadata:
              decorators.version === "legacy" ? decorators.metadata : false,
          }
        : false,
      ...(Object.keys(activeAssumptions).length > 0
        ? { assumptions: activeAssumptions }
        : {}),
    },
    generator: {
      minify: options.generator.minify,
      asciiOnly: options.generator.asciiOnly,
      inlineScript: options.generator.inlineScript,
    },
  };
}

self.onmessage = async ({ data }: MessageEvent<CompileRequest>) => {
  let response: CompileResponse;
  try {
    await ready;
    const start = performance.now();
    const sourceBytes = encodeSource(data.source);
    const apiOptions = toApiOptions(data.options);
    let code = "";
    let map: SourceMap | undefined;
    let diagnostics: Diagnostic[] = [];
    try {
      const transformed = decodeJsOutput(
        transformSync(
          sourceBytes,
          data.source.length,
          encodeTransformApiOptions({
            ...apiOptions,
            sourceMap: data.sourceMap,
          }),
        ),
        data.source,
        apiOptions.filename,
      );
      code = transformed.code;
      map = transformed.map;
    } catch (error) {
      if (
        error instanceof SyntaxError &&
        Array.isArray((error as DiagnosticError).diagnostics)
      ) {
        diagnostics = (error as DiagnosticError).diagnostics;
      } else {
        throw error;
      }
    }
    const parsed = decodeWithSemantic(
      parseSync(
        sourceBytes,
        data.source.length,
        encodeParseApiOptions({ ...apiOptions.parser, semantic: true }),
      ),
      data.source,
      true,
    );
    const program = parsed.program;
    const semantic = serializeSemantic(parsed.semantic);
    // Materialize the decoder's lazy getters before crossing the Worker boundary.
    response = {
      id: data.id,
      code,
      map,
      ast: structuredClone(program),
      semantic,
      diagnostics,
      duration: performance.now() - start,
    };
  } catch (error) {
    response = {
      id: data.id,
      error: error instanceof Error ? error.message : String(error),
    };
  }
  self.postMessage(response);
};
