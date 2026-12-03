import { codeFrameColumns } from "@babel/code-frame";
import {
  decodeRangeRecord,
  rangeLineContext,
} from "@swc-next/protocol/formatter";
import { builders, utils } from "prettier/doc";
import { decodeDoc } from "../decode.js";
import { formatJsDoc } from "./format.js";
import { toFormatterConfig } from "./options.js";
export { options } from "./options.js";

const requestedRange = Symbol("SWCFMT requested range");

function sourceTypeForPath(path) {
  if (/\.(?:mjs|mts)$/iu.test(path)) return "module";
  if (/\.(?:cjs|cts)$/iu.test(path)) return "commonjs";
  return "unambiguous";
}

function printRange(source, printableEnd, doc, records) {
  const range = decodeRangeRecord(records, source.length);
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

function print({ node }, options) {
  if (
    options.requirePragma ||
    options.insertPragma ||
    options.checkIgnorePragma
  ) {
    throw new Error("SWCFMT does not yet support pragma options");
  }
  const { source: printableSource, lang, binding } = node;
  const range = options[requestedRange];
  const source = range
    ? printableSource + range.trailingWhitespace
    : printableSource;
  const path = options.filepath ?? "";
  const declaration = lang === "ts" && /\.d\.(?:ts|mts|cts)$/iu.test(path);
  const parserOptions = {
    lang: declaration ? "dts" : lang,
    sourceType: sourceTypeForPath(path),
  };
  const config = toFormatterConfig(options);
  try {
    const buffer = range
      ? formatJsDoc(
          binding.formatJsRangeDocBufferSync,
          source,
          parserOptions,
          config,
          range.start,
          range.end,
        )
      : formatJsDoc(
          binding.formatJsDocBufferSync,
          source,
          parserOptions,
          config,
        );
    const { doc, labelData } = decodeDoc(buffer, options);
    return range
      ? printRange(source, printableSource.length, doc, labelData)
      : doc;
  } catch (error) {
    if (
      error instanceof SyntaxError &&
      Number.isInteger(error.start) &&
      Number.isInteger(error.end)
    ) {
      const location = (offset) => {
        const lines = source.slice(0, offset).split(/\r\n|[\n\r\u2028\u2029]/u);
        return { line: lines.length, column: lines.at(-1).length + 1 };
      };
      error.loc = { start: location(error.start), end: location(error.end) };
      error.codeFrame = codeFrameColumns(source, error.loc, {
        highlightCode: true,
      });
      error.message += "\n" + error.codeFrame;
    }
    throw error;
  }
}

function parser(lang) {
  return {
    astFormat: "SWCFMT",
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ type: "SWCFMT", source, lang }),
  };
}

export const parsers = {
  swc: parser("jsx"),
  "swc-ts": parser("ts"),
  "swc-tsx": parser("tsx"),
};

export const printers = {
  SWCFMT: {
    async preprocess(root) {
      // Load the binding lazily. Prettier can wrap the synchronous print result in cursor markers.
      root.binding = await import("../binding.js");
      return root;
    },
    print,
    getVisitorKeys: () => [],
    // TODO: Return a normalized ESTree program for Prettier's --debug-check.
    massageAstNode: () => true,
    getRangeNodes(startNodeAndAncestors, _endNodes, options) {
      const root = startNodeAndAncestors.at(-1);
      // Prettier trims its printed replacement and splices the original tail back.
      const source = root.source.trimEnd();
      const rangeRoot = { ...root, source };
      // The inner format spreads these options and resets its own range to [0, Infinity).
      options[requestedRange] = {
        start: options.rangeStart,
        end: Math.min(options.rangeEnd, root.source.length),
        trailingWhitespace: root.source.slice(source.length),
      };
      return { startNode: rangeRoot, endNode: rangeRoot };
    },
  },
};

export const languages = [
  {
    name: "JavaScript",
    parsers: ["swc"],
    extensions: [".js", ".jsx", ".mjs", ".cjs"],
    vscodeLanguageIds: ["javascript", "javascriptreact"],
  },
  {
    name: "TypeScript",
    parsers: ["swc-ts"],
    extensions: [".ts", ".mts", ".cts"],
    vscodeLanguageIds: ["typescript"],
  },
  {
    name: "TSX",
    parsers: ["swc-tsx"],
    extensions: [".tsx"],
    vscodeLanguageIds: ["typescriptreact"],
  },
];
