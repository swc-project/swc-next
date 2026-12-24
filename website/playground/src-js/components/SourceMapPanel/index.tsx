import { Braces, ListTree, X } from "lucide-react";
import { atom, useAtomValue, useSetAtom } from "jotai";
import {
  memo,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import type { SourceMap } from "@swc-next/protocol/output";
import type { IPosition } from "monaco-editor/editor.js";
import type { Mapping } from "./mappings";
import { useSourceMapHighlight } from "./useSourceMapHighlight";
import { themeAtom } from "../../state";
import CodeEditor, { type Editor } from "../CodeEditor";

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

const statusAtom = atom<Mapping | null | undefined>(undefined);
const position = (point: IPosition) => `${point.lineNumber}:${point.column}`;

export function SourceMapStatus({ children }: { children: ReactNode }) {
  const row = useAtomValue(statusAtom);
  if (row === undefined) return children;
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
  const setStatus = useSetAtom(statusAtom);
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
