import { encodeFormatterConfig } from "@swc-next/protocol/formatter";
import { documentBuffer } from "../result.js";

const dialects = ["html", "vue", "angular", "astro", "svelte", "xml"];
const whitespaceModes = ["css", "strict", "ignore"];

export const xmlExtensions = [
  ".xml",
  ".xht",
  ".xhtml",
  ".svg",
  ".xsl",
  ".xslt",
  ".xsd",
  ".atom",
  ".rss",
  ".mathml",
  ".mml",
];

function inferDialect(filepath) {
  if (filepath === undefined) return "html";
  if (typeof filepath !== "string")
    throw new TypeError("filepath must be a string");
  const name = filepath.toLowerCase();
  if (name.endsWith(".component.html")) return "angular";
  const extension = name.slice(name.lastIndexOf("."));
  if (xmlExtensions.includes(extension)) return "xml";
  if ([".vue", ".svelte", ".astro"].includes(extension))
    return extension.slice(1);
  return "html";
}

export function formatMarkupDoc(binding, source, options, range) {
  const {
    dialect = inferDialect(options.filepath),
    htmlWhitespaceSensitivity = "css",
    vueIndentScriptAndStyle = false,
    includeEmbeds = true,
    lineWidth = 80,
    indentStyle = "space",
  } = options;
  const mode = dialects.indexOf(dialect);
  const whitespace = whitespaceModes.indexOf(htmlWhitespaceSensitivity);
  if (mode < 0) throw new TypeError("invalid markup dialect");
  if (whitespace < 0) throw new TypeError("invalid htmlWhitespaceSensitivity");
  if (typeof vueIndentScriptAndStyle !== "boolean")
    throw new TypeError("vueIndentScriptAndStyle must be a boolean");
  if (typeof includeEmbeds !== "boolean")
    throw new TypeError("includeEmbeds must be a boolean");

  const args = [
    source,
    mode,
    whitespace,
    vueIndentScriptAndStyle,
    includeEmbeds,
    encodeFormatterConfig({ ...options, lineWidth, indentStyle }),
  ];
  const result = range
    ? binding.formatMarkupRangeDocBufferSync(...args, range.start, range.end)
    : binding.formatMarkupDocBufferSync(...args, options.template === true);
  return documentBuffer(result, source);
}
