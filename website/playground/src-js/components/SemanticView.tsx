import { ChevronRight, Globe, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useAtomValue, useSetAtom } from "jotai";
import type { BindingKind, ScopeKind } from "@swc-next/types/semantic";
import {
  compilingAtom,
  cursorAtom,
  highlightsAtom,
  resultAtom,
  selectionAtom,
  sourceAtom,
} from "../state";
import type {
  EditorHighlight,
  SemanticBinding,
  SemanticReference,
  SemanticScope,
  SemanticSnapshot,
  SourceRange,
} from "../types";

type InspectedTarget =
  | { type: "binding"; id: number }
  | { type: "unresolved"; name: string };

type HoverOverride =
  | InspectedTarget
  | { type: "scope"; id: number }
  | { type: "reference"; id: number };

const BINDING_KIND_LABEL: Record<BindingKind, string> = {
  var: "var",
  let: "let",
  const: "const",
  param: "param",
  catch: "catch",
  function: "fn",
  class: "class",
  import: "import",
  enum: "enum",
  namespace: "ns",
  type: "type",
};

const BINDING_KIND_STYLE: Record<BindingKind, string> = {
  const: "bg-ring/12 text-ring",
  let: "bg-ring/12 text-ring",
  var: "bg-accent/15 text-accent",
  param: "bg-hover text-foreground",
  catch: "bg-hover text-foreground",
  function: "bg-success/15 text-success",
  class: "bg-ast-number/15 text-ast-number",
  import: "bg-success/15 text-success",
  enum: "bg-ast-number/15 text-ast-number",
  namespace: "bg-ast-type/15 text-ast-type",
  type: "bg-ast-type/15 text-ast-type",
};

const SCOPE_KIND_STYLE: Record<ScopeKind, string> = {
  global: "bg-hover text-muted",
  module: "bg-ring/12 text-ring",
  function: "bg-success/14 text-success",
  block: "bg-hover text-foreground",
  class: "bg-ast-number/15 text-ast-number",
  staticBlock: "bg-ast-number/15 text-ast-number",
  with: "bg-error/15 text-error",
  tsModule: "bg-ast-type/15 text-ast-type",
};

function buildLineStarts(source: string): number[] {
  const starts = [0];
  for (let i = 0; i < source.length; i++) {
    if (source.charCodeAt(i) === 10) starts.push(i + 1);
  }
  return starts;
}

function lineIndexOf(lineStarts: number[], offset: number): number {
  let lo = 0;
  let hi = lineStarts.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    if (lineStarts[mid] <= offset) lo = mid + 1;
    else hi = mid - 1;
  }
  return Math.max(0, hi);
}

function formatLoc(lineStarts: number[], offset: number): string {
  const line = lineIndexOf(lineStarts, offset);
  return `L${line + 1}:${offset - lineStarts[line] + 1}`;
}

function lineSnippet(
  source: string,
  lineStarts: number[],
  offset: number,
): string {
  const line = lineIndexOf(lineStarts, offset);
  const start = lineStarts[line];
  const nextStart =
    line + 1 < lineStarts.length ? lineStarts[line + 1] - 1 : source.length;
  return source.slice(start, Math.max(start, nextStart)).trim();
}

function contains(range: SourceRange | undefined, offset: number): boolean {
  return Boolean(range && range.start <= offset && offset <= range.end);
}

function referenceKind(ref: SemanticReference): {
  label: string;
  hl: EditorHighlight["kind"];
  badge: string;
} {
  if (ref.isType) {
    return {
      label: "type",
      hl: "type",
      badge: "bg-ast-type/15 text-ast-type",
    };
  }
  if (ref.isWrite && ref.isRead) {
    return {
      label: "r+w",
      hl: "write",
      badge: "bg-error/15 text-error",
    };
  }
  if (ref.isWrite) {
    return {
      label: "write",
      hl: "write",
      badge: "bg-error/15 text-error",
    };
  }
  return {
    label: "read",
    hl: "read",
    badge: "bg-success/15 text-success",
  };
}

function scopeChainOf(
  semantic: SemanticSnapshot,
  scopeId: number,
): SemanticScope[] {
  const chain: SemanticScope[] = [];
  let current: SemanticScope | undefined = semantic.scopes[scopeId];
  const visited = new Set<number>();
  while (current && !visited.has(current.id)) {
    visited.add(current.id);
    chain.push(current);
    current =
      current.parentId !== null ? semantic.scopes[current.parentId] : undefined;
  }
  return chain.reverse();
}

function highlightsForTarget(
  semantic: SemanticSnapshot,
  target: HoverOverride | null,
): EditorHighlight[] {
  if (!target) return [];
  if (target.type === "binding") {
    const binding = semantic.bindings[target.id];
    if (!binding) return [];
    const list: EditorHighlight[] = [];
    for (const decl of binding.declarations) {
      list.push({
        range: decl.range,
        kind: "declaration",
        label: `Declaration: ${binding.kind} ${binding.name}`,
      });
    }
    for (const refId of binding.referenceIds) {
      const ref = semantic.references[refId];
      if (!ref?.range) continue;
      const info = referenceKind(ref);
      list.push({
        range: ref.range,
        kind: info.hl,
        label: `Reference (${info.label}): ${binding.name}`,
      });
    }
    return list;
  }
  if (target.type === "scope") {
    const scope = semantic.scopes[target.id];
    if (!scope?.range) return [];
    return [
      {
        range: scope.range,
        kind: "scope",
        label: `Scope #${scope.id} (${scope.kind})`,
      },
    ];
  }
  if (target.type === "unresolved") {
    const list: EditorHighlight[] = [];
    for (const ref of semantic.references) {
      if (ref.bindingId === null && ref.name === target.name && ref.range) {
        list.push({
          range: ref.range,
          kind: "unresolved",
          label: `Unresolved global: ${ref.name}`,
        });
      }
    }
    return list;
  }
  const ref = semantic.references[target.id];
  if (!ref) return [];
  const list: EditorHighlight[] = [];
  if (ref.range) {
    const info =
      ref.bindingId === null
        ? { label: "unresolved", hl: "unresolved" as const }
        : referenceKind(ref);
    list.push({
      range: ref.range,
      kind: info.hl,
      label:
        ref.bindingId === null
          ? `Unresolved global: ${ref.name}`
          : `Reference (${info.label}): ${ref.name}`,
    });
  }
  if (ref.bindingId !== null) {
    const binding = semantic.bindings[ref.bindingId];
    for (const decl of binding?.declarations ?? []) {
      list.push({
        range: decl.range,
        kind: "declaration",
        label: `Declaration: ${binding.kind} ${binding.name}`,
      });
    }
  }
  return list;
}

function summarizeRefs(
  binding: SemanticBinding,
  references: SemanticReference[],
) {
  let reads = 0;
  let writes = 0;
  let types = 0;
  for (const refId of binding.referenceIds) {
    const ref = references[refId];
    if (!ref) continue;
    if (ref.isType) {
      types++;
      continue;
    }
    if (ref.isRead || !ref.isWrite) reads++;
    if (ref.isWrite) writes++;
  }
  return { reads, writes, types, total: binding.referenceIds.length };
}

function matchBindingInSnapshot(
  prevBinding: SemanticBinding,
  prevSemantic: SemanticSnapshot,
  nextSemantic: SemanticSnapshot,
): SemanticBinding | undefined {
  const byNameAndKind = nextSemantic.bindings.filter(
    (b) => b.name === prevBinding.name && b.kind === prevBinding.kind,
  );
  if (byNameAndKind.length === 1) return byNameAndKind[0];
  if (byNameAndKind.length === 0) return undefined;

  const prevScopePath = scopeChainOf(prevSemantic, prevBinding.scopeId)
    .map((s) => s.kind)
    .join("/");
  const byScopePath = byNameAndKind.filter(
    (b) =>
      scopeChainOf(nextSemantic, b.scopeId)
        .map((s) => s.kind)
        .join("/") === prevScopePath,
  );
  if (byScopePath.length === 1) return byScopePath[0];

  const candidates = byScopePath.length > 0 ? byScopePath : byNameAndKind;
  if (prevBinding.range) {
    const byRange = candidates.filter(
      (b) =>
        b.range?.start === prevBinding.range?.start &&
        b.range?.end === prevBinding.range?.end,
    );
    if (byRange.length === 1) return byRange[0];
  }
  return undefined;
}

function targetKey(target: InspectedTarget | null): string | null {
  if (!target) return null;
  return target.type === "binding"
    ? `b:${target.id}`
    : `g:${target.name}`;
}

export default function SemanticView() {
  const semantic = useAtomValue(resultAtom)?.semantic;
  const source = useAtomValue(sourceAtom);
  const cursor = useAtomValue(cursorAtom).offset;
  const compiling = useAtomValue(compilingAtom);
  const setSelection = useSetAtom(selectionAtom);
  const setHighlights = useSetAtom(highlightsAtom);

  const [selected, setSelected] = useState<InspectedTarget | null>(null);
  const [hovered, setHovered] = useState<HoverOverride | null>(null);
  const rowRefs = useRef<Map<string, HTMLButtonElement>>(new Map());
  const prevSemanticRef = useRef<SemanticSnapshot | undefined>(semantic);

  const lineStarts = useMemo(() => buildLineStarts(source), [source]);

  // Revalidate selection when the semantic snapshot changes so reassigned IDs don't jump to another symbol
  useEffect(() => {
    const prevSemantic = prevSemanticRef.current;
    prevSemanticRef.current = semantic;
    setHovered(null);
    setSelected((prev) => {
      if (!prev || !semantic) return null;
      if (prev.type === "binding") {
        if (prevSemantic === semantic) {
          return prev.id < semantic.bindings.length ? prev : null;
        }
        const prevBinding = prevSemantic?.bindings[prev.id];
        if (!prevBinding || !prevSemantic) return null;
        const matched = matchBindingInSnapshot(
          prevBinding,
          prevSemantic,
          semantic,
        );
        return matched ? { type: "binding", id: matched.id } : null;
      }
      return semantic.references.some(
        (r) => r.bindingId === null && r.name === prev.name,
      )
        ? prev
        : null;
    });
  }, [semantic]);

  // Resolve the symbol/global under the current editor cursor
  const cursorTarget = useMemo<InspectedTarget | null>(() => {
    if (!semantic) return null;
    for (const binding of semantic.bindings) {
      for (const decl of binding.declarations) {
        if (contains(decl.range, cursor)) {
          return { type: "binding", id: binding.id };
        }
      }
    }
    for (const ref of semantic.references) {
      if (contains(ref.range, cursor)) {
        return ref.bindingId !== null
          ? { type: "binding", id: ref.bindingId }
          : { type: "unresolved", name: ref.name };
      }
    }
    return null;
  }, [semantic, cursor]);

  // Clicking a symbol/reference in the editor automatically inspects it and scrolls its row into view
  useEffect(() => {
    if (!cursorTarget) return;
    setSelected(cursorTarget);
    const key = targetKey(cursorTarget);
    if (key) {
      rowRefs.current.get(key)?.scrollIntoView({ block: "nearest" });
    }
  }, [cursorTarget]);

  const activeHighlightTarget: HoverOverride | null = hovered ?? selected;

  useEffect(() => {
    if (!semantic || compiling) {
      setHighlights([]);
      return;
    }
    setHighlights(highlightsForTarget(semantic, activeHighlightTarget));
  }, [semantic, compiling, activeHighlightTarget, setHighlights]);

  useEffect(() => {
    return () => setHighlights([]);
  }, [setHighlights]);

  const unresolvedGroups = useMemo(() => {
    if (!semantic) return [];
    const map = new Map<string, SemanticReference[]>();
    for (const ref of semantic.references) {
      if (ref.bindingId !== null) continue;
      const list = map.get(ref.name);
      if (list) list.push(ref);
      else map.set(ref.name, [ref]);
    }
    return Array.from(map.entries()).map(([name, refs]) => ({ name, refs }));
  }, [semantic]);

  // Count how many bindings share a name so we can show scope disambiguation only when shadowed
  const nameCounts = useMemo(() => {
    const counts = new Map<string, number>();
    if (!semantic) return counts;
    for (const b of semantic.bindings) {
      counts.set(b.name, (counts.get(b.name) ?? 0) + 1);
    }
    return counts;
  }, [semantic]);

  if (!semantic) {
    return (
      <div className="flex flex-1 items-center justify-center p-8 text-sm text-muted">
        No semantic information available.
      </div>
    );
  }

  const jumpTo = (range: SourceRange | undefined) => {
    if (!compiling && range) setSelection(range);
  };

  const selectedKey = targetKey(selected);
  const inspectedBinding =
    selected?.type === "binding" ? semantic.bindings[selected.id] : null;
  const inspectedGlobal =
    selected?.type === "unresolved"
      ? unresolvedGroups.find((g) => g.name === selected.name) ?? null
      : null;

  const setRowRef = (key: string) => (el: HTMLButtonElement | null) => {
    if (el) rowRefs.current.set(key, el);
    else rowRefs.current.delete(key);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Header bar: calm summary */}
      <div className="flex h-11 min-h-11 items-center justify-between gap-3 border-b border-border px-4 text-xs text-muted">
        <div className="flex items-center gap-2 whitespace-nowrap tabular-nums">
          <span className="font-medium text-foreground">
            {semantic.bindings.length}{" "}
            {semantic.bindings.length === 1 ? "symbol" : "symbols"}
          </span>
          {unresolvedGroups.length > 0 && (
            <>
              <span className="text-subtle">·</span>
              <span>
                {unresolvedGroups.length}{" "}
                {unresolvedGroups.length === 1 ? "global" : "globals"}
              </span>
            </>
          )}
          <span className="text-subtle">·</span>
          <span>
            {semantic.scopes.length}{" "}
            {semantic.scopes.length === 1 ? "scope" : "scopes"}
          </span>
        </div>
      </div>

      {/* Upper pane: column-aligned symbol list */}
      <div
        className="min-h-0 flex-1 overflow-auto px-3 py-2.5"
        aria-label="Symbols"
      >
        {semantic.bindings.length === 0 && unresolvedGroups.length === 0 ? (
          <p className="py-8 text-center text-sm text-muted">
            No symbols in this file.
          </p>
        ) : (
          <div className="flex flex-col gap-0.5">
            {semantic.bindings.map((binding) => {
              const key = `b:${binding.id}`;
              const isSelected = selectedKey === key;
              const stats = summarizeRefs(binding, semantic.references);
              const isUnused = !binding.isReferenced && !binding.isExported;
              const isShadowed = (nameCounts.get(binding.name) ?? 0) > 1;
              const scope = semantic.scopes[binding.scopeId];

              return (
                <button
                  key={key}
                  ref={setRowRef(key)}
                  type="button"
                  className={`grid w-full grid-cols-[52px_minmax(0,1fr)_auto_52px] items-center gap-2 rounded-[5px] px-2 py-1.25 text-left text-[13px]/[20px] transition-colors ${
                    isSelected
                      ? "bg-ring/14 text-heading"
                      : "bg-transparent hover:bg-hover"
                  }`}
                  onClick={() => {
                    setSelected({ type: "binding", id: binding.id });
                    jumpTo(binding.range);
                  }}
                  onMouseEnter={() =>
                    setHovered({ type: "binding", id: binding.id })
                  }
                  onMouseLeave={() => setHovered(null)}
                >
                  <span
                    className={`inline-flex h-4.75 w-full items-center justify-center rounded font-mono text-[11px] font-medium ${BINDING_KIND_STYLE[binding.kind]}`}
                  >
                    {BINDING_KIND_LABEL[binding.kind]}
                  </span>

                  <span className="flex min-w-0 items-center gap-1.5">
                    <span
                      className={`truncate font-mono text-[13px] font-medium ${
                        isUnused ? "text-muted" : "text-heading"
                      }`}
                    >
                      {binding.name || "(anonymous)"}
                    </span>
                    {isShadowed && scope && (
                      <span className="shrink-0 font-mono text-[11px] text-subtle">
                        #{scope.id}
                      </span>
                    )}
                    {binding.isExported && (
                      <span className="shrink-0 rounded border border-border px-1 font-mono text-[10px] text-muted">
                        export
                      </span>
                    )}
                    {!binding.isConstant && (
                      <span className="shrink-0 rounded bg-error/12 px-1 font-mono text-[10px] text-error">
                        mut
                      </span>
                    )}
                    {isUnused && (
                      <span className="shrink-0 rounded bg-hover px-1 font-mono text-[10px] text-subtle">
                        unused
                      </span>
                    )}
                  </span>

                  <span className="flex items-center justify-end gap-1 font-mono text-[11px] tabular-nums">
                    {stats.total > 0 ? (
                      <>
                        {stats.reads > 0 && (
                          <span className="text-success">{stats.reads}R</span>
                        )}
                        {stats.writes > 0 && (
                          <span className="text-error">{stats.writes}W</span>
                        )}
                        {stats.types > 0 && (
                          <span className="text-ast-type">{stats.types}T</span>
                        )}
                      </>
                    ) : (
                      <span className="text-subtle">—</span>
                    )}
                  </span>

                  <span className="text-right font-mono text-[11px] text-subtle tabular-nums">
                    {binding.range
                      ? formatLoc(lineStarts, binding.range.start)
                      : ""}
                  </span>
                </button>
              );
            })}

            {unresolvedGroups.length > 0 && (
              <>
                {semantic.bindings.length > 0 && (
                  <div className="my-2 flex items-center gap-2 px-2">
                    <span className="flex items-center gap-1 text-[11px] font-medium text-muted">
                      <Globe size={11} className="text-accent" />
                      Unresolved Globals
                    </span>
                    <span className="h-px flex-1 bg-border" />
                  </div>
                )}
                {unresolvedGroups.map(({ name, refs }) => {
                  const key = `g:${name}`;
                  const isSelected = selectedKey === key;
                  return (
                    <button
                      key={key}
                      ref={setRowRef(key)}
                      type="button"
                      className={`grid w-full grid-cols-[52px_minmax(0,1fr)_auto_52px] items-center gap-2 rounded-[5px] px-2 py-1.25 text-left text-[13px]/[20px] transition-colors ${
                        isSelected
                          ? "bg-accent/14 text-heading"
                          : "bg-transparent hover:bg-hover"
                      }`}
                      onClick={() => {
                        setSelected({ type: "unresolved", name });
                        jumpTo(refs[0]?.range);
                      }}
                      onMouseEnter={() =>
                        setHovered({ type: "unresolved", name })
                      }
                      onMouseLeave={() => setHovered(null)}
                    >
                      <span className="inline-flex h-4.75 w-full items-center justify-center rounded bg-accent/15 font-mono text-[11px] font-medium text-accent">
                        global
                      </span>
                      <span className="truncate font-mono text-[13px] font-medium text-heading">
                        {name}
                      </span>
                      <span className="text-right font-mono text-[11px] text-muted tabular-nums">
                        {refs.length} {refs.length === 1 ? "ref" : "refs"}
                      </span>
                      <span className="text-right font-mono text-[11px] text-subtle tabular-nums">
                        {refs[0]?.range
                          ? formatLoc(lineStarts, refs[0].range.start)
                          : ""}
                      </span>
                    </button>
                  );
                })}
              </>
            )}
          </div>
        )}
      </div>

      {/* Lower pane: contextual Symbol Inspector */}
      <div
        className="flex max-h-[52%] min-h-0 flex-col border-t border-border bg-sidebar"
        aria-label="Symbol inspector"
      >
        {inspectedBinding ? (
          <>
            <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-border px-4">
              <div className="flex min-w-0 items-center gap-2">
                <span
                  className={`inline-flex h-5 w-13 shrink-0 items-center justify-center rounded font-mono text-[11px] font-medium ${BINDING_KIND_STYLE[inspectedBinding.kind]}`}
                >
                  {BINDING_KIND_LABEL[inspectedBinding.kind]}
                </span>
                <span className="truncate font-mono text-sm font-semibold text-heading">
                  {inspectedBinding.name || "(anonymous)"}
                </span>
                <span className="font-mono text-xs text-subtle">
                  #{inspectedBinding.id}
                </span>
              </div>
              <button
                type="button"
                aria-label="Close inspector"
                className="inline-flex size-6 shrink-0 items-center justify-center rounded bg-transparent p-0 text-subtle hover:bg-hover hover:text-heading"
                onClick={() => setSelected(null)}
              >
                <X size={13} />
              </button>
            </div>

            <div className="min-h-0 flex-1 overflow-auto px-4 py-3 text-xs">
              <dl className="grid grid-cols-[84px_minmax(0,1fr)] gap-x-3 gap-y-2.5">
                {/* Traits */}
                <dt className="pt-0.5 text-subtle">Properties</dt>
                <dd className="flex flex-wrap items-center gap-1.5">
                  <span className="rounded bg-hover px-1.5 py-0.5 font-mono text-[11px] text-foreground">
                    {inspectedBinding.isValue && inspectedBinding.isType
                      ? "value + type"
                      : inspectedBinding.isType
                        ? "type-only"
                        : "value"}
                  </span>
                  <span
                    className={`rounded px-1.5 py-0.5 font-mono text-[11px] ${
                      inspectedBinding.isConstant
                        ? "bg-hover text-muted"
                        : "bg-error/12 text-error"
                    }`}
                  >
                    {inspectedBinding.isConstant ? "constant" : "mutated"}
                  </span>
                  {inspectedBinding.isExported && (
                    <span className="rounded bg-hover px-1.5 py-0.5 font-mono text-[11px] text-foreground">
                      exported
                    </span>
                  )}
                  {inspectedBinding.isAmbient && (
                    <span className="rounded bg-hover px-1.5 py-0.5 font-mono text-[11px] text-muted">
                      ambient
                    </span>
                  )}
                  {!inspectedBinding.isReferenced &&
                    !inspectedBinding.isExported && (
                      <span className="rounded bg-hover px-1.5 py-0.5 font-mono text-[11px] text-subtle">
                        unused
                      </span>
                    )}
                </dd>

                {/* Lexical scope chain */}
                <dt className="pt-0.5 text-subtle">Scope</dt>
                <dd className="flex flex-wrap items-center gap-1">
                  {scopeChainOf(semantic, inspectedBinding.scopeId).map(
                    (scope, idx) => (
                      <span
                        key={scope.id}
                        className="inline-flex items-center gap-1"
                      >
                        {idx > 0 && (
                          <ChevronRight size={11} className="text-subtle" />
                        )}
                        <button
                          type="button"
                          className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[11px] transition-colors hover:ring-1 hover:ring-ring ${SCOPE_KIND_STYLE[scope.kind]}`}
                          onClick={() => jumpTo(scope.range)}
                          onMouseEnter={() =>
                            setHovered({ type: "scope", id: scope.id })
                          }
                          onMouseLeave={() => setHovered(null)}
                          title={
                            scope.nodeType
                              ? `${scope.nodeType}${scope.strict ? " (strict)" : ""}`
                              : undefined
                          }
                        >
                          <span>{scope.kind}</span>
                          <span className="opacity-65">#{scope.id}</span>
                        </button>
                      </span>
                    ),
                  )}
                </dd>

                {/* Declarations */}
                <dt className="pt-0.5 text-subtle">
                  Decls ({inspectedBinding.declarations.length})
                </dt>
                <dd className="flex flex-col gap-1">
                  {inspectedBinding.declarations.map((decl, index) => (
                    <button
                      key={index}
                      type="button"
                      className="grid w-full grid-cols-[44px_48px_minmax(0,1fr)] items-center gap-2 rounded-[4px] bg-transparent px-1.5 py-0.75 text-left font-mono text-[11px] hover:bg-hover"
                      onClick={() => jumpTo(decl.range)}
                    >
                      <span className="inline-flex h-4.5 w-full items-center justify-center rounded bg-ring/12 text-[10px] text-ring">
                        decl
                      </span>
                      <span className="text-muted tabular-nums">
                        {formatLoc(lineStarts, decl.range.start)}
                      </span>
                      <span className="truncate text-subtle">
                        {lineSnippet(source, lineStarts, decl.range.start)}
                      </span>
                    </button>
                  ))}
                </dd>

                {/* References */}
                <dt className="pt-0.5 text-subtle">
                  Refs ({inspectedBinding.referenceIds.length})
                </dt>
                <dd className="flex flex-col gap-1">
                  {inspectedBinding.referenceIds.length === 0 ? (
                    <span className="py-0.5 text-subtle">No references</span>
                  ) : (
                    inspectedBinding.referenceIds.map((refId) => {
                      const ref = semantic.references[refId];
                      if (!ref) return null;
                      const info = referenceKind(ref);
                      const refScope = semantic.scopes[ref.scopeId];
                      return (
                        <button
                          key={refId}
                          type="button"
                          className="grid w-full grid-cols-[44px_48px_minmax(0,1fr)_auto] items-center gap-2 rounded-[4px] bg-transparent px-1.5 py-0.75 text-left font-mono text-[11px] hover:bg-hover"
                          onClick={() => jumpTo(ref.range)}
                          onMouseEnter={() =>
                            setHovered({ type: "reference", id: refId })
                          }
                          onMouseLeave={() => setHovered(null)}
                        >
                          <span
                            className={`inline-flex h-4.5 w-full items-center justify-center rounded text-[10px] ${info.badge}`}
                          >
                            {info.label}
                          </span>
                          <span className="text-muted tabular-nums">
                            {ref.range
                              ? formatLoc(lineStarts, ref.range.start)
                              : `#${refId}`}
                          </span>
                          <span className="truncate text-subtle">
                            {ref.range
                              ? lineSnippet(source, lineStarts, ref.range.start)
                              : ""}
                          </span>
                          {refScope && (
                            <span className="shrink-0 text-[10px] text-subtle">
                              {refScope.kind} #{refScope.id}
                            </span>
                          )}
                        </button>
                      );
                    })
                  )}
                </dd>
              </dl>
            </div>
          </>
        ) : inspectedGlobal ? (
          <>
            <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-border px-4">
              <div className="flex min-w-0 items-center gap-2">
                <span className="inline-flex h-5 w-13 shrink-0 items-center justify-center rounded bg-accent/15 font-mono text-[11px] font-medium text-accent">
                  global
                </span>
                <span className="truncate font-mono text-sm font-semibold text-heading">
                  {inspectedGlobal.name}
                </span>
                <span className="text-xs text-muted">unresolved</span>
              </div>
              <button
                type="button"
                aria-label="Close inspector"
                className="inline-flex size-6 shrink-0 items-center justify-center rounded bg-transparent p-0 text-subtle hover:bg-hover hover:text-heading"
                onClick={() => setSelected(null)}
              >
                <X size={13} />
              </button>
            </div>

            <div className="min-h-0 flex-1 overflow-auto px-4 py-3 text-xs">
              <dl className="grid grid-cols-[84px_minmax(0,1fr)] gap-x-3 gap-y-2.5">
                <dt className="pt-0.5 text-subtle">
                  Refs ({inspectedGlobal.refs.length})
                </dt>
                <dd className="flex flex-col gap-1">
                  {inspectedGlobal.refs.map((ref) => {
                    const info = referenceKind(ref);
                    const refScope = semantic.scopes[ref.scopeId];
                    return (
                      <button
                        key={ref.id}
                        type="button"
                        className="grid w-full grid-cols-[44px_48px_minmax(0,1fr)_auto] items-center gap-2 rounded-[4px] bg-transparent px-1.5 py-0.75 text-left font-mono text-[11px] hover:bg-hover"
                        onClick={() => jumpTo(ref.range)}
                        onMouseEnter={() =>
                          setHovered({ type: "reference", id: ref.id })
                        }
                        onMouseLeave={() => setHovered(null)}
                      >
                        <span
                          className={`inline-flex h-4.5 w-full items-center justify-center rounded text-[10px] ${info.badge}`}
                        >
                          {info.label}
                        </span>
                        <span className="text-muted tabular-nums">
                          {ref.range
                            ? formatLoc(lineStarts, ref.range.start)
                            : `#${ref.id}`}
                        </span>
                        <span className="truncate text-subtle">
                          {ref.range
                            ? lineSnippet(source, lineStarts, ref.range.start)
                            : ""}
                        </span>
                        {refScope && (
                          <span className="shrink-0 text-[10px] text-subtle">
                            {refScope.kind} #{refScope.id}
                          </span>
                        )}
                      </button>
                    );
                  })}
                </dd>
              </dl>
            </div>
          </>
        ) : (
          <div className="flex h-11 items-center px-4 text-xs text-subtle">
            Click a symbol above or any identifier in the editor to inspect its
            scope and references.
          </div>
        )}
      </div>
    </div>
  );
}
