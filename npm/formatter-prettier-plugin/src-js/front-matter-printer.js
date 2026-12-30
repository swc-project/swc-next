import { builders, utils } from "prettier/doc";
import {
  guestOptions,
  printsCompleteDocument,
  resolveEmbeddedLanguage,
} from "./embedded-language.js";
import { acceptsDocumentEnd, hasFrontMatterPrefix } from "./front-matter.js";
import { longestRun } from "./marker-run.js";
import { requestedRange } from "./range.js";

// Only whole files can have a deferred header. Rust validates the complete
// header and supplies its original text as the label's fallback.
export function frontMatterPrinter(render) {
  return {
    embed({ node }, options) {
      if (
        options[requestedRange] ||
        options.__swcCssTemplate ||
        options.__swcMarkupTemplate
      )
        return;
      if (!hasFrontMatterPrefix(node.source)) return;
      return (textToDoc) => render(node, options, textToDoc);
    },
    print({ node }, options) {
      return render(node, options);
    },
  };
}

export async function embedFrontMatter(block, options, textToDoc) {
  const child =
    block.language === "yaml"
      ? {
          parser: options.plugins.some((plugin) => plugin.parsers?.["swc-yaml"])
            ? "swc-yaml"
            : "yaml",
        }
      : resolveEmbeddedLanguage(block.language, options.plugins);
  if (!child) return;
  if (!block.body) return printFrontMatter(block, "");

  try {
    const doc = await textToDoc(block.body, guestOptions(options, child));
    return printFrontMatter(block, doc, printsCompleteDocument(child.parser));
  } catch {
    // The label contains the original header if the guest declines it.
    return undefined;
  }
}

function printFrontMatter(block, body, complete) {
  const delimiter = block.opening.slice(0, 3);
  const dots = acceptsDocumentEnd(delimiter, block.language);
  let unsafe = false;
  let endsInMarker = false;
  let endsInDot = false;
  let hasTrim = false;
  const doc = utils.replaceEndOfLine(body);
  const last = utils.mapDoc(doc, (part) => {
    const text = part.type === "align" ? part.n : part;
    if (typeof text === "string") {
      unsafe ||= text.includes(delimiter) || (dots && text.includes("..."));
      endsInMarker ||= text.endsWith(delimiter[0]);
      endsInDot ||= text.endsWith(".");
    }
    if (typeof part === "string") return part ? "text" : "";
    hasTrim ||= part.type === "trim";
    if (Array.isArray(part)) return part.findLast(Boolean) ?? "";
    if (part.type === "fill") return part.parts.findLast(Boolean) ?? "";
    if (part.type === "line") return part.hard ? "line" : "text";
    if (part.type === "if-break")
      return part.breakContents === "text"
        ? "text"
        : part.flatContents || part.breakContents;
    return part.contents ?? "";
  });
  // A split marker needs an exposed end. A trim can expose one later.
  if (unsafe) return;
  if ((endsInMarker || hasTrim) && longestRun(doc, delimiter[0], hasTrim) >= 3)
    return;
  if (dots && (endsInDot || hasTrim) && longestRun(doc, ".", hasTrim) >= 3)
    return;
  // textToDoc strips the layout line from a complete SWC document.
  // A Prettier guest can retain it inside the alignment of a YAML scalar.
  return [
    block.opening,
    builders.hardline,
    doc,
    last && (complete || last !== "line") ? builders.literalline : "",
    block.closing,
  ];
}
