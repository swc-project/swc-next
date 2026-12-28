import { rangeLineContext } from "@swc-next/protocol/formatter";
import { util } from "prettier";
import { builders, printer, utils } from "prettier/doc";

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

function columnWithTabs(text, tabWidth) {
  const parts = text.split("\t");
  let column = util.getStringWidth(parts[0]);
  for (let i = 1; i < parts.length; i++) {
    if (tabWidth) column += tabWidth - (column % tabWidth);
    column += util.getStringWidth(parts[i]);
  }
  return column;
}

export function applyRange(doc, range, options) {
  const requested = options[requestedRange];
  if (!requested) return doc;
  const { source, printableEnd } = requested;
  if (!range) return utils.replaceEndOfLine(source.slice(0, printableEnd));
  const { start, end } = range;
  if (start === 0 && end === source.length) return doc;
  const { prefix, indent } = rangeLineContext(
    source,
    start,
    range.sourceWhitespace,
  );
  let selected = builders.align(indent, doc);
  if (prefix.includes("\t")) {
    // Prettier measures a raw tab as text. Lay out the selection at its visual
    // column, then splice it after the original, byte-for-byte prefix.
    const { tabWidth } = options;
    const width = columnWithTabs(indent, tabWidth);
    const aligned = tabWidth
      ? builders.addAlignmentToDoc(doc, width, tabWidth)
      : builders.align(width, doc);
    const { cursorNodeText } = printer.printDocToString(
      [
        " ".repeat(columnWithTabs(prefix, tabWidth)),
        builders.cursor,
        aligned,
        builders.lineSuffix(builders.cursor),
      ],
      { ...options, endOfLine: "lf" },
    );
    selected = utils.replaceEndOfLine(cursorNodeText);
  }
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
