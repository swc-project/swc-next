import { builders, printer, utils } from "prettier/doc";
import { decodeDoc } from "../decode.js";
import { requestedRange } from "../range.js";
import { resolveEmbeddedLanguage } from "./embedded-language.js";
import { frontMatterCloser } from "./front-matter.js";

export async function embedBlock(block, options, textToDoc) {
  const depth = options.__swcMarkdownEmbedDepth ?? 0;
  const frontMatter = "opening" in block;
  if (frontMatter && !block.body) return printFrontMatter(block, "");
  const child =
    frontMatter && block.language === "yaml"
      ? { parser: "yaml" }
      : resolveEmbeddedLanguage(block.language, options.plugins);
  if (!child) return;

  try {
    const doc = await textToDoc(block.body, {
      ...child,
      printWidth: block.bodyWidth ?? options.printWidth,
      // The guest formats its own source, independently of the Markdown selection.
      [requestedRange]: undefined,
      __swcMarkdownEmbedDepth: depth + 1,
    });
    if (frontMatter) {
      // A guest can return either a fragment or a complete document with a
      // significant final newline, as in a YAML keep-chomped block scalar.
      const { formatted } = printer.printDocToString(doc, {
        ...options,
        endOfLine: "lf",
      });
      return printFrontMatter(block, formatted);
    }
    // The first label is the opening delimiter. Its default text supplies
    // both the marker and minimum length for the two matching delimiters.
    const { doc: template } = decodeDoc(block.template, options, [
      "delimiter",
      "body",
    ]);
    let replacements;
    return utils.mapDoc(template, (part) => {
      if (part.type !== "label") return part;
      replacements ??= prepareFence(doc, part.contents, block, options);
      return replacements[part.label];
    });
  } catch {
    // The parent label already contains the logical source fallback.
    return undefined;
  }
}

function prepareFence(doc, minimum, block, options) {
  const marker = minimum[0];
  // Check every candidate while normalizing the Doc for the enclosing fence.
  let hasMarker = false;
  const body = utils.mapDoc(doc, (part) => {
    if (typeof part === "string") {
      hasMarker ||= part.includes(marker);
      return part.includes("\n") ? utils.replaceEndOfLine(part) : part;
    }
    if (part.type !== "align") return part;
    if (typeof part.n === "string") hasMarker ||= part.n.includes(marker);
    // Restore the container prefix for literal lines after dedentToRoot.
    return part.n === Number.NEGATIVE_INFINITY
      ? builders.dedentToRoot(builders.markAsRoot(part.contents))
      : part;
  });
  if (!hasMarker && block.blankLines !== "preserve")
    return { body, delimiter: minimum };

  // One temporary space distinguishes trimmed rows from literal ones.
  // The parent supplies the real prefix after the guest is printed.
  const trim = block.blankLines === "trim";
  const projected = trim
    ? [" ", builders.align(" ", builders.markAsRoot(body))]
    : body;
  const { formatted } = printer.printDocToString(projected, {
    ...options,
    printWidth: block.bodyWidth + (trim ? 1 : 0),
    endOfLine: "lf",
  });
  let longest = 0;
  let run = 0;
  for (let i = 0; i < formatted.length; i++) {
    run = formatted[i] === marker ? run + 1 : 0;
    longest = Math.max(longest, run);
  }
  return {
    body: trim ? printedLines(formatted) : utils.replaceEndOfLine(formatted),
    delimiter: marker.repeat(Math.max(minimum.length, longest + 1)),
  };
}

function printedLines(formatted) {
  const parts = [];
  const lines = formatted.split("\n");
  for (const [index, line] of lines.entries()) {
    parts.push(line.startsWith(" ") ? line.slice(1) : line);
    if (index < lines.length - 1)
      parts.push(line ? builders.literalline : builders.hardline);
  }
  return parts;
}

function printFrontMatter(block, body) {
  // A guest may move a document marker to column zero, closing the host block.
  const closer = frontMatterCloser(block.opening);
  if (closer && body.split(/\r\n?|\n/u).some((line) => closer.test(line)))
    return;
  return builders.markAsRoot([
    block.opening,
    builders.hardline,
    utils.replaceEndOfLine(body),
    body && !body.endsWith("\n") ? builders.literalline : "",
    block.closing,
  ]);
}
