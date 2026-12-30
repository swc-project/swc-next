import { documentBuffer } from "../result.js";

export function formatTomlDoc(binding, source, options, range) {
  const { singleQuote = false, bracketSpacing = true } = options;
  if (typeof singleQuote !== "boolean")
    throw new TypeError("singleQuote must be a boolean");
  if (typeof bracketSpacing !== "boolean")
    throw new TypeError("bracketSpacing must be a boolean");
  const result = range
    ? binding.formatTomlRangeDocBufferSync(
        source,
        singleQuote,
        bracketSpacing,
        range.start,
        range.end,
      )
    : binding.formatTomlDocBufferSync(source, singleQuote, bracketSpacing);
  return documentBuffer(result, source);
}
