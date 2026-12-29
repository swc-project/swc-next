import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import {
  embedsEnabled,
  frontMatterPrinter,
  printWithEmbeds,
} from "../embedded.js";
import { getBinding } from "../load-binding.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import {
  applyRange,
  getRangeNodes,
  requestedRange,
  sourceParser,
} from "../range.js";
import { withLocation } from "../result.js";
import { formatCssDoc } from "./format.js";
import { frontMatterCloser } from "../markdown/front-matter.js";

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
  if (!source.startsWith("---") && !source.startsWith("+++")) return 0;
  const end = source.search(/[\r\n]/u);
  if (end < 0) return 0;
  const pattern = frontMatterCloser(source.slice(0, end));
  if (!pattern) return 0;
  const closer = new RegExp(pattern.source, "gmu");
  closer.lastIndex = end + 1;
  return closer.test(source) ? closer.lastIndex : 0;
}

function parser(dialect) {
  return {
    astFormat,
    ...sourceParser({ type: astFormat, dialect }),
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
    ...frontMatterPrinter((node, options, textToDoc) => {
      const range = options[requestedRange];
      const binding = getBinding();
      const source = range?.source ?? node.source;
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
            includeEmbeds: embedsEnabled(options),
            styleBlock: options.__swcCssTemplate === true,
          },
          range,
        );
        const { doc, labelData } = decodeDoc(buffer, options);
        const bounds =
          range && decodeRangeRecord(labelData, source.length, "ascii");
        if (textToDoc)
          return printWithEmbeds(doc, labelData, source, options, textToDoc);
        return applyRange(doc, bounds, options);
      } catch (error) {
        throw withLocation(error, source, /\r\n?|\n/u);
      }
    }),
    getRangeNodes,
    getVisitorKeys: () => [],
    massageAstNode: () => true,
    insertPragma(source) {
      const body = source.slice(bodyStart(source));
      if (/^\s*@charset\s+["']/iu.test(body)) return source;
      return insertCssPragma(source);
    },
  },
};
