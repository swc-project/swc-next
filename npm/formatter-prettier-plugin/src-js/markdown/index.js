import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { embedsEnabled, printWithEmbeds } from "../embedded.js";
import { getBinding } from "../load-binding.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import { getRangeNodes, requestedRange, sourceParser } from "../range.js";
import { decodeDoc } from "../decode.js";
import { embedBlock } from "./fences.js";
import { decodeEmbeddedBlocks, formatMarkdownDocBuffer } from "./format.js";

const markdownBlocks = { decode: decodeEmbeddedBlocks, embed: embedBlock };
const astFormat = "SWCFMT_MARKDOWN";

function printMarkdown(node, options, textToDoc) {
  const binding = getBinding();
  const requested = options[requestedRange];
  const source = requested?.source ?? node.source;
  const config = {
    dialect: options.parser === "swc-mdx" ? "mdx" : "markdown",
    proseWrap: options.proseWrap,
    singleQuote: options.singleQuote,
    includeEmbeds: embedsEnabled(options),
  };
  const buffer = formatMarkdownDocBuffer(
    binding,
    source,
    config,
    requested,
    true,
  );
  const { doc, labelData } = decodeDoc(buffer, options);
  // Range buffers append the bounds after the embed labels.
  const range =
    requested && decodeRangeRecord(labelData.splice(-1), source.length);
  return printWithEmbeds(
    doc,
    labelData,
    source,
    options,
    textToDoc,
    range,
    markdownBlocks,
  );
}

export const languages = [
  {
    name: "Markdown",
    parsers: ["swc-markdown"],
    extensions: [
      ".md",
      ".markdown",
      ".mdown",
      ".mdwn",
      ".mkd",
      ".mkdn",
      ".mkdown",
      ".ronn",
    ],
    vscodeLanguageIds: ["markdown"],
  },
  {
    name: "MDX",
    parsers: ["swc-mdx"],
    extensions: [".mdx"],
    vscodeLanguageIds: ["mdx"],
  },
];

const parser = {
  astFormat,
  ...sourceParser({ type: astFormat }),
};

export const parsers = {
  "swc-markdown": { ...parser, ...parserPragmas("markdown") },
  "swc-mdx": { ...parser, ...parserPragmas("markdown", "mdx") },
};

export const printers = {
  [astFormat]: {
    insertPragma: pragmaInserter("markdown", "mdast"),
    getRangeNodes,
    getVisitorKeys: () => [],
    // TODO: Return a normalized Markdown AST for Prettier's --debug-check.
    massageAstNode: () => true,
    embed({ node }, options) {
      // Prettier calls this deferred printer instead of print when embedding is enabled.
      return (textToDoc) => printMarkdown(node, options, textToDoc);
    },
    print({ node }, options) {
      return printMarkdown(node, options);
    },
  },
};
