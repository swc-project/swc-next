// Internal bridge option word; this API and format do not follow semver.
// Keep in sync with crates/swc/src/js/parser.rs.

export function encodeParserConfig(options) {
  if (options === undefined || options === null) return 0;
  if (typeof options !== "object" || Array.isArray(options)) {
    throw new TypeError("options must be an object");
  }

  let value = 1;
  const { sourceType, lang, preserveParens, comments, semanticErrors } = options;

  if (sourceType !== undefined && sourceType !== null) {
    if (sourceType === "module") value |= 1 << 1;
    else if (sourceType === "script") value |= 2 << 1;
    else if (sourceType === "commonjs") value |= 3 << 1;
    else if (sourceType === "unambiguous") value |= 4 << 1;
    else {
      throw new TypeError(
        "sourceType must be one of: module, script, commonjs, unambiguous",
      );
    }
  }

  if (lang !== undefined && lang !== null) {
    if (lang === "js") value |= 1 << 4;
    else if (lang === "ts") value |= 2 << 4;
    else if (lang === "jsx") value |= 3 << 4;
    else if (lang === "tsx") value |= 4 << 4;
    else if (lang === "dts") value |= 5 << 4;
    else {
      throw new TypeError("lang must be one of: js, ts, jsx, tsx, dts");
    }
  }

  if (preserveParens !== undefined && preserveParens !== null) {
    if (typeof preserveParens !== "boolean") {
      throw new TypeError("preserveParens must be a boolean");
    }
    value |= (preserveParens ? 2 : 1) << 7;
  }

  if (comments !== undefined && comments !== null) {
    if (comments === "all") value |= 1 << 9;
    else if (comments === "none") value |= 2 << 9;
    else {
      throw new TypeError("comments must be one of: all, none");
    }
  }

  if (semanticErrors !== undefined && semanticErrors !== null) {
    if (typeof semanticErrors !== "boolean") {
      throw new TypeError("semanticErrors must be a boolean");
    }
    value |= (semanticErrors ? 2 : 1) << 11;
  }

  return value >>> 0;
}
