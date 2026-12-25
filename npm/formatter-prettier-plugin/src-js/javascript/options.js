import { options as javascriptOptions } from "prettier/plugins/estree";

// Prettier supplies validated, normalized options to the plugin.
export const options = javascriptOptions;

function sourceTypeForPath(path) {
  if (/\.(?:mjs|mts)$/iu.test(path)) return "module";
  if (/\.(?:cjs|cts)$/iu.test(path)) return "commonjs";
  return "unambiguous";
}

function typeScriptLanguage(path) {
  const start = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1;
  const name = path.slice(start);
  // Declaration names are case-sensitive. Prettier selects parsers by extension.
  if (name.endsWith(".ts") && name.includes(".d.")) return "dts";
  if (name.endsWith(".d.mts") || name.endsWith(".d.cts")) return "dts";
  if (/\.mts$/iu.test(name)) return "mts";
  if (/\.cts$/iu.test(name)) return "cts";
  return "ts";
}

export function toParserConfig(lang, filepath = "") {
  return {
    lang: lang === "ts" ? typeScriptLanguage(filepath) : lang,
    sourceType: sourceTypeForPath(filepath),
  };
}

export function toFormatterConfig(options) {
  return {
    lineWidth: options.printWidth,
    indentStyle: options.useTabs ? "tab" : "space",
    indentWidth: options.tabWidth,
    lineEnding: options.endOfLine,
    semicolons: options.semi ? "always" : "as-needed",
    quoteStyle: options.singleQuote ? "single" : "double",
    jsxQuoteStyle: options.jsxSingleQuote ? "single" : "double",
    quoteProperties: options.quoteProps,
    trailingCommas: options.trailingComma,
    arrowParentheses: options.arrowParens === "always" ? "always" : "as-needed",
    bracketSpacing: options.bracketSpacing,
    bracketSameLine: options.bracketSameLine || options.jsxBracketSameLine,
    singleAttributePerLine: options.singleAttributePerLine,
    objectWrap: options.objectWrap,
    experimentalOperatorPosition: options.experimentalOperatorPosition,
    experimentalTernaries: options.experimentalTernaries,
  };
}
