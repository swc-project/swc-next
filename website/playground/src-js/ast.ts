import type { Program } from "@swc-next/types";
import type { SourceRange } from "./types";

export interface AstViewProps {
  ast: Program;
  active?: string;
  focus: { path?: string };
  autoFocus: boolean;
  onPreview: (range?: SourceRange) => void;
  onSelect: (path: string, range: SourceRange) => void;
}

export function isPositionKey(key: string) {
  return key === "start" || key === "end";
}

export function stringify(value: unknown, positions = true) {
  return JSON.stringify(
    value,
    (key, item) => {
      if (!positions && isPositionKey(key)) return undefined;
      if (typeof item === "bigint") return `${item}n`;
      return item instanceof RegExp ? item.toString() : item;
    },
    2,
  );
}

export function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}
export function rangeOf(value: unknown): SourceRange | undefined {
  return isObject(value) &&
    typeof value.start === "number" &&
    typeof value.end === "number"
    ? { start: value.start, end: value.end }
    : undefined;
}

// Skip unrelated subtrees. Arrays and other containers may lack their own span.
export function findPath(ast: unknown, start: number, end: number) {
  let closest: { path: string; length: number } | undefined;
  function visit(value: unknown, path: string) {
    if (!isObject(value)) return;
    const range = rangeOf(value);
    if (range) {
      if (range.start > start || range.end < end || range.end <= start) return;
      const length = range.end - range.start;
      if (!closest || length <= closest.length) closest = { path, length };
    }
    for (const [key, child] of Object.entries(value))
      if (isObject(child)) visit(child, `${path}.${key}`);
  }
  visit(ast, "root");
  return closest?.path;
}

export function onPath(path: string, target?: string) {
  return path === target || target?.startsWith(`${path}.`);
}
