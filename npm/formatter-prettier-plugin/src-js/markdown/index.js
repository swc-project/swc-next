import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { printer, utils } from "prettier/doc";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import { getRangeNodes, printRange, requestedRange } from "../range.js";
import { decodeDoc } from "../decode.js";
import { decodeEmbeddedBlocks, formatMarkdownDocBuffer } from "./format.js";
import { embedBlock } from "./fences.js";

const astFormat = "SWCFMT_MARKDOWN";
const maxEmbedDepth = 8;

async function loadBinding(root) {
  root.binding = await import("../binding.js");
  return root;
}

function documentFor(node, options, requested = options[requestedRange]) {
  // Both print and embed use the same Doc. A range also spans two parser roots.
  const owner = requested ?? node;
  if (owner.document) return owner.document;
  const { binding } = node;
  const source = requested?.root.source ?? node.source;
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
  owner.document = { doc, range, embeds };
  return owner.document;
}

function printableRangeEnd(requested, options) {
  const { binding, source } = requested.root;
  if (!binding) return;
  const { doc, range } = documentFor(requested.root, options, requested);
  const trimmed = source.trimEnd().length;
  if (!range || range.end <= trimmed) return trimmed;

  // Markdown treats Unicode spaces as content. Prettier can splice them
  // back at EOF only if the formatted block still ends with those spaces.
  // A table or an unclosed fence can print a closing delimiter after them.
  const { formatted } = printer.printDocToString(doc, {
    ...options,
    endOfLine: "lf",
  });
  let end = range.end;
  let i = formatted.length;
  const printedEnd = formatted.trimEnd().length;
  while (end > trimmed && i > printedEnd) {
    if (source[end - 1] === formatted[i - 1]) {
      end--;
      i--;
    } else if (/[ \t\r\n]/u.test(source[end - 1])) {
      // Prettier can restore only a source suffix. Keep the original spacing
      // between significant characters when Markdown has reflowed it.
      end--;
    } else if (/[ \t\r\n]/u.test(formatted[i - 1])) {
      i--;
    } else {
      break;
    }
  }
  return end;
}

function printDocument(node, options, doc, range) {
  const requested = options[requestedRange];
  return requested
    ? printRange(requested.root.source, node.source.length, doc, range, options)
    : doc;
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
  locStart: () => 0,
  locEnd: (node) => node.source.length,
  parse(source, options = {}) {
    const root = { type: astFormat, source };
    if (options.rangeStart > 0 || options.rangeEnd < source.length) {
      // Markdown treats some trailing Unicode whitespace as content. Its
      // synchronous range hook may need a Doc before printer.preprocess.
      const tail = source.slice(source.trimEnd().length);
      if (/[^ \t\r\n]/u.test(tail)) return loadBinding(root);
    }
    return root;
  },
};

export const parsers = {
  "swc-markdown": { ...parser, ...parserPragmas("markdown") },
  "swc-mdx": { ...parser, ...parserPragmas("markdown", "mdx") },
};

export const printers = {
  [astFormat]: {
    insertPragma: pragmaInserter("markdown", "mdast"),
    preprocess: loadBinding,
    getVisitorKeys: () => [],
    // TODO: Return a normalized Markdown AST for Prettier's --debug-check.
    massageAstNode: () => true,
    getRangeNodes(startNodes, endNodes, options) {
      return getRangeNodes(startNodes, endNodes, options, printableRangeEnd);
    },
    embed({ node }, options) {
      const { doc, range, embeds } = documentFor(node, options);
      if (!embeds.length) return;
      return async (textToDoc) => {
        const embedded = [];
        for (const block of embeds) {
          embedded.push(await embedBlock(block, options, textToDoc));
        }
        const withEmbeds = utils.mapDoc(doc, (part) =>
          part.type === "label"
            ? (embedded[part.label] ?? part.contents)
            : part,
        );
        return printDocument(node, options, withEmbeds, range);
      };
    },
    print({ node }, options) {
      const { doc, range } = documentFor(node, options);
      return printDocument(node, options, doc, range);
    },
  },
};
