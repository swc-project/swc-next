import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import { getRangeNodes, printRange, requestedRange } from "../range.js";
import { withLocation } from "../result.js";
import { formatCssDoc } from "./format.js";

const astFormat = "SWCFMT_CSS";

export const languages = [
  {
    name: "CSS",
    parsers: ["swc-css"],
    extensions: [".css", ".wxss", ".pcss", ".postcss"],
    vscodeLanguageIds: ["css", "postcss"],
  },
  {
    name: "SCSS",
    parsers: ["swc-scss"],
    extensions: [".scss"],
    vscodeLanguageIds: ["scss"],
  },
  {
    name: "Less",
    aliases: ["less-css"],
    parsers: ["swc-less"],
    extensions: [".less"],
    vscodeLanguageIds: ["less"],
  },
];

export const options = {
  singleQuote: common.singleQuote,
  trailingComma: common.trailingComma,
};

const insertCssPragma = pragmaInserter("postcss");

// A stylesheet may begin with @charset after its host removes front matter.
function bodyStart(source) {
  if (!source.startsWith("---")) return 0;
  const end = source.indexOf("\n");
  if (end < 0 || !/^[\w-]*$/u.test(source.slice(3, end).trim())) return 0;
  const closer = /^(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/gmu;
  closer.lastIndex = end + 1;
  return closer.test(source) ? closer.lastIndex : 0;
}

function parser(dialect) {
  return {
    astFormat,
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ type: astFormat, source, dialect }),
    ...parserPragmas("postcss", dialect ?? "css"),
  };
}

// Some hosts keep the parent filename when embedding a stylesheet.
export const parsers = {
  "swc-css": parser(),
  "swc-scss": parser("scss"),
  "swc-less": parser("less"),
};

export const printers = {
  [astFormat]: {
    async preprocess(node, options) {
      const binding = await import("../binding.js");
      const range = options[requestedRange];
      const source = range?.root.source ?? node.source;
      try {
        const buffer = formatCssDoc(
          binding,
          source,
          {
            dialect: node.dialect,
            filepath: options.filepath,
            singleQuote: options.singleQuote,
            trailingCommas: options.trailingComma,
            lineWidth: options.printWidth,
            indentWidth: options.tabWidth,
            indentStyle: options.useTabs ? "tab" : "space",
            includeEmbeds: options.embeddedLanguageFormatting !== "off",
            styleBlock: options.__swcCssTemplate === true,
          },
          range,
        );
        const { doc, labelData } = decodeDoc(buffer, options);
        const bounds = range && decodeRangeRecord(labelData, source.length);
        return { ...node, doc, bounds };
      } catch (error) {
        throw withLocation(error, source, /\r\n?|\n/u);
      }
    },
    getRangeNodes,
    getVisitorKeys: () => [],
    massageAstNode: () => true,
    insertPragma(source) {
      const body = source.slice(bodyStart(source));
      if (/^\s*@charset\s+["']/iu.test(body)) return source;
      return insertCssPragma(source);
    },
    print({ node }, options) {
      const range = options[requestedRange];
      return range
        ? printRange(
            range.root.source,
            node.source.length,
            node.doc,
            node.bounds,
            options,
          )
        : node.doc;
    },
  },
};
