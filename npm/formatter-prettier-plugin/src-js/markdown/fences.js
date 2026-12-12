import { builders, printer, utils } from "prettier/doc";
import { decodeDoc } from "../decode.js";
import { requestedRange } from "../range.js";
import { resolveEmbeddedLanguage } from "./embedded-language.js";
import { frontMatterCloser } from "./front-matter.js";

const noRun = { prefix: 0, suffix: 0, longest: 0, whole: 0, deferred: 0 };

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
    // A hardline trims blank rows, including any required container
    // prefixes. Print the guest at the available width before composing it
    // with literal lines in containers where those columns are significant.
    const body = block.literalWidth
      ? printer.printDocToString(doc, {
          ...options,
          printWidth: block.literalWidth,
          endOfLine: "lf",
        }).formatted
      : doc;
    // The first label is the opening delimiter. Its default text supplies
    // both the marker and minimum length for the two matching delimiters.
    const { doc: template } = decodeDoc(block.template, options, [
      "delimiter",
      "body",
    ]);
    let replacements;
    return utils.mapDoc(template, (part) => {
      if (part.type !== "label") return part;
      replacements ??= prepareFence(body, part.contents);
      return replacements[part.label];
    });
  } catch {
    // The parent label already contains the logical source fallback.
    return undefined;
  }
}

function prepareFence(doc, minimum) {
  const marker = minimum[0];
  let hasMarker = false;
  // Normalize the guest without fixing its line breaks. Check for the marker
  // in the same pass so ordinary code needs no additional traversal.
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
  if (!hasMarker) return { body, delimiter: minimum };
  const { longest, deferred } = describeFenceRuns(body, marker);
  const delimiter = marker.repeat(
    Math.max(minimum.length, longest + deferred + 1),
  );
  return { body, delimiter };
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

// A delimiter must be safe in every layout the enclosing document might choose.
// Summarize consecutive marker runs through both branches and adjacent strings,
// including split strings and layouts that emit nothing between them.
function describeFenceRuns(doc, marker) {
  const runs = new Map();
  const sequence = (parts) =>
    parts.reduce((left, part) => concatRuns(left, runs.get(part)), noRun);
  utils.traverseDoc(
    doc,
    (part) => !runs.has(part),
    (part) => {
      if (runs.has(part)) return;
      let run;
      if (typeof part === "string") {
        run = textRuns(part, marker);
      } else if (Array.isArray(part) || part.type === "fill") {
        run = sequence(Array.isArray(part) ? part : part.parts);
      } else if (part.type === "if-break") {
        run = alternateRuns(
          runs.get(part.breakContents),
          runs.get(part.flatContents),
        );
      } else if (part.type === "group" && part.expandedStates?.length) {
        run = part.expandedStates
          .map((state) => runs.get(state))
          .reduce(alternateRuns);
      } else if (part.type === "line") {
        run = part.hard ? { ...noRun, whole: -Infinity } : noRun;
      } else if (part.type === "line-suffix") {
        const suffix = runs.get(part.contents);
        // Only the leading run can extend the preceding text. Count that
        // prefix once, even when it is the longest run of the suffix.
        run = {
          ...noRun,
          longest: suffix.longest - suffix.prefix,
          deferred: suffix.prefix + suffix.deferred,
        };
      } else if (part.type === "align" && typeof part.n === "string") {
        const contents = runs.get(part.contents);
        const prefix = textRuns(part.n, marker);
        run = { ...contents, deferred: contents.deferred + prefix.longest };
      } else {
        run = runs.get(part.contents) ?? noRun;
      }
      runs.set(part, run);
    },
    true,
  );
  return runs.get(doc);
}

function textRuns(text, marker) {
  // A later trim may remove horizontal whitespace at a Doc boundary.
  let end = text.length;
  while (end && (text[end - 1] === " " || text[end - 1] === "\t")) end--;
  let prefix = 0;
  while (prefix < end && text[prefix] === marker) prefix++;
  let suffix = prefix;
  let longest = prefix;
  for (let index = prefix; index < end; index++) {
    suffix = text[index] === marker ? suffix + 1 : 0;
    longest = Math.max(longest, suffix);
  }
  return {
    ...noRun,
    prefix,
    suffix,
    longest,
    whole: prefix === end ? prefix : -Infinity,
  };
}

function concatRuns(left, right) {
  return {
    prefix: Math.max(left.prefix, left.whole + right.prefix),
    suffix: Math.max(right.suffix, right.whole + left.suffix),
    longest: Math.max(left.longest, right.longest, left.suffix + right.prefix),
    whole: left.whole + right.whole,
    deferred: left.deferred + right.deferred,
  };
}

function alternateRuns(first, second) {
  return {
    prefix: Math.max(first.prefix, second.prefix),
    suffix: Math.max(first.suffix, second.suffix),
    longest: Math.max(first.longest, second.longest),
    whole: Math.max(first.whole, second.whole),
    deferred: Math.max(first.deferred, second.deferred),
  };
}
