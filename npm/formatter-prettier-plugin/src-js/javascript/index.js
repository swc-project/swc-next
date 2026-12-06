import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { getRangeNodes, printRange, requestedRange } from "../range.js";
import { decodeDoc } from "../decode.js";
import {
  decodeTemplates,
  formattedCallArguments,
  substituteTemplates,
} from "./templates.js";
import { embedTemplate } from "./embed.js";
import { formatDocument, formatJsDoc } from "./format.js";
import { toFormatterConfig } from "./options.js";
export { options } from "./options.js";

function sourceTypeForPath(path) {
  if (/\.(?:mjs|mts)$/iu.test(path)) return "module";
  if (/\.(?:cjs|cts)$/iu.test(path)) return "commonjs";
  return "unambiguous";
}

async function preprocess(node, options) {
  if (
    options.requirePragma ||
    options.insertPragma ||
    options.checkIgnorePragma
  ) {
    throw new Error("SWCFMT does not yet support pragma options");
  }
  const binding = await import("../binding.js");
  const { source: printableSource, lang } = node;
  const range = options[requestedRange];
  const source = range?.root.source ?? printableSource;
  const path = options.filepath ?? "";
  const declaration = lang === "ts" && /\.d\.(?:ts|mts|cts)$/iu.test(path);
  const parserOptions = {
    lang: declaration ? "dts" : lang,
    sourceType: sourceTypeForPath(path),
  };
  const config = toFormatterConfig(options);
  try {
    const includeEmbeds = options.embeddedLanguageFormatting !== "off";
    const buffer = range
      ? formatDocument(
          binding.formatJsRangeDocBufferSync,
          source,
          parserOptions,
          config,
          range.start,
          range.end,
          includeEmbeds,
        )
      : formatJsDoc(
          binding.formatJsDocBufferSync,
          source,
          parserOptions,
          config,
          includeEmbeds,
        );
    const { doc, labelData, fragments } = decodeDoc(buffer, options);
    const bounds =
      range && decodeRangeRecord(labelData.splice(-1), source.length);
    if (!labelData.length)
      return { ...node, doc, bounds, embeds: [], layouts: [] };
    const templates = decodeTemplates(labelData, fragments, source);
    const refineCalls = templates.layouts.some(
      (layout) => layout.callArgument !== undefined,
    )
      ? (offsets) => {
          const buffer = formatDocument(
            binding.formatJsTemplateCallDocBufferSync,
            source,
            parserOptions,
            config,
            range?.start ?? 0,
            range?.end ?? source.length,
            offsets,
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
    if (
      error instanceof SyntaxError &&
      Number.isInteger(error.start) &&
      Number.isInteger(error.end)
    ) {
      const location = (offset) => {
        const lines = source.slice(0, offset).split(/\r\n|[\n\r\u2028\u2029]/u);
        return { line: lines.length, column: lines.at(-1).length + 1 };
      };
      error.loc = { start: location(error.start), end: location(error.end) };
      const { line, column } = error.loc.start;
      error.message += ` (${line}:${column})`;
    }
    throw error;
  }
}

function parser(lang) {
  return {
    astFormat: "SWCFMT",
    locStart: (node) => node.start ?? 0,
    locEnd: (node) => node.end ?? node.source.length,
    parse: (source) => ({ type: "SWCFMT", source, lang }),
  };
}

export const parsers = {
  swc: parser("jsx"),
  "swc-ts": parser("ts"),
  "swc-tsx": parser("tsx"),
};

export const printers = {
  SWCFMT: {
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
          const offsets = formattedCallArguments(node.layouts, guests);
          if (offsets.length) {
            document = node.refineCalls(offsets);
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
      const requested = options[requestedRange];
      return requested
        ? printRange(
            requested.root.source,
            node.source.length,
            doc,
            node.bounds,
            options,
          )
        : doc;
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
