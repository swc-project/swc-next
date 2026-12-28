import { documentBuffer } from "../result.js";

export const proseWrapModes = ["preserve", "always", "never"];

export function formatYamlDoc(binding, source, options, range) {
  const {
    proseWrap = "preserve",
    singleQuote = false,
    bracketSpacing = true,
    trailingCommas = "all",
  } = options;
  const mode = proseWrapModes.indexOf(proseWrap);
  if (mode < 0) throw new TypeError("invalid YAML proseWrap");
  if (typeof singleQuote !== "boolean")
    throw new TypeError("singleQuote must be a boolean");
  if (typeof bracketSpacing !== "boolean")
    throw new TypeError("bracketSpacing must be a boolean");
  if (!["all", "es5", "none"].includes(trailingCommas))
    throw new TypeError("invalid trailingCommas");

  const args = [
    source,
    mode,
    singleQuote,
    bracketSpacing,
    trailingCommas !== "none",
  ];
  const result = range
    ? binding.formatYamlRangeDocBufferSync(...args, range.start, range.end)
    : binding.formatYamlDocBufferSync(...args);
  return documentBuffer(result, source);
}
