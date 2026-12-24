import { decode } from "@jridgewell/sourcemap-codec";
import { Braces, ListTree, X } from "lucide-react";
import { atom, useAtomValue, useSetAtom } from "jotai";
import {
  memo,
  useEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { SourceMap } from "@swc-next/protocol/output";
import { Range, editor, type IPosition } from "monaco-editor/editor.js";
import { themeAtom } from "../state";
import CodeEditor, { type Editor } from "./CodeEditor";

interface Mapping {
  index: number;
  original?: IPosition;
  generated: IPosition;
  name?: string;
  vlq: string;
}

type View = "mappings" | "json";
const viewKey = "swc-next-source-map-view";

// Keep the view across reloads in this tab, independently of compiler inputs.
export function useSourceMapView(available: boolean) {
  const [view, setView] = useState<View | null>(() => {
    if (!available) return null;
    try {
      const saved = sessionStorage.getItem(viewKey);
      return saved === "json" || saved === "mappings" ? saved : null;
    } catch {
      return null;
    }
  });
  useEffect(() => {
    if (!available) setView(null);
    try {
      if (available && view) sessionStorage.setItem(viewKey, view);
      else sessionStorage.removeItem(viewKey);
    } catch {
      // The preview also works when storage is unavailable.
    }
  }, [available, view]);
  return [available ? view : null, setView] as const;
}

interface Props {
  map: SourceMap;
  code: string;
  view: View;
  onViewChange: (view: View) => void;
  input: RefObject<Editor | null>;
  output: RefObject<Editor | null>;
  onClose: () => void;
}

export const activeMappingAtom = atom<Mapping | null | undefined>(undefined);
const position = (point: IPosition) => `${point.lineNumber}:${point.column}`;

export function SourceMapStatus({ row }: { row: Mapping | null }) {
  if (!row?.original) return "Unmapped";
  return (
    <span className="truncate">
      Output{" "}
      <span className="font-mono text-heading">{position(row.generated)}</span>{" "}
      → Input{" "}
      <span className="font-mono text-heading">{position(row.original)}</span>
    </span>
  );
}

// Keep a few extra rows around the visible part of the 320px-tall panel.
const rowHeight = 30;
const overscan = 5;
const windowSize = Math.ceil(320 / rowHeight) + 2 * overscan;

const SourceMapJson = memo(function SourceMapJson({ map }: { map: SourceMap }) {
  const theme = useAtomValue(themeAtom);
  const value = useMemo(() => JSON.stringify(map, null, 2), [map]);
  return (
    <CodeEditor
      language="json"
      ariaLabel="Source map JSON"
      value={value}
      theme={theme}
      readOnly
    />
  );
});

export default function SourceMapPanel({
  map,
  code,
  input,
  output,
  onClose,
  view,
  onViewChange,
}: Props) {
  const json = view === "json";
  const { rows, originalLines, generatedLines, row, hover, pin, wire } =
    useSourceMapHighlight(map, code, input, output);
  const setStatus = useSetAtom(activeMappingAtom);
  const list = useRef<HTMLDivElement>(null);
  const [start, setStart] = useState(0);
  const overList = useRef(false);

  useEffect(() => {
    setStatus(row);
  }, [row, setStatus]);

  useEffect(() => () => setStatus(undefined), [setStatus]);

  useEffect(() => {
    const el = list.current;
    if (!row || !el || json || overList.current) return;
    const top = row.index * rowHeight;
    if (top < el.scrollTop || top + rowHeight > el.scrollTop + el.clientHeight)
      el.scrollTop = top - el.clientHeight / 2;
  }, [row, json]);

  function cell(lines: string[], point?: IPosition) {
    if (!point) return "—";
    const text = lines[point.lineNumber - 1]
      ?.slice(point.column - 1, point.column + 31)
      .match(/^[\p{ID_Continue}$]+|^./u)?.[0];
    return (
      <>
        <span className="mr-2 text-muted">{position(point)}</span>
        {text?.replace(/ /g, "·")}
      </>
    );
  }

  return (
    <>
      <svg
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 z-3 size-full text-ring max-[720px]:hidden"
      >
        <defs>
          <marker
            id="map-dot"
            markerWidth="5"
            markerHeight="5"
            refX="2.5"
            refY="2.5"
          >
            <circle cx="2.5" cy="2.5" r="2" fill="currentColor" />
          </marker>
        </defs>
        <path
          ref={wire}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.4"
          markerStart="url(#map-dot)"
          markerEnd="url(#map-dot)"
        />
      </svg>
      <div className="flex h-10 shrink-0 items-stretch gap-1 border-b border-border px-2 text-xs text-muted">
        <button
          className="flex items-center gap-1.5 border-b-2 border-transparent bg-transparent px-2 hover:text-heading aria-pressed:border-heading aria-pressed:text-heading"
          aria-pressed={!json}
          onClick={() => onViewChange("mappings")}
        >
          <ListTree size={14} />
          Mappings{" "}
          <span className="rounded bg-hover px-1 text-muted">
            {rows.length}
          </span>
        </button>
        <button
          className="flex items-center gap-1.5 border-b-2 border-transparent bg-transparent px-2 hover:text-heading aria-pressed:border-heading aria-pressed:text-heading"
          aria-pressed={json}
          onClick={() => {
            setStart(0);
            onViewChange("json");
          }}
        >
          <Braces size={14} />
          JSON
        </button>
        <button
          className="ml-auto flex size-7 items-center justify-center self-center rounded bg-transparent hover:bg-hover hover:text-heading"
          aria-label="Close source map"
          onClick={onClose}
        >
          <X size={14} />
        </button>
      </div>
      {json ? (
        <SourceMapJson map={map} />
      ) : (
        <>
          <div className="mapping-row shrink-0 bg-sidebar text-muted">
            <span>#</span>
            <span>Original</span>
            <span>Generated</span>
            <span>Name</span>
            <span>VLQ</span>
          </div>
          <div
            ref={list}
            className="flex-1 overflow-auto"
            onMouseEnter={() => {
              overList.current = true;
            }}
            onMouseLeave={() => {
              overList.current = false;
              hover(undefined);
            }}
            onKeyDown={(event) => {
              if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
              event.preventDefault();
              const next =
                (row?.index ?? -1) + (event.key === "ArrowDown" ? 1 : -1);
              if (!rows[next]) return;
              hover(undefined);
              overList.current = false;
              pin(rows[next]);
              event.currentTarget.focus();
            }}
            tabIndex={0}
            aria-label="Source map mappings"
            onScroll={(event) =>
              setStart(
                Math.max(
                  0,
                  Math.floor(event.currentTarget.scrollTop / rowHeight) -
                    overscan,
                ),
              )
            }
          >
            {!rows.length && (
              <p className="text-center text-xs text-muted">No mappings</p>
            )}
            <div
              style={{
                height: rows.length * rowHeight,
                paddingTop: start * rowHeight,
              }}
            >
              {rows.slice(start, start + windowSize).map((item) => (
                <button
                  key={item.index}
                  className="mapping-row w-full bg-transparent text-left font-mono hover:bg-hover aria-pressed:bg-ring/15"
                  aria-pressed={item === row}
                  onMouseMove={() => {
                    overList.current = true;
                    hover(item);
                  }}
                  onClick={() => pin(item)}
                >
                  <span className="text-subtle">{item.index + 1}</span>
                  <span>{cell(originalLines, item.original)}</span>
                  <span>{cell(generatedLines, item.generated)}</span>
                  <span className="text-ast-number">{item.name ?? "—"}</span>
                  <span className="text-muted">{item.vlq}</span>
                </button>
              ))}
            </div>
          </div>
        </>
      )}
    </>
  );
}

function wordRange(instance: Editor, pos: IPosition) {
  const model = instance.getModel()!;
  const word = model.getWordAtPosition(pos);
  const end =
    word?.startColumn === pos.column ? word.endColumn : pos.column + 1;
  return model.validateRange(
    new Range(pos.lineNumber, pos.column, pos.lineNumber, end),
  );
}

function inspectEditor(
  instance: Editor,
  lookup: (pos: IPosition) => Mapping | undefined,
  hover: (row: Mapping | null | undefined) => void,
  pin: (row: Mapping | null) => void,
) {
  const lookupTarget = ({ target }: editor.IEditorMouseEvent) =>
    target.type === editor.MouseTargetType.CONTENT_TEXT
      ? (lookup(target.range.getStartPosition()) ?? null)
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

function endpoint(instance: Editor, point: IPosition, bounds: DOMRect) {
  const node = instance.getDomNode();
  const pos = instance.getScrolledVisiblePosition(point);
  if (!node || !pos) return;
  const layout = instance.getLayoutInfo();
  if (
    pos.top < 0 ||
    pos.top + pos.height > layout.height ||
    pos.left < layout.contentLeft ||
    pos.left > layout.contentLeft + layout.contentWidth
  )
    return;
  const box = node.getBoundingClientRect();
  return {
    x: box.left - bounds.left + pos.left,
    y: box.top - bounds.top + pos.top + pos.height - 3,
  };
}

function useSourceMapHighlight(
  map: SourceMap,
  code: string,
  input: RefObject<Editor | null>,
  output: RefObject<Editor | null>,
) {
  const original = useMemo(() => sourceMapLines(map.sourcesContent[0]), [map]);
  const printed = useMemo(() => sourceMapLines(code), [code]);
  const { rows, fromOutput, fromSource } = useMemo(
    () => indexMappings(map),
    [map],
  );
  const [pinned, pin] = useState<Mapping | null>();
  const [hovered, hover] = useState<Mapping | null>();
  const row = hovered === undefined ? pinned : hovered;
  const wire = useRef<SVGPathElement>(null);

  useEffect(() => {
    const source = input.current!;
    const generated = output.current!;
    function lookup(pos: IPosition) {
      const exact = fromSource(original.fromEditor(pos));
      if (exact) return exact[0];
      const word = source.getModel()?.getWordAtPosition(pos);
      if (word && pos.column < word.endColumn)
        return fromSource(
          original.fromEditor({ ...pos, column: word.startColumn }),
        )?.[0];
    }
    const stopInput = inspectEditor(source, lookup, hover, pin);
    const stopOutput = inspectEditor(
      generated,
      (pos) => fromOutput(printed.fromEditor(pos)),
      hover,
      pin,
    );
    return () => {
      stopInput();
      stopOutput();
    };
  }, [input, output, fromSource, fromOutput, original, printed]);

  useEffect(() => {
    if (!pinned) return;
    if (pinned.original)
      input.current?.revealPositionInCenterIfOutsideViewport(
        original.toEditor(pinned.original),
      );
    output.current?.revealPositionInCenterIfOutsideViewport(
      printed.toEditor(pinned.generated),
    );
  }, [pinned, input, output, original, printed]);

  useEffect(() => {
    if (!row) return;
    const source = input.current!;
    const generated = output.current!;
    const a =
      row.original && wordRange(source, original.toEditor(row.original));
    const b = wordRange(generated, printed.toEditor(row.generated));
    const options = { inlineClassName: "source-map-hit" };
    const left = source.createDecorationsCollection(
      a ? [{ range: a, options }] : [],
    );
    const right = generated.createDecorationsCollection([
      { range: b, options },
      ...((row.original && fromSource(row.original)) ?? [])
        .filter((other) => other !== row)
        .map((other) => ({
          range: wordRange(generated, printed.toEditor(other.generated)),
          options: { inlineClassName: "source-map-related" },
        })),
    ]);
    const path = wire.current!;
    const svg = path.ownerSVGElement!;
    function draw() {
      const bounds = svg.getBoundingClientRect();
      const start = a && endpoint(source, a.getEndPosition(), bounds);
      const end = endpoint(generated, b.getStartPosition(), bounds);
      if (!start || !end || !bounds.width) {
        path.removeAttribute("d");
        return;
      }
      const split =
        generated.getDomNode()!.getBoundingClientRect().left - bounds.left;
      path.setAttribute(
        "d",
        `M${start.x} ${start.y} H${Math.max(start.x, split - 55)} C${split} ${start.y} ${split} ${end.y} ${Math.min(end.x, split + 20)} ${end.y} H${end.x}`,
      );
    }
    const listeners = [source, generated].flatMap((instance) => [
      instance.onDidScrollChange(draw),
      instance.onDidLayoutChange(draw),
    ]);
    draw();
    return () => {
      listeners.forEach((listener) => listener.dispose());
      left.clear();
      right.clear();
      path.removeAttribute("d");
    };
  }, [row, input, output, fromSource, original, printed]);

  return {
    rows,
    originalLines: original.lines,
    generatedLines: printed.lines,
    row,
    hover,
    pin,
    wire,
  };
}

// Source maps count JS line separators, but Monaco only splits CR and LF.
// Keep the decoded coordinates for display and translate at the editor boundary.
function sourceMapLines(text: string) {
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
function indexMappings(map: SourceMap) {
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
