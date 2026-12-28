import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import {
  options as common,
  printers as estreePrinters,
} from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { getBinding } from "../load-binding.js";
import { parserPragmas } from "../pragma.js";
import {
  applyRange,
  getRangeNodes,
  requestedRange,
  sourceParser,
} from "../range.js";
import { withLocation } from "../result.js";
import { formatJsonDoc, stringifyFilenames } from "./format.js";

const astFormat = "SWCFMT_JSON";
const stringifyFormat = "SWCFMT_JSON_STRINGIFY";

export const languages = [
  {
    name: "JSON.stringify",
    parsers: ["swc-json-stringify"],
    extensions: [".importmap"],
    filenames: stringifyFilenames,
    vscodeLanguageIds: ["json"],
  },
  {
    name: "JSON",
    parsers: ["swc-json"],
    extensions: [".json"],
    vscodeLanguageIds: ["json"],
  },
  {
    name: "JSON with Comments",
    parsers: ["swc-jsonc"],
    extensions: [".jsonc"],
    vscodeLanguageIds: ["jsonc"],
  },
];

export const options = {
  bracketSpacing: common.bracketSpacing,
  objectWrap: common.objectWrap,
  trailingComma: common.trailingComma,
  sortPackageJson: {
    type: "boolean",
    category: "JSON",
    default: false,
    description:
      "Sort package.json fields, dependencies and export conditions.",
  },
};

function parser(lang) {
  return {
    astFormat: lang === "json-stringify" ? stringifyFormat : astFormat,
    ...parserPragmas("babel", lang),
    ...sourceParser({ type: astFormat, lang }),
  };
}

export const parsers = {
  "swc-json": parser("json"),
  "swc-jsonc": parser("jsonc"),
  "swc-json-stringify": parser("json-stringify"),
};

const printer = {
  print({ node }, options) {
    const requested = options[requestedRange];
    const binding = getBinding();
    const source = requested?.source ?? node.source;
    try {
      const buffer = formatJsonDoc(
        binding,
        source,
        node.lang,
        {
          // Embedded languages may receive a synthetic filename from the host.
          filepath: options.parentParser ? undefined : options.filepath,
          sortPackageJson: options.sortPackageJson,
          bracketSpacing: options.bracketSpacing,
          objectWrap: options.objectWrap,
          trailingCommas: options.trailingComma,
        },
        requested,
      );
      const { doc, labelData } = decodeDoc(buffer, options);
      const bounds = requested && decodeRangeRecord(labelData, source.length);
      return applyRange(doc, bounds, options);
    } catch (error) {
      throw withLocation(error, source, /\r\n?|\n/u);
    }
  },
  getRangeNodes,
  getVisitorKeys: () => [],
  massageAstNode: () => true,
};

// Prettier gives json-stringify a printer without an insertion hook.
// The json parser always reports a pragma, so only jsonc can insert one.
export const printers = {
  [astFormat]: { ...printer, insertPragma: estreePrinters.estree.insertPragma },
  [stringifyFormat]: printer,
};
