import { rangeLineContext } from "@swc-next/protocol/formatter";
import { builders, utils } from "prettier/doc";

export const requestedRange = Symbol("SWCFMT requested range");

export function getRangeNodes(
  startNodeAndAncestors,
  _endNodes,
  options,
  getPrintableEnd,
) {
  const root = startNodeAndAncestors.at(-1);
  // The inner format spreads these options and resets its own range to [0, Infinity).
  const range = {
    start: options.rangeStart,
    end: Math.min(options.rangeEnd, root.source.length),
    root,
  };
  options[requestedRange] = range;
  // Prettier trims its printed replacement and splices the original tail back.
  const end = getPrintableEnd?.(range, options) ?? root.source.trimEnd().length;
  const rangeRoot = { ...root, source: root.source.slice(0, end), end };
  return { startNode: rangeRoot, endNode: rangeRoot };
}

export function printRange(source, printableEnd, doc, range) {
  if (!range) return utils.replaceEndOfLine(source.slice(0, printableEnd));
  const { start, end } = range;
  const { indent } = rangeLineContext(source, start);
  return [
    utils.replaceEndOfLine(source.slice(0, start)),
    builders.align(indent, doc),
    // Flush any line comment in the selection before the untouched suffix.
    // The suffix itself does not participate in the selection's width decisions.
    builders.lineSuffix(
      utils.replaceEndOfLine(source.slice(end, printableEnd)),
    ),
    builders.hardline,
  ];
}
