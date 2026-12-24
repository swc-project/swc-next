import { decodeRangeRecord } from "@swc-next/protocol/formatter";
import { options as htmlOptions } from "prettier/plugins/html";
import { decodeDoc } from "../decode.js";
import {
  options as jsOptions,
  toFormatterConfig,
} from "../javascript/options.js";
import { parserPragmas, pragmaInserter } from "../pragma.js";
import { getRangeNodes, printRange, requestedRange } from "../range.js";
import { formatMarkupDoc, xmlExtensions } from "./format.js";

// The compound extension takes precedence over ordinary HTML.
export const languages = [
  {
    name: "Angular",
    parsers: ["swc-angular"],
    extensions: [".component.html"],
    aliases: ["angular-html"],
  },
  {
    name: "HTML",
    parsers: ["swc-html"],
    extensions: [".html", ".htm"],
    vscodeLanguageIds: ["html"],
  },
  {
    name: "Vue",
    parsers: ["swc-vue"],
    extensions: [".vue"],
    vscodeLanguageIds: ["vue"],
  },
  {
    name: "Astro",
    parsers: ["swc-astro"],
    extensions: [".astro"],
    vscodeLanguageIds: ["astro"],
  },
  {
    name: "Svelte",
    parsers: ["swc-svelte"],
    extensions: [".svelte"],
    vscodeLanguageIds: ["svelte"],
  },
  {
    name: "XML",
    parsers: ["swc-xml"],
    extensions: xmlExtensions,
    vscodeLanguageIds: ["xml"],
  },
];

export const options = { ...jsOptions, ...htmlOptions };

function parser(dialect, astFormat = "SWCFMT_MARKUP") {
  return {
    astFormat,
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ type: astFormat, source, dialect }),
  };
}

function htmlParser(dialect) {
  return {
    ...parser(dialect, "SWCFMT_HTML"),
    ...parserPragmas("html", dialect),
  };
}

export const parsers = {
  "swc-html": htmlParser("html"),
  "swc-vue": htmlParser("vue"),
  "swc-angular": htmlParser("angular"),
  "swc-astro": parser("astro"),
  "swc-svelte": {
    ...parser("svelte"),
    // Svelte recognizes file pragmas only in a leading HTML comment.
    hasPragma: (text) => /^\s*<!--\s*@(format|prettier)\W/u.test(text),
  },
  "swc-xml": parser("xml"),
};

const printer = {
  async preprocess(node, options) {
    const binding = await import("../binding.js");
    const range = options[requestedRange];
    const source = range?.root.source ?? node.source;
    const buffer = formatMarkupDoc(
      binding,
      source,
      {
        ...toFormatterConfig(options),
        dialect: node.dialect,
        htmlWhitespaceSensitivity: options.htmlWhitespaceSensitivity,
        vueIndentScriptAndStyle: options.vueIndentScriptAndStyle,
        template: !!options.__swcMarkupTemplate,
        includeEmbeds: options.embeddedLanguageFormatting !== "off",
      },
      range,
    );
    const { doc, labelData } = decodeDoc(buffer, options);
    options.__swcMarkupTemplate?.(labelData[0][0] === 1);
    const bounds = range && decodeRangeRecord(labelData, source.length);
    return { ...node, doc, bounds };
  },
  getRangeNodes,
  getVisitorKeys: () => [],
  massageAstNode: () => true,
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
};

// Only the three built-in HTML parsers share Prettier's insertion policy.
export const printers = {
  SWCFMT_HTML: { ...printer, insertPragma: pragmaInserter("html") },
  SWCFMT_MARKUP: printer,
};
