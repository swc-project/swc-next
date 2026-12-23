import { Braces, ListTree, X } from "lucide-react";
import { atom, useAtomValue, useSetAtom } from "jotai";
import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import type { SourceMap } from "@swc-next/protocol/output";
import type { IPosition } from "monaco-editor/editor.js";
import {
  indexMappings,
  inspectEditor,
  wordRange,
  type Mapping,
} from "../sourceMap";
import type { Editor } from "./CodeEditor";

interface Props {
  map: SourceMap;
  code: string;
  input: RefObject<Editor | null>;
  output: RefObject<Editor | null>;
  onClose: () => void;
}

const statusAtom = atom<Mapping | null | undefined>(undefined);
const position = (point: IPosition) => `${point.lineNumber}:${point.column}`;

export function SourceMapStatus() {
  const row = useAtomValue(statusAtom);
  if (row === undefined) return "Hover to preview · Click to pin";
  if (!row?.original) return "Unmapped";
  return (
    <>
      Output{" "}
      <span className="font-mono text-heading">{position(row.generated)}</span>{" "}
      → Input{" "}
      <span className="font-mono text-heading">{position(row.original)}</span>
    </>
  );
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

// Keep a few extra rows around the visible part of the 320px-tall panel.
const rowHeight = 30;
const overscan = 5;
const windowSize = Math.ceil(320 / rowHeight) + 2 * overscan;

export default function SourceMapPanel({
  map,
  code,
  input,
  output,
  onClose,
}: Props) {
  const originalLines = useMemo(
    () => map.sourcesContent[0].split(/\r\n?|\n|\u2028|\u2029/),
    [map],
  );
  const generatedLines = useMemo(
    () => code.split(/\r\n?|\n|\u2028|\u2029/),
    [code],
  );
  const { rows, fromOutput, fromSource } = useMemo(
    () => indexMappings(map),
    [map],
  );
  const [json, setJson] = useState(false);
  const raw = useMemo(
    () => (json ? JSON.stringify(map, null, 2) : ""),
    [json, map],
  );
  const [pinned, pin] = useState<Mapping | null>();
  const [hovered, hover] = useState<Mapping | null>();
  const row = hovered === undefined ? pinned : hovered;
  const setStatus = useSetAtom(statusAtom);
  const wire = useRef<SVGPathElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [start, setStart] = useState(0);
  const overList = useRef(false);

  useEffect(() => {
    const source = input.current!;
    const generated = output.current!;
    function lookup(pos: IPosition) {
      const exact = fromSource(pos);
      if (exact) return exact[0];
      const word = source.getModel()?.getWordAtPosition(pos);
      if (word && pos.column < word.endColumn)
        return fromSource({ ...pos, column: word.startColumn })?.[0];
    }
    const stopInput = inspectEditor(source, lookup, hover, pin);
    const stopOutput = inspectEditor(generated, fromOutput, hover, pin);
    return () => {
      stopInput();
      stopOutput();
      setStatus(undefined);
    };
  }, [input, output, fromSource, fromOutput, setStatus]);

  useEffect(() => {
    if (!pinned) return;
    if (pinned.original)
      input.current?.revealPositionInCenterIfOutsideViewport(pinned.original);
    output.current?.revealPositionInCenterIfOutsideViewport(pinned.generated);
  }, [pinned, input, output]);

  useEffect(() => {
    setStatus(row);
    if (!row) return;
    const source = input.current!;
    const generated = output.current!;
    const a = row.original && wordRange(source, row.original);
    const b = wordRange(generated, row.generated);
    const options = { inlineClassName: "source-map-hit" };
    const left = source.createDecorationsCollection(
      a ? [{ range: a, options }] : [],
    );
    const right = generated.createDecorationsCollection([
      { range: b, options },
      ...((row.original && fromSource(row.original)) ?? [])
        .filter((other) => other !== row)
        .map((other) => ({
          range: wordRange(generated, other.generated),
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
  }, [row, input, output, fromSource, setStatus]);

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
          onClick={() => setJson(false)}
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
            setJson(true);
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
        <pre className="m-0 overflow-auto p-3 font-mono text-xs whitespace-pre-wrap wrap-anywhere">
          {raw}
        </pre>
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
