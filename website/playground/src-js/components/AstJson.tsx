import { useAtomValue } from "jotai";
import { Range, editor } from "monaco-editor/editor.js";
import { useEffect, useMemo, useRef } from "react";
import {
  isObject,
  isPositionKey,
  rangeOf,
  stringify,
  type AstViewProps,
} from "../ast";
import { astPositionsAtom, themeAtom } from "../state";
import type { SourceRange } from "../types";
import CodeEditor, { type Editor } from "./CodeEditor";

interface JsonNode {
  path: string;
  range: SourceRange;
  firstLine: number;
  lastLine: number;
}

// Pretty-printed JSON puts each property and each nonempty container's closing
// delimiter on a new line. Scalar fields belong to the nearest enclosing node.
function indexJson(ast: AstViewProps["ast"], positions: boolean) {
  const nodes = new Map<string, JsonNode>();
  const lines: (JsonNode | undefined)[] = [];
  function visit(value: unknown, path: string, parent?: JsonNode) {
    const range = rangeOf(value);
    const node = range
      ? { path, range, firstLine: lines.length + 1, lastLine: 0 }
      : parent;
    lines.push(node);
    if (!isObject(value) || value instanceof RegExp) return;
    const start = lines.length;
    for (const [key, child] of Object.entries(value)) {
      if (!positions && isPositionKey(key)) continue;
      if (child === undefined && !Array.isArray(value)) continue;
      visit(child, `${path}.${key}`, node);
    }
    if (lines.length > start) lines.push(node);
    if (node && node !== parent) {
      node.lastLine = lines.length;
      nodes.set(path, node);
    }
  }
  visit(ast, "root");
  return { value: stringify(ast, positions), nodes, lines };
}

export default function AstJson({
  ast,
  active,
  focus,
  autoFocus,
  onPreview,
  onSelect,
}: AstViewProps) {
  const theme = useAtomValue(themeAtom);
  const positions = useAtomValue(astPositionsAtom);
  const output = useRef<Editor | null>(null);
  const { value, nodes, lines } = useMemo(
    () => indexJson(ast, positions),
    [ast, positions],
  );

  useEffect(() => {
    const node = active && nodes.get(active);
    if (!node || node.path === "root") return;
    const marks = output.current!.createDecorationsCollection([
      {
        range: new Range(node.firstLine, 1, node.lastLine, 1),
        options: { isWholeLine: true, className: "ast-json-focus" },
      },
    ]);
    return () => marks.clear();
  }, [active, nodes]);

  useEffect(() => {
    const node = focus.path && nodes.get(focus.path);
    if (autoFocus && node)
      output.current!.revealPositionNearTop(
        { lineNumber: node.firstLine, column: 1 },
        editor.ScrollType.Immediate,
      );
  }, [focus, autoFocus, nodes]);

  useEffect(() => {
    const json = output.current!;
    const lookup = ({ target }: editor.IEditorMouseEvent) =>
      target.type === editor.MouseTargetType.CONTENT_TEXT
        ? lines[target.position.lineNumber - 1]
        : undefined;
    let hovered: JsonNode | undefined;
    function preview(node?: JsonNode) {
      if (node === hovered) return;
      hovered = node;
      onPreview(node?.range);
    }
    const hover = json.onMouseMove((event) => preview(lookup(event)));
    const leave = json.onMouseLeave(() => preview());
    const click = json.onMouseUp((event) => {
      const node = lookup(event);
      if (node && json.getSelection()?.isEmpty())
        onSelect(node.path, node.range);
    });
    return () => {
      hover.dispose();
      leave.dispose();
      click.dispose();
      onPreview();
    };
  }, [lines, onPreview, onSelect]);

  return (
    <CodeEditor
      editorRef={output}
      language="json"
      ariaLabel="AST JSON"
      value={value}
      theme={theme}
      readOnly
    />
  );
}
