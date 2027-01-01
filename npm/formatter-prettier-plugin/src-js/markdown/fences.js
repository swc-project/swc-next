import { builders, utils } from "prettier/doc";
import { decodeDoc } from "../decode.js";
import {
  documentEnding,
  guestOptions,
  printsCompleteDocument,
  resolveEmbeddedLanguage,
} from "../embedded-language.js";
import { longestRun } from "../marker-run.js";

function validateModule({ program }) {
  if (
    program.body.some(
      ({ type }) =>
        ![
          "ImportDeclaration",
          "ExportNamedDeclaration",
          "ExportDefaultDeclaration",
          "ExportAllDeclaration",
        ].includes(type),
    )
  )
    throw new SyntaxError("Expected an import or export declaration");
}

export async function embedBlock(block, options, textToDoc) {
  if (block.mdx) {
    const mixed = block.language === "mdx-jsx-text";
    const jsx = mixed || block.language === "mdx-jsx";
    try {
      const doc = await textToDoc(
        jsx ? `<$>${block.body}</$>` : block.body,
        guestOptions(options, {
          parser: jsx ? "__js_expression" : "babel",
          rootMarker: jsx ? "mdx" : undefined,
          __onHtmlBindingRoot: jsx ? undefined : validateModule,
        }),
      );
      if (!jsx) return doc;
      // Preserve forced group breaks while keeping JSX text on its logical line.
      const primary = utils.mapDoc(doc, (part) => {
        if (
          !mixed ||
          part.type !== "group" ||
          part.break ||
          !part.expandedStates
        )
          return restoreContainerPrefix(part);
        const { expandedStates, ...group } = part;
        return group;
      });
      if (!mixed) return primary;
      // At the MDX root, a fill separator next to an expanded child must
      // break even at unlimited width. Leave nested JSX whitespace alone.
      if (primary.type === "fill") {
        const { parts } = primary;
        let previous = false;
        for (let i = 0; i < parts.length; i += 2) {
          const current =
            typeof parts[i] !== "string" && utils.willBreak(parts[i]);
          const line = parts[i - 1];
          if ((previous || current) && line?.type === "line" && !line.hard)
            parts[i - 1] = builders.hardline;
          previous = current;
        }
      }
      return utils.removeLines(primary);
    } catch {
      // A partial tag or prose starting with "import" retains its source.
      return;
    }
  }
  const child = resolveEmbeddedLanguage(block.language, options.plugins);
  if (!child) return;

  try {
    // YAML needs the physical last LF for block chomping. Fragment parsers
    // expect the Markdown AST value without that LF.
    const complete = printsCompleteDocument(child.parser);
    const yaml = child.parser === "yaml";
    const source =
      complete || yaml ? block.body : block.body.replace(/\n$/u, "");
    const doc = await textToDoc(source, guestOptions(options, child));
    const ending = yaml ? documentEnding(doc) : "text";
    if (ending === undefined) return;
    const hasSeparator = ending === "line";
    // The first label is the opening delimiter. Its default text supplies
    // both the marker and minimum length for the two matching delimiters.
    const { doc: template } = decodeDoc(block.template, options, [
      "delimiter",
      "body",
    ]);
    let replacements;
    return utils.mapDoc(template, (part) => {
      if (part.type !== "label") return part;
      replacements ??= prepareFence(
        doc,
        part.contents,
        block,
        complete || hasSeparator,
      );
      if (part.label === "delimiter") return replacements.delimiter;
      return hasSeparator
        ? replacements.body
        : [replacements.body, part.contents];
    });
  } catch {
    // The parent label already contains the logical source fallback.
    return undefined;
  }
}

// Guest printers can emit raw newlines or reset to the enclosing root.
// A literal line inside dedentToRoot still needs the container's margin.
function restoreContainerPrefix(part) {
  if (typeof part === "string")
    return part.includes("\n") ? utils.replaceEndOfLine(part) : part;
  if (part.type === "align" && part.n === Number.NEGATIVE_INFINITY)
    return builders.dedentToRoot(builders.markAsRoot(part.contents));
  return part;
}

function prepareFence(doc, minimum, block, keepLastLine) {
  const marker = minimum[0];
  let hasMarker = false;
  let hasTrim = false;
  let body = utils.mapDoc(doc, (part) => {
    if (typeof part === "string") hasMarker ||= part.includes(marker);
    hasTrim ||= part.type === "trim";
    if (part.type === "align" && typeof part.n === "string")
      hasMarker ||= part.n.includes(marker);
    return restoreContainerPrefix(part);
  });
  const length = hasMarker ? longestRun(body, marker, hasTrim) + 1 : 0;
  // An external printer may reuse a marker-only fragment exponentially.
  if (!Number.isFinite(length) || length > block.body.length + 1024)
    throw new RangeError("Excessive Markdown fence length");
  if (block.blankLines === "preserve") {
    body = preserveBlankLines(body);
  } else if (block.blankLines === "trim" && !keepLastLine) {
    // The template closes with a literal line. Trim the last row of
    // Prettier fragments, but keep significant whitespace in complete documents.
    body = [body, builders.trim];
  }
  return {
    body,
    delimiter: length > minimum.length ? marker.repeat(length) : minimum,
  };
}

// Ordinary hardlines trim the host prefix on blank rows. Keep the current
// indentation before text and only the fence root before a second line break.
function preserveBlankLines(doc) {
  const rootLine = builders.literallineWithoutBreakParent;
  const currentLine = builders.markAsRoot(rootLine);
  const lines = new Set([rootLine, currentLine]);
  const blank = new Map([
    [rootLine, rootLine],
    [currentLine, rootLine],
  ]);
  return utils.mapDoc(doc, (part) => {
    if (part.type === "line" && part.hard)
      return part.literal ? rootLine : currentLine;
    if (part.type === "align" && blank.has(part.contents)) {
      const contents = blank.get(part.contents);
      if (lines.has(part.contents)) {
        lines.add(part);
        blank.set(part, contents);
      } else blank.set(part, { ...part, contents });
    }
    if (!Array.isArray(part)) return part;
    let previous = -1;
    for (let i = 0; i < part.length; i++) {
      const next = part[i];
      if (next.type === "break-parent" || next === "") continue;
      if (previous >= 0 && (lines.has(next) || next.type === "trim")) {
        const replacement = blank.get(part[previous]);
        if (replacement) {
          part[previous] = replacement;
          if (next.type === "trim") part[i] = "";
        }
      }
      previous = i;
    }
    // Keep an alternate trailing line for a following sibling. A shared
    // guest fragment may be followed by text elsewhere in the document.
    const last = part[previous];
    if (blank.has(last)) {
      if (previous === 0 && lines.has(last)) lines.add(part);
      const copy = part.slice();
      copy[previous] = blank.get(last);
      blank.set(part, copy);
    }
    return part;
  });
}
