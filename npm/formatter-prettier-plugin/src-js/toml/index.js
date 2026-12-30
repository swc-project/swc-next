import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { getBinding } from "../load-binding.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import {
  applyRange,
  getRangeNodes,
  requestedRange,
  sourceParser,
} from "../range.js";
import { withLocation } from "../result.js";
import { formatTomlDoc } from "./format.js";

const astFormat = "SWCFMT_TOML";

export const languages = [
  {
    name: "TOML",
    parsers: ["swc-toml"],
    extensions: [".toml"],
    vscodeLanguageIds: ["toml"],
  },
];

export const options = {
  bracketSpacing: common.bracketSpacing,
  singleQuote: common.singleQuote,
};

export const parsers = {
  "swc-toml": {
    astFormat,
    ...sourceParser({ type: astFormat }),
    // TOML and YAML use the same leading hash comments for file pragmas.
    ...parserPragmas("yaml"),
    // Prettier can reset endOfLine to "lf" before printing a selection.
    preprocess(source, options) {
      if (options.endOfLine === "cr") {
        throw new RangeError("TOML requires LF or CRLF line endings");
      }
      return source;
    },
  },
};

export const printers = {
  [astFormat]: {
    print({ node }, options) {
      const range = options[requestedRange];
      const binding = getBinding();
      const source = range?.source ?? node.source;
      try {
        const buffer = formatTomlDoc(binding, source, options, range);
        const { doc, labelData } = decodeDoc(buffer, options);
        const bounds = range && decodeRangeRecord(labelData, source.length);
        return applyRange(doc, bounds, options);
      } catch (error) {
        throw withLocation(error, source, /\r\n?|\n/u);
      }
    },
    getRangeNodes,
    getVisitorKeys: () => [],
    massageAstNode: () => true,
    insertPragma: pragmaInserter("yaml"),
  },
};
