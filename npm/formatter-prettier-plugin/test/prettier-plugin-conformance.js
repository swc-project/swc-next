import { readFile, readdir, writeFile } from "node:fs/promises";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import * as prettier from "prettier";
import * as graphql from "prettier/plugins/graphql";
import * as html from "prettier/plugins/html";
import * as markdownGuest from "prettier/plugins/markdown";
import * as postcss from "prettier/plugins/postcss";
import { printDocBufferSync } from "@swc-next/formatter";
import * as css from "@swc-next/formatter-prettier-plugin/css";
import * as plugin from "@swc-next/formatter-prettier-plugin/javascript";
import * as jsonPlugin from "@swc-next/formatter-prettier-plugin/json";
import * as markup from "@swc-next/formatter-prettier-plugin/markup";
import { encodeDoc, readDocument } from "@swc-next/protocol/document";
import {
  formatJsDocBufferSync,
  formatJsonDocBufferSync,
} from "../dist/binding.js";
import { formatJsDoc } from "../src-js/javascript/format.js";
import { toFormatterConfig } from "../src-js/javascript/options.js";
import { formatJsonDoc, inferJsonParser } from "../src-js/json/format.js";

const guestPlugins = [postcss, graphql, html, markdownGuest];
const swcPlugins = [plugin, css, markup, ...guestPlugins];

const workspace = fileURLToPath(new URL("../../../", import.meta.url));
const fixtureRoot = join(workspace, "crates/swc_formatter/tests/fixtures");

const reportFile = new URL(
  "./prettier-plugin-conformance.json",
  import.meta.url,
);

// Mirror the pinned Prettier host's input boundary, before the plugin parser.
// Resolve auto from the original text: normalization would discard that choice.
function normalizeInput(source, options = {}) {
  let endOfLine = options.endOfLine ?? "lf";
  if (endOfLine === "auto") {
    const cr = source.indexOf("\r");
    endOfLine = cr < 0 ? "lf" : source[cr + 1] === "\n" ? "crlf" : "cr";
  }
  return {
    source: source.replace(/^\uFEFF/u, "").replace(/\r\n?/gu, "\n"),
    options: { ...options, endOfLine },
  };
}

async function fixtureCases() {
  const entries = await readdir(fixtureRoot, {
    recursive: true,
    withFileTypes: true,
  });
  const paths = entries
    .filter(
      (entry) =>
        entry.isFile() &&
        entry.name !== "options.json" &&
        /\.(?:js|jsx|ts|tsx|mjs|cjs|mts|cts|jsonc?|importmap)$/u.test(
          entry.name,
        ),
    )
    .map((entry) => join(entry.parentPath, entry.name))
    .sort();
  const cache = new Map();
  async function optionSets(directory) {
    if (!cache.has(directory)) {
      let sets;
      try {
        sets = JSON.parse(
          await readFile(join(directory, "options.json"), "utf8"),
        );
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
        sets =
          directory === fixtureRoot
            ? [{}]
            : await optionSets(dirname(directory));
      }
      if (!Array.isArray(sets) || sets.length === 0) {
        throw new Error(`Expected formatter option sets in ${directory}`);
      }
      cache.set(directory, sets);
    }
    return cache.get(directory);
  }
  const cases = [];
  for (const filepath of paths) {
    const source = await readFile(filepath, "utf8");
    for (const options of await optionSets(dirname(filepath))) {
      cases.push({
        relative: relative(fixtureRoot, filepath).split(sep).join("/"),
        filepath,
        source,
        options,
      });
    }
  }
  if (cases.length === 0) {
    throw new Error(`No formatter fixtures found in ${fixtureRoot}`);
  }
  return cases;
}

function parserOptions(filepath) {
  const language = /\.d\.(?:ts|mts|cts)$/iu.test(filepath)
    ? "dts"
    : /\.tsx$/iu.test(filepath)
      ? "tsx"
      : /\.(?:ts|mts|cts)$/iu.test(filepath)
        ? "ts"
        : "jsx";
  const sourceType = /\.(?:mjs|mts)$/iu.test(filepath)
    ? "module"
    : /\.(?:cjs|cts)$/iu.test(filepath)
      ? "commonjs"
      : "unambiguous";
  return { lang: language, sourceType };
}

// Convert SWC fixture configuration only at the Prettier conformance boundary.
function prettierOptions(options) {
  const config = {
    lineWidth: 120,
    indentStyle: "tab",
    indentWidth: 2,
    lineEnding: "lf",
    semicolons: "always",
    quoteStyle: "double",
    jsxQuoteStyle: "double",
    quoteProperties: "as-needed",
    trailingCommas: "all",
    arrowParentheses: "always",
    bracketSpacing: true,
    bracketSameLine: false,
    singleAttributePerLine: false,
    objectWrap: "preserve",
    experimentalOperatorPosition: "end",
    experimentalTernaries: false,
    ...options,
  };
  return {
    printWidth: config.lineWidth,
    useTabs: config.indentStyle === "tab",
    tabWidth: config.indentWidth,
    endOfLine: config.lineEnding,
    semi: config.semicolons === "always",
    singleQuote: config.quoteStyle === "single",
    jsxSingleQuote: config.jsxQuoteStyle === "single",
    quoteProps: config.quoteProperties,
    trailingComma: config.trailingCommas,
    arrowParens: config.arrowParentheses === "always" ? "always" : "avoid",
    bracketSpacing: config.bracketSpacing,
    bracketSameLine: config.bracketSameLine,
    singleAttributePerLine: config.singleAttributePerLine,
    objectWrap: config.objectWrap,
    experimentalOperatorPosition: config.experimentalOperatorPosition,
    experimentalTernaries: config.experimentalTernaries,
  };
}

async function formatSwcWithSwcFormatter(
  source,
  filepath,
  options,
  jsonParser,
) {
  const normalized = normalizeInput(source, options);
  const config = toFormatterConfig(normalized.options);
  const bom = source.startsWith("\uFEFF") ? "\uFEFF" : "";
  if (jsonParser) {
    const buffer = formatJsonDoc(
      { formatJsonDocBufferSync },
      normalized.source,
      jsonParser,
      { ...config, filepath },
    );
    return bom + printDocBufferSync(buffer, config);
  }
  let buffer = formatJsDoc(
    formatJsDocBufferSync,
    normalized.source,
    parserOptions(filepath),
    config,
    true,
  );
  if (readDocument(buffer).labelData.length) {
    // Both printers receive the CSS guest and the complete Rust interpolations.
    const doc = await prettier.__debug.printToDoc(normalized.source, {
      ...normalized.options,
      filepath,
      plugins: swcPlugins,
    });
    buffer = encodeDoc(doc).buffer;
  }
  return bom + printDocBufferSync(buffer, config);
}

async function format(formatter) {
  try {
    return { output: await formatter() };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { error: message.split("\n")[0] };
  }
}

function recordDifference(comparison, fixture, options, outputs) {
  const [left, right] = Object.values(outputs);
  if (
    left.error === undefined &&
    right.error === undefined &&
    left.output === right.output
  )
    return;

  const difference = Object.keys(options).length > 0 ? { options } : {};
  for (const [name, { output, error }] of Object.entries(outputs)) {
    if (error !== undefined) difference[`${name}Error`] = error;
    else difference[name] = output;
  }
  (comparison[fixture] ??= []).push(difference);
}

const printerComparison = {};
const pluginComparison = {};
for (const { relative, filepath, source, options } of await fixtureCases()) {
  const prettierConfig = prettierOptions(options);
  const jsonParser = inferJsonParser(filepath);
  const swcWithSwcFormatter = await format(() =>
    formatSwcWithSwcFormatter(source, filepath, prettierConfig, jsonParser),
  );
  const swcWithPrettierFormatter = await format(() =>
    prettier.format(source, {
      ...prettierConfig,
      filepath,
      ...(jsonParser
        ? { parser: `swc-${jsonParser}`, plugins: [jsonPlugin] }
        : { plugins: swcPlugins }),
    }),
  );
  const parser =
    jsonParser ??
    (/\.(?:ts|tsx|mts|cts)$/iu.test(filepath) ? "typescript" : "babel");
  const prettierWithPrettierFormatter = await format(() =>
    prettier.format(source, {
      ...prettierConfig,
      filepath,
      parser,
      plugins: guestPlugins,
    }),
  );

  // Keep SWC document construction fixed and compare the two printers.
  recordDifference(printerComparison, relative, options, {
    swcFormatter: swcWithSwcFormatter,
    prettierFormatter: swcWithPrettierFormatter,
  });
  // Keep the Prettier printer fixed and compare the two language formatters.
  recordDifference(pluginComparison, relative, options, {
    swcPlugin: swcWithPrettierFormatter,
    prettierNative: prettierWithPrettierFormatter,
  });
}
const report = {
  "SWC plugin + SWC formatter vs SWC plugin + Prettier formatter":
    printerComparison,
  "SWC plugin + Prettier formatter vs native Prettier + Prettier formatter":
    pluginComparison,
};
await writeFile(reportFile, JSON.stringify(report, null, 2) + "\n");
console.log("Updated test/prettier-plugin-conformance.json");
