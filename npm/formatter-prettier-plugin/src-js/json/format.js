import { documentBuffer } from "../result.js";

export function formatJsonDoc(binding, source, jsonc, options, range) {
  const {
    bracketSpacing = true,
    objectWrap = "preserve",
    trailingCommas = "all",
  } = options;
  if (typeof bracketSpacing !== "boolean")
    throw new TypeError("bracketSpacing must be a boolean");
  if (objectWrap !== "preserve" && objectWrap !== "collapse")
    throw new TypeError("Invalid objectWrap");
  if (!["all", "es5", "none"].includes(trailingCommas))
    throw new TypeError("Invalid trailingCommas");

  const args = [
    source,
    jsonc,
    bracketSpacing,
    objectWrap === "preserve",
    trailingCommas !== "none",
  ];
  const result = range
    ? binding.formatJsonRangeDocBufferSync(...args, range.start, range.end)
    : binding.formatJsonDocBufferSync(...args);
  return documentBuffer(result, source);
}
