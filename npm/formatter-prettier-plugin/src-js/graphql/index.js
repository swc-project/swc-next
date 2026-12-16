import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { getRangeNodes, printRange, requestedRange } from "../range.js";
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
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ type: astFormat, source }),
    hasPragma: (source) =>
      /^\s*#[^\S\n]*@(?:format|prettier)\s*(?:\n|$)/u.test(source),
    hasIgnorePragma: (source) =>
      /^\s*#[^\S\n]*@no(?:format|prettier)\s*(?:\n|$)/u.test(source),
  },
};

export const printers = {
  [astFormat]: {
    async preprocess(node, options) {
      const binding = await import("../binding.js");
      const range = options[requestedRange];
      const source = range?.root.source ?? node.source;
      try {
        const buffer = formatGraphqlDoc(binding, source, options, range);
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
    insertPragma: (source) => "# @format\n\n" + source,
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
