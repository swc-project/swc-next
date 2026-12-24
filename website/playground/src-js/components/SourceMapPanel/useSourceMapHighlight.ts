import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { Range, editor, type IPosition } from "monaco-editor/editor.js";
import type { SourceMap } from "@swc-next/protocol/output";
import type { Editor } from "../CodeEditor";
import { indexMappings, sourceMapLines, type Mapping } from "./mappings";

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

export function useSourceMapHighlight(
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
