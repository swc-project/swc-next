import { rangeLineContext } from "@swc-next/protocol/formatter";
import { util } from "prettier";
import { builders, utils } from "prettier/doc";

export const requestedRange = Symbol("SWCFMT requested range");

export function sourceParser(fields) {
  return {
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ ...fields, source }),
  };
}

export function getRangeNodes(startNodeAndAncestors, _endNodes, options) {
  const root = startNodeAndAncestors.at(-1);
  // Prettier trims its printed replacement and splices the original tail back.
  const printable = root.source.trimEnd();
  // The inner format spreads these options and resets its own range to [0, Infinity).
  options[requestedRange] = {
    source: root.source,
    start: options.rangeStart,
    end: Math.min(options.rangeEnd, root.source.length),
    printableEnd: printable.length,
  };
  const rangeRoot = { ...root, source: printable };
  return { startNode: rangeRoot, endNode: rangeRoot };
}

export function applyRange(doc, range, options) {
  const requested = options[requestedRange];
  if (!requested) return doc;
  const { source, printableEnd } = requested;
  if (!range) return utils.replaceEndOfLine(source.slice(0, printableEnd));
  const { start, end } = range;
  if (start === 0 && end === source.length) return doc;
  const { indent } = rangeLineContext(source, start, range.sourceWhitespace);
  const { tabWidth = 2 } = options;
  const selected = tabWidth
    ? builders.addAlignmentToDoc(
        doc,
        util.getAlignmentSize(indent, tabWidth),
        tabWidth,
      )
    : builders.align(indent.replaceAll("\t", ""), doc);
  return [
    utils.replaceEndOfLine(source.slice(0, start)),
    selected,
    // Flush any line comment in the selection before the untouched suffix.
    // The suffix itself does not participate in the selection's width decisions.
    builders.lineSuffix(
      utils.replaceEndOfLine(source.slice(end, printableEnd)),
    ),
    builders.hardline,
  ];
}
