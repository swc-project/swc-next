import { decode } from "@jridgewell/sourcemap-codec";
import type { SourceMap } from "@swc-next/protocol/output";
import type { IPosition } from "monaco-editor/editor.js";

export interface Mapping {
  index: number;
  original?: IPosition;
  generated: IPosition;
  name?: string;
  vlq: string;
}

// Source maps count JS line separators, but Monaco only splits CR and LF.
// Keep the decoded coordinates for display and translate at the editor boundary.
export function sourceMapLines(text: string) {
  const lines = text.split(/\r\n?|\n|\u2028|\u2029/);
  const breaks: { editorLine: number; column: number; mapLine: number }[] = [];
  if (/[\u2028\u2029]/.test(text)) {
    let editorLine = 1,
      start = 0;
    for (const match of text.matchAll(/\r\n?|\n|\u2028|\u2029/g)) {
      if (match[0] === "\u2028" || match[0] === "\u2029") {
        breaks.push({
          editorLine,
          column: match.index - start + 2,
          mapLine: editorLine + breaks.length + 1,
        });
      } else {
        editorLine++;
        start = match.index + match[0].length;
      }
    }
  }

  function toEditor(pos: IPosition): IPosition {
    let lineNumber = pos.lineNumber,
      column = pos.column;
    for (const gap of breaks) {
      if (gap.mapLine > pos.lineNumber) break;
      lineNumber--;
      if (gap.mapLine === pos.lineNumber) column += gap.column - 1;
    }
    return breaks.length ? { lineNumber, column } : pos;
  }

  function fromEditor(pos: IPosition): IPosition {
    let lineNumber = pos.lineNumber,
      column = pos.column;
    for (const gap of breaks) {
      if (
        gap.editorLine > pos.lineNumber ||
        (gap.editorLine === pos.lineNumber && gap.column > pos.column)
      )
        break;
      lineNumber++;
      if (gap.editorLine === pos.lineNumber)
        column = pos.column - gap.column + 1;
    }
    return breaks.length ? { lineNumber, column } : pos;
  }
  return { lines, toEditor, fromEditor };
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
