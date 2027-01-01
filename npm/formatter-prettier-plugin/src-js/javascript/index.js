import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { printers as estreePrinters } from "prettier/plugins/estree";
import { getBinding } from "../load-binding.js";
import { parserPragmas } from "../pragma.js";
import {
  applyRange,
  getRangeNodes,
  requestedRange,
  sourceParser,
} from "../range.js";
import { decodeDoc } from "../decode.js";
import { withLocation } from "../result.js";
import {
  decodeTemplates,
  templateCallLayouts,
  substituteTemplates,
} from "./templates.js";
import { embedTemplate } from "./embed.js";
import { formatDocument, formatJsDoc } from "./format.js";
import { toDocConfig, toParserConfig } from "./options.js";
export { options } from "./options.js";

function preprocess(node, options) {
  const range = options[requestedRange];
  const binding = getBinding();
  const source = range?.source ?? node.source;
  const parserOptions = toParserConfig(node.lang, options.filepath);
  const config = toDocConfig(options);
  try {
    const includeEmbeds = options.embeddedLanguageFormatting !== "off";
    // Prettier identifies the enclosing plugin by its parser name.
    const codeFence = /markdown|mdx/iu.test(options.parentParser ?? "");
    const buffer = range
      ? formatDocument(
          binding.formatJsRangeDocBufferSync,
          source,
          parserOptions,
          config,
          range.start,
          range.end,
          includeEmbeds,
          codeFence,
        )
      : formatJsDoc(
          binding.formatJsDocBufferSync,
          source,
          parserOptions,
          config,
          includeEmbeds,
          codeFence,
        );
    const { doc, labelData, fragments } = decodeDoc(buffer, options);
    const bounds =
      range && decodeRangeRecord(labelData.splice(-1), source.length);
    if (!labelData.length)
      return { ...node, doc, bounds, embeds: [], layouts: [] };
    const templates = decodeTemplates(labelData, fragments, source);
    const refineCalls = templates.layouts.some(
      ({ call }) => call?.releaseCallee || call?.sourceBreak !== undefined,
    )
      ? (decisions) => {
          const buffer = formatDocument(
            binding.formatJsTemplateCallDocBufferSync,
            source,
            parserOptions,
            config,
            range?.start ?? 0,
            range?.end ?? source.length,
            decisions,
            codeFence,
          );
          const { doc, labelData, fragments } = decodeDoc(buffer, options);
          decodeRangeRecord(labelData.splice(-1), source.length);
          return { doc, ...decodeTemplates(labelData, fragments, source) };
        }
      : undefined;
    return {
      ...node,
      doc,
      bounds,
      ...templates,
      refineCalls,
    };
  } catch (error) {
    throw withLocation(error, source, /\r\n|[\n\r\u2028\u2029]/u);
  }
}

function parser(lang) {
  return {
    astFormat: "SWCFMT",
    ...parserPragmas("babel"),
    ...sourceParser({ type: "SWCFMT", lang }),
  };
}

export const parsers = {
  swc: parser("jsx"),
  "swc-ts": parser("ts"),
  "swc-tsx": parser("tsx"),
};

export const printers = {
  SWCFMT: {
    insertPragma: estreePrinters.estree.insertPragma,
    // Prettier needs the template nodes before it visits embedded languages.
    preprocess,
    getVisitorKeys: (node) => (node.embeds?.length ? ["embeds"] : []),
    embed({ node }, options) {
      if (node.type === "embedded-template")
        return embedTemplate(node, options);
    },
    print(path, options, print) {
      const { node } = path;
      if (node.type !== "SWCFMT") return "";
      let doc = node.doc;
      if (node.embeds.length) {
        let guests = path.map(print, "embeds");
        let document = node;
        if (node.refineCalls) {
          const decisions = templateCallLayouts(node.layouts, guests);
          if (decisions) {
            document = node.refineCalls(decisions);
            const byStart = new Map(
              node.embeds.map(({ start }, i) => [start, guests[i]]),
            );
            guests = document.embeds.map(({ start }) => byStart.get(start));
          }
        }
        doc = substituteTemplates(
          document.doc,
          document.layouts,
          guests,
          options,
        );
      }
      return applyRange(doc, node.bounds, options);
    },
    // TODO: Return a normalized ESTree program for Prettier's --debug-check.
    massageAstNode: () => true,
    getRangeNodes,
  },
};

export const languages = [
  {
    name: "JavaScript",
    parsers: ["swc"],
    extensions: [".js", ".jsx", ".mjs", ".cjs"],
    vscodeLanguageIds: ["javascript", "javascriptreact"],
  },
  {
    name: "TypeScript",
    parsers: ["swc-ts"],
    extensions: [".ts", ".mts", ".cts"],
    vscodeLanguageIds: ["typescript"],
  },
  {
    name: "TSX",
    parsers: ["swc-tsx"],
    extensions: [".tsx"],
    vscodeLanguageIds: ["typescriptreact"],
  },
];
