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
import { formatGraphqlDoc } from "./format.js";

const astFormat = "SWCFMT_GRAPHQL";

export const languages = [
  {
    name: "GraphQL",
    parsers: ["swc-graphql"],
    extensions: [".graphql", ".gql", ".graphqls"],
    vscodeLanguageIds: ["graphql"],
  },
];

export const options = {
  bracketSpacing: common.bracketSpacing,
};

export const parsers = {
  "swc-graphql": {
    astFormat,
    ...sourceParser({ type: astFormat }),
    ...parserPragmas("graphql"),
  },
};

export const printers = {
  [astFormat]: {
    print({ node }, options) {
      const range = options[requestedRange];
      const binding = getBinding();
      const source = range?.source ?? node.source;
      try {
        const buffer = formatGraphqlDoc(binding, source, options, range);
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
    insertPragma: pragmaInserter("graphql"),
  },
};
