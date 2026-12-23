import { decode } from "@jridgewell/sourcemap-codec";
import type { SourceMap } from "@swc-next/protocol/output";
import { Range, editor } from "monaco-editor/editor.js";
import type { IPosition } from "monaco-editor/editor.js";
import type { Editor } from "./components/CodeEditor";

export interface Mapping {
  index: number;
  original?: IPosition;
  generated: IPosition;
  name?: string;
  vlq: string;
}

// Keep coordinates one-based throughout the UI, as in Monaco.
export function indexMappings(map: SourceMap) {
  const rows: Mapping[] = [];
  const original = new Map<number, Map<number, Mapping[]>>();
  const encoded = map.mappings.split(";");
  const generated = decode(map.mappings).map((line, i) => {
    const codes = encoded[i].split(",");
    return line.map(([column, , sourceLine, sourceColumn, name], j) => {
      const row: Mapping = {
        index: rows.length,
        generated: { lineNumber: i + 1, column: column + 1 },
        name: name === undefined ? undefined : map.names[name],
        vlq: codes[j],
      };
      if (sourceLine !== undefined && sourceColumn !== undefined) {
        const lineNumber = sourceLine + 1;
        const column = sourceColumn + 1;
        row.original = { lineNumber, column };
        const columns =
          original.get(lineNumber) ?? new Map<number, Mapping[]>();
        const matches = columns.get(column) ?? [];
        matches.push(row);
        columns.set(column, matches);
        original.set(lineNumber, columns);
      }
      rows.push(row);
      return row;
    });
  });

  function fromSource(pos: IPosition) {
    return original.get(pos.lineNumber)?.get(pos.column);
  }

  function fromOutput(pos: IPosition) {
    // A segment only covers columns up to the next segment on this line.
    const line = generated[pos.lineNumber - 1];
    if (!line) return;
    let low = 0,
      high = line.length;
    while (low < high) {
      const mid = (low + high) >>> 1;
      if (line[mid].generated.column <= pos.column) low = mid + 1;
      else high = mid;
    }
    return line[low - 1];
  }
  return { rows, fromSource, fromOutput };
}

export function wordRange(instance: Editor, pos: IPosition) {
  const model = instance.getModel()!;
  const word = model.getWordAtPosition(pos);
  const end =
    word?.startColumn === pos.column ? word.endColumn : pos.column + 1;
  return model.validateRange(
    new Range(pos.lineNumber, pos.column, pos.lineNumber, end),
  );
}

export function inspectEditor(
  instance: Editor,
  lookup: (pos: IPosition) => Mapping | undefined,
  hover: (row: Mapping | null | undefined) => void,
  pin: (row: Mapping | null) => void,
) {
  const lookupTarget = ({ target }: editor.IEditorMouseEvent) =>
    target.type === editor.MouseTargetType.CONTENT_TEXT
      ? (lookup(target.position) ?? null)
      : undefined;
  const listeners = [
    instance.onMouseMove((event) => hover(lookupTarget(event))),
    instance.onMouseLeave(() => hover(undefined)),
    instance.onMouseDown((event) => {
      if (!event.event.leftButton) return;
      const row = lookupTarget(event);
      if (row !== undefined) pin(row);
    }),
  ];
  return () => listeners.forEach((listener) => listener.dispose());
}
