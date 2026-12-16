import { documentBuffer } from "../result.js";

export function formatGraphqlDoc(binding, source, options, range) {
  const { bracketSpacing = true } = options;
  if (typeof bracketSpacing !== "boolean")
    throw new TypeError("bracketSpacing must be a boolean");
  const result = range
    ? binding.formatGraphqlRangeDocBufferSync(
        source,
        bracketSpacing,
        range.start,
        range.end,
      )
    : binding.formatGraphqlDocBufferSync(source, bracketSpacing);
  return documentBuffer(result, source);
}
