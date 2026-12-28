import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { utils } from "prettier/doc";
import { getBinding } from "../load-binding.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import {
  applyRange,
  getRangeNodes,
  requestedRange,
  sourceParser,
} from "../range.js";
import { decodeDoc } from "../decode.js";
import { decodeEmbeddedBlocks, formatMarkdownDocBuffer } from "./format.js";
import { embedBlock } from "./fences.js";

const astFormat = "SWCFMT_MARKDOWN";
const maxEmbedDepth = 8;

function printMarkdown(node, options, textToDoc) {
  const binding = getBinding();
  const requested = options[requestedRange];
  const source = requested?.source ?? node.source;
  const config = {
    dialect: options.parser === "swc-mdx" ? "mdx" : "markdown",
    proseWrap: options.proseWrap,
    singleQuote: options.singleQuote,
    lineWidth: options.printWidth,
    indentWidth: options.tabWidth,
    indentStyle: options.useTabs ? "tab" : "space",
    lineEnding: requested ? "lf" : options.endOfLine,
    includeEmbeds:
      options.embeddedLanguageFormatting !== "off" &&
      (options.__swcMarkdownEmbedDepth ?? 0) < maxEmbedDepth,
  };
  const buffer = requested
    ? formatMarkdownDocBuffer(
        binding.formatMarkdownRangeDocBufferSync,
        source,
        config,
        requested.start,
        requested.end,
        true,
      )
    : formatMarkdownDocBuffer(
        binding.formatMarkdownDocBufferSync,
        source,
        config,
      );
  const { doc, labelData } = decodeDoc(buffer, options);
  // Range buffers append the bounds after the embed labels.
  const range =
    requested && decodeRangeRecord(labelData.splice(-1), source.length);
  const embeds = decodeEmbeddedBlocks(labelData, source);
  if (!textToDoc || !embeds.length) return applyRange(doc, range, options);
  return printWithEmbeds(doc, range, embeds, options, textToDoc);
}

async function printWithEmbeds(doc, range, embeds, options, textToDoc) {
  const embedded = [];
  for (const block of embeds) {
    embedded.push(await embedBlock(block, options, textToDoc));
  }
  const withEmbeds = utils.mapDoc(doc, (part) =>
    part.type === "label" ? (embedded[part.label] ?? part.contents) : part,
  );
  return applyRange(withEmbeds, range, options);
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
