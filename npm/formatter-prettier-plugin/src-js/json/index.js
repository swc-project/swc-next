import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { documentBuffer, withLocation } from "../result.js";

const astFormat = "SWCFMT_JSON";

export const languages = [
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
};

function parser(jsonc) {
  return {
    astFormat,
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ type: astFormat, source, jsonc }),
  };
}

export const parsers = {
  "swc-json": parser(false),
  "swc-jsonc": parser(true),
};

export const printers = {
  [astFormat]: {
    async preprocess(node, options) {
      if (
        options.requirePragma ||
        options.insertPragma ||
        options.checkIgnorePragma
      ) {
        throw new Error("SWC JSON does not support pragma options");
      }
      const { formatJsonDocBufferSync } = await import("../binding.js");
      const { source, jsonc } = node;
      const result = formatJsonDocBufferSync(
        source,
        jsonc,
        options.bracketSpacing,
        options.objectWrap === "preserve",
        options.trailingComma !== "none",
      );
      try {
        const { doc } = decodeDoc(documentBuffer(result, source), options);
        return { ...node, doc };
      } catch (error) {
        throw withLocation(error, source, /\r\n?|\n/u);
      }
    },
    getVisitorKeys: () => [],
    massageAstNode: () => true,
    print: ({ node }) => node.doc,
  },
};
