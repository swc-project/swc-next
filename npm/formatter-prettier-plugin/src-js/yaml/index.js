import { builders } from "prettier/doc";
import { options as common } from "prettier/plugins/estree";
import { decodeDoc } from "../decode.js";
import { documentBuffer, withLocation } from "../result.js";

const astFormat = "SWCFMT_YAML";
const proseWrap = ["preserve", "always", "never"];
const configFiles = [".prettierrc", ".stylelintrc", ".lintstagedrc"];
const prettierMarkdownParsers = new Set(["markdown", "mdx", "remark"]);

export const languages = [
  {
    name: "YAML",
    parsers: ["swc-yaml"],
    extensions: [".yaml", ".yml"],
    filenames: configFiles,
    vscodeLanguageIds: [
      "yaml",
      "ansible",
      "dockercompose",
      "github-actions-workflow",
    ],
  },
];

export const options = {
  bracketSpacing: common.bracketSpacing,
  singleQuote: common.singleQuote,
  trailingComma: common.trailingComma,
  proseWrap: {
    type: "choice",
    category: "Common",
    default: "preserve",
    description: "How to wrap prose.",
    choices: proseWrap.map((value) => ({ value })),
  },
};

export const parsers = {
  "swc-yaml": {
    astFormat,
    locStart: () => 0,
    locEnd: (node) => node.source.length,
    parse: (source) => ({ type: astFormat, source }),
    hasPragma: (source) =>
      /^\s*#[^\S\n]*@(?:format|prettier)\s*?(?:\n|$)/u.test(source),
    hasIgnorePragma: (source) =>
      /^\s*#[^\S\n]*@no(?:format|prettier)\s*?(?:\n|$)/u.test(source),
  },
};

export const printers = {
  [astFormat]: {
    async preprocess(node) {
      return { ...node, binding: await import("../binding.js") };
    },
    getVisitorKeys: () => [],
    massageAstNode: () => true,
    insertPragma: (source) => "# @format\n\n" + source,
    embed({ node }, options) {
      // These extensionless configuration files prefer JSON when it parses.
      const name = options.filepath?.split(/[/\\]/u).at(-1);
      if (!configFiles.includes(name)) return;
      return async (textToDoc) => {
        const doc = await textToDoc(node.source, { parser: "json" });
        if (doc) return [doc, builders.hardline];
      };
    },
    print({ node }, options) {
      const { binding } = node;
      // Prettier's Markdown printers pass the logical code lines without
      // the LF before the closing fence. SWC Markdown sends the full body.
      const source = prettierMarkdownParsers.has(options.parentParser)
        ? node.source + "\n"
        : node.source;
      try {
        const result = binding.formatYamlDocBufferSync(
          source,
          options.tabWidth,
          proseWrap.indexOf(options.proseWrap),
          options.singleQuote,
          options.bracketSpacing,
          options.trailingComma !== "none",
        );
        return decodeDoc(documentBuffer(result, source), options).doc;
      } catch (error) {
        throw withLocation(error, source, /\r\n?|\n/u);
      }
    },
  },
};
