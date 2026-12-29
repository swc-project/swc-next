import { documentBuffer } from "../result.js";

const dialects = ["css", "postcss", "scss", "less"];

function inferDialect(filepath) {
  if (filepath === undefined) return "css";
  if (typeof filepath !== "string")
    throw new TypeError("filepath must be a string");
  const dot = filepath.lastIndexOf(".");
  if (dot < 0) return "css";
  const extension = filepath.slice(dot + 1).toLowerCase();
  if (extension === "scss" || extension === "less") return extension;
  return extension === "pcss" || extension === "postcss" ? "postcss" : "css";
}

export function formatCssDoc(binding, source, options, range) {
  const {
    dialect = inferDialect(options.filepath),
    singleQuote = false,
    trailingCommas = "all",
    includeEmbeds = true,
  } = options;
  const mode = dialects.indexOf(dialect);
  if (mode < 0) throw new TypeError("invalid stylesheet dialect");
  if (typeof singleQuote !== "boolean")
    throw new TypeError("singleQuote must be a boolean");
  if (!["all", "es5", "none"].includes(trailingCommas))
    throw new TypeError("invalid trailingCommas");
  if (typeof includeEmbeds !== "boolean")
    throw new TypeError("includeEmbeds must be a boolean");
  const args = [
    source,
    mode,
    singleQuote,
    trailingCommas !== "none",
    includeEmbeds,
  ];
  const result = range
    ? binding.formatCssRangeDocBufferSync(...args, range.start, range.end)
    : binding.formatCssDocBufferSync(...args, options.styleBlock === true);
  return documentBuffer(result, source);
}
