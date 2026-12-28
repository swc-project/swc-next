import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { builders } from "prettier/doc";
import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { formatJsonDoc } from "../json/format.js";
import { getBinding } from "../load-binding.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import {
  applyRange,
  getRangeNodes,
  requestedRange,
  sourceParser,
} from "../range.js";
import { withLocation } from "../result.js";
import { formatYamlDoc, proseWrapModes } from "./format.js";

const astFormat = "SWCFMT_YAML";
const configFiles = [".prettierrc", ".stylelintrc", ".lintstagedrc"];
const prettierMarkdownParsers = new Set(["markdown", "mdx", "remark"]);

function prefersJson(options) {
  const name = options.filepath?.split(/[/\\]/u).at(-1);
  return (
    options.embeddedLanguageFormatting !== "off" && configFiles.includes(name)
  );
}

function formatDocument(binding, source, options, range) {
  const config = {
    indentWidth: options.tabWidth,
    proseWrap: options.proseWrap,
    singleQuote: options.singleQuote,
    bracketSpacing: options.bracketSpacing,
    trailingCommas: options.trailingComma,
    objectWrap: options.objectWrap,
  };
  // The full-file embed would replace the entire root. Keep the JSON producer's
  // selection, including an empty result, whenever it can parse the file.
  if (range && prefersJson(options)) {
    try {
      return formatJsonDoc(binding, source, "json", config, range);
    } catch (error) {
      if (!(error instanceof SyntaxError)) throw error;
    }
  }
  return formatYamlDoc(binding, source, config, range);
}

export const languages = [
  {
    name: "YAML",
    parsers: ["swc-yaml"],
    extensions: [".yaml", ".yml"],
    filenames: configFiles,
    vscodeLanguageIds: [
      "yaml",
      "ansible",
      "dockercompose",
      "github-actions-workflow",
    ],
  },
];

export const options = {
  bracketSpacing: common.bracketSpacing,
  objectWrap: common.objectWrap,
  singleQuote: common.singleQuote,
  trailingComma: common.trailingComma,
  proseWrap: {
    type: "choice",
    category: "Common",
    default: "preserve",
    description: "How to wrap prose.",
    choices: proseWrapModes.map((value) => ({ value })),
  },
};

export const parsers = {
  "swc-yaml": {
    astFormat,
    ...sourceParser({ type: astFormat }),
    ...parserPragmas("yaml"),
  },
};

export const printers = {
  [astFormat]: {
    getRangeNodes,
    getVisitorKeys: () => [],
    massageAstNode: () => true,
    insertPragma: pragmaInserter("yaml"),
    embed({ node }, options) {
      if (options[requestedRange] || !prefersJson(options)) return;
      return async (textToDoc) => {
        const doc = await textToDoc(node.source, { parser: "json" });
        if (doc) return [doc, builders.hardline];
      };
    },
    print({ node }, options) {
      const range = options[requestedRange];
      // Prettier's Markdown printers pass the logical code lines without
      // the LF before the closing fence. SWC Markdown sends the full body.
      const source =
        range?.source ??
        (prettierMarkdownParsers.has(options.parentParser)
          ? node.source + "\n"
          : node.source);
      try {
        const buffer = formatDocument(getBinding(), source, options, range);
        const { doc, labelData } = decodeDoc(buffer, options);
        const bounds = range && decodeRangeRecord(labelData, source.length);
        return applyRange(doc, bounds, options);
      } catch (error) {
        throw withLocation(error, source, /\r\n?|\n/u);
      }
    },
  },
};
