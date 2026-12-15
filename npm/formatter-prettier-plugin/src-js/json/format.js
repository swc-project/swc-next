import { documentBuffer } from "../result.js";

export const stringifyFilenames = [
  "package.json",
  "package-lock.json",
  "composer.json",
];

function filename(filepath) {
  if (filepath !== undefined && typeof filepath !== "string")
    throw new TypeError("filepath must be a string");
  return filepath?.split(/[/\\]/u).at(-1).toLowerCase() ?? "";
}

export function inferJsonParser(filepath) {
  const name = filename(filepath);
  if (stringifyFilenames.includes(name) || name.endsWith(".importmap"))
    return "json-stringify";
  if (name.endsWith(".jsonc")) return "jsonc";
  if (name.endsWith(".json")) return "json";
}

function sourceKind(lang, filepath) {
  if (lang === undefined) lang = inferJsonParser(filepath) ?? "json";
  switch (lang) {
    case "json":
      return 0;
    case "jsonc":
      return 1;
    case "json-stringify":
      return filename(filepath) === "package.json" ? 3 : 2;
    default:
      throw new TypeError("Invalid lang");
  }
}

export function formatJsonDoc(binding, source, lang, options, range) {
  const {
    bracketSpacing = true,
    objectWrap = "preserve",
    trailingCommas = "all",
    sortPackageJson = false,
  } = options;
  if (typeof bracketSpacing !== "boolean")
    throw new TypeError("bracketSpacing must be a boolean");
  if (objectWrap !== "preserve" && objectWrap !== "collapse")
    throw new TypeError("Invalid objectWrap");
  if (!["all", "es5", "none"].includes(trailingCommas))
    throw new TypeError("Invalid trailingCommas");

  if (typeof sortPackageJson !== "boolean")
    throw new TypeError("sortPackageJson must be a boolean");

  const args = [
    source,
    sourceKind(lang, options.filepath),
    bracketSpacing,
    objectWrap === "preserve",
    trailingCommas !== "none",
    sortPackageJson,
  ];
  const result = range
    ? binding.formatJsonRangeDocBufferSync(...args, range.start, range.end)
    : binding.formatJsonDocBufferSync(...args);
  return documentBuffer(result, source);
}
