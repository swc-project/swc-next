import { useLayoutEffect, useRef } from "react";
import { useAtom, useAtomValue } from "jotai";
import { isObject, onPath, rangeOf, type AstViewProps } from "../ast";
import {
  astExpandedAtom,
  astExpansionModeAtom,
  astPositionsAtom,
  themeAtom,
} from "../state";
import type { SourceRange } from "../types";
import { editorPalette } from "./CodeEditor";

function literal(value: unknown): string {
  if (typeof value === "bigint") return `${value}n`;
  if (value instanceof RegExp) return value.toString();
  return JSON.stringify(value) ?? String(value);
}

export default function AstTree({
  ast,
  active,
  focus,
  autoFocus,
  onPreview,
  onSelect,
}: AstViewProps) {
  const colors = editorPalette[useAtomValue(themeAtom)];
  const [expanded, setExpanded] = useAtom(astExpandedAtom);
  const mode = useAtomValue(astExpansionModeAtom);
  const positions = useAtomValue(astPositionsAtom);
  const target = useRef<HTMLButtonElement>(null);

  useLayoutEffect(() => {
    if (autoFocus)
      target.current?.scrollIntoView({ block: "center", inline: "nearest" });
  }, [focus, autoFocus, positions]);

  function property(
    value: unknown,
    name: string | undefined,
    path: string,
    depth: number,
    parentRange?: SourceRange,
  ) {
    const ownRange = rangeOf(value);
    const range = ownRange ?? parentRange;
    const complex = isObject(value) && !(value instanceof RegExp);
    const entries = complex
      ? Object.entries(value).filter(
          ([key]) =>
            key !== "type" && (positions || (key !== "start" && key !== "end")),
        )
      : [];
    const array = Array.isArray(value);
    const title =
      complex && typeof value.type === "string" ? value.type : undefined;
    const expandable = entries.length > 0;
    const open =
      expandable &&
      (expanded[path] ??
        (mode === "all" ||
          (mode === "default" && depth < 2) ||
          onPath(path, focus.path)));
    const toggle = () =>
      setExpanded((previous) => ({ ...previous, [path]: !open }));
    const sourceRange = expandable ? ownRange : range;
    const highlighted =
      active === path || (!autoFocus && !open && onPath(path, active));
    function select() {
      if (expandable) toggle();
      if (sourceRange) onSelect(path, sourceRange);
    }
    return (
      <div className="w-max min-w-0" key={path}>
        <div className="relative">
          {expandable && (
            <button
              className={`absolute -left-4 w-4 rounded hover:bg-hover font-semibold ${open ? "text-error" : "text-success"}`}
              aria-label={`${open ? "Collapse" : "Expand"} ${title ?? name}`}
              aria-expanded={open}
              onClick={toggle}
            >
              {open ? "−" : "+"}
            </button>
          )}
          <button
            ref={highlighted ? target : undefined}
            aria-current={highlighted ? "true" : undefined}
            aria-expanded={expandable ? open : undefined}
            className="block rounded-[3px] px-1 text-left whitespace-pre hover:bg-ring/10 disabled:opacity-100"
            style={{
              backgroundColor: highlighted ? colors.selection : undefined,
            }}
            disabled={!sourceRange && !expandable}
            onClick={select}
            onMouseEnter={() => onPreview(sourceRange)}
            onMouseLeave={() => onPreview()}
          >
            {name !== undefined && (
              <>
                <span
                  style={{
                    color: /^\d+$/.test(name) ? colors.number : undefined,
                  }}
                >
                  {name}
                </span>
                :{" "}
              </>
            )}
            {title && <span style={{ color: colors.type }}>{title} </span>}
            {expandable ? (
              <>
                <span className="text-subtle">{array ? "[" : "{"}</span>
                {!open && (
                  <span className="text-subtle">
                    {array
                      ? ` ${entries.length} ${entries.length === 1 ? "item" : "items"} ]`
                      : " … }"}
                  </span>
                )}
                {ownRange && (
                  <span className="ml-3 text-xs text-subtle">
                    [{ownRange.start}, {ownRange.end}]
                  </span>
                )}
              </>
            ) : (
              <>
                <span
                  style={{
                    color: complex
                      ? undefined
                      : typeof value === "string"
                        ? colors.string
                        : typeof value === "number" || typeof value === "bigint"
                          ? colors.number
                          : colors.keyword,
                  }}
                >
                  {complex ? (array ? "[]" : "{}") : literal(value)}
                </span>
                ,
              </>
            )}
          </button>
        </div>
        {open && (
          <>
            <div className="ml-5.5 border-l border-border pl-1.25">
              {entries.map(([key, child]) =>
                property(child, key, `${path}.${key}`, depth + 1, range),
              )}
            </div>
            <div className="pl-1 text-subtle">{array ? "]" : "}"},</div>
          </>
        )}
      </div>
    );
  }

  return (
    <div
      className="min-h-0 flex-1 overflow-auto pt-5.5 pr-6 pb-8 pl-8 font-mono text-[15px]/[26px]"
      style={{ color: colors.foreground }}
      aria-label="Input abstract syntax tree"
    >
      {property(ast, undefined, "root", 0)}
    </div>
  );
}
