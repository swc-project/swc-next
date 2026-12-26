import { builders, utils } from "prettier/doc";
import { decodeDoc } from "../decode.js";
import { requestedRange } from "../range.js";
import { resolveEmbeddedLanguage } from "./embedded-language.js";
import { frontMatterCloser } from "./front-matter.js";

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
  const depth = options.__swcMarkdownEmbedDepth ?? 0;
  if (block.mdx) {
    const mixed = block.language === "mdx-jsx-text";
    const jsx = mixed || block.language === "mdx-jsx";
    try {
      const doc = await textToDoc(jsx ? `<$>${block.body}</$>` : block.body, {
        parser: jsx ? "__js_expression" : "babel",
        rootMarker: jsx ? "mdx" : undefined,
        __onHtmlBindingRoot: jsx ? undefined : validateModule,
        [requestedRange]: undefined,
        __swcMarkdownEmbedDepth: depth + 1,
      });
      if (!mixed) return doc;
      // Preserve forced group breaks while keeping JSX text on its logical line.
      const primary = utils.mapDoc(doc, (part) => {
        if (part.type !== "group" || part.break || !part.expandedStates)
          return part;
        const { expandedStates, ...group } = part;
        return group;
      });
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
  const frontMatter = "opening" in block;
  if (frontMatter && !block.body) return printFrontMatter(block, "");
  const child =
    frontMatter && block.language === "yaml"
      ? {
          parser: options.plugins.some((plugin) => plugin.parsers?.["swc-yaml"])
            ? "swc-yaml"
            : "yaml",
        }
      : resolveEmbeddedLanguage(block.language, options.plugins);
  if (!child) return;

  try {
    // SWC YAML formats a complete document. Prettier fence parsers expect
    // the Markdown AST value without its last physical line terminator.
    const complete = child.parser === "swc-yaml";
    const source =
      frontMatter || complete ? block.body : block.body.replace(/\n$/u, "");
    const config = {
      ...child,
      // The guest formats its own source, independently of the Markdown selection.
      [requestedRange]: undefined,
      __swcMarkdownEmbedDepth: depth + 1,
    };
    const doc = await textToDoc(source, config);
    if (frontMatter) return printFrontMatter(block, doc, complete);
    // The first label is the opening delimiter. Its default text supplies
    // both the marker and minimum length for the two matching delimiters.
    const { doc: template } = decodeDoc(block.template, options, [
      "delimiter",
      "body",
    ]);
    let replacements;
    return utils.mapDoc(template, (part) => {
      if (part.type !== "label") return part;
      replacements ??= prepareFence(doc, part.contents, block, complete);
      return replacements[part.label];
    });
  } catch {
    // The parent label already contains the logical source fallback.
    return undefined;
  }
}

function prepareFence(doc, minimum, block, complete) {
  const marker = minimum[0];
  let hasMarker = false;
  let hasTrim = false;
  let body = utils.mapDoc(doc, (part) => {
    if (typeof part === "string") {
      hasMarker ||= part.includes(marker);
      return part.includes("\n") ? utils.replaceEndOfLine(part) : part;
    }
    hasTrim ||= part.type === "trim";
    if (part.type !== "align") return part;
    if (typeof part.n === "string") hasMarker ||= part.n.includes(marker);
    // Restore the container prefix for literal lines after dedentToRoot.
    return part.n === Number.NEGATIVE_INFINITY
      ? builders.dedentToRoot(builders.markAsRoot(part.contents))
      : part;
  });
  const length = hasMarker ? longestRun(body, marker, hasTrim) + 1 : 0;
  // An external printer may reuse a marker-only fragment exponentially.
  if (!Number.isFinite(length) || length > block.body.length + 1024)
    throw new RangeError("Excessive Markdown fence length");
  if (block.blankLines === "preserve") {
    body = preserveBlankLines(body);
  } else if (block.blankLines === "trim" && !complete) {
    // The template closes with a literal line. Trim the last row of
    // Prettier fragments, but keep significant whitespace in complete YAML.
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

// A run can cross text boundaries and omitted soft lines. A whole run
// connects both neighbours only if one alternative consists solely of markers.
const empty = { start: 0, end: 0, whole: 0, longest: 0, extra: 0 };
const separator = { ...empty, whole: -Infinity };

function concat(a, b) {
  return {
    start: Math.max(a.start, a.whole + b.start),
    end: Math.max(b.end, b.whole + a.end),
    whole: a.whole + b.whole,
    longest: Math.max(a.longest, b.longest, a.end + b.start),
    extra: a.extra + b.extra,
  };
}

function choice(a, b) {
  return {
    start: Math.max(a.start, b.start),
    end: Math.max(a.end, b.end),
    whole: Math.max(a.whole, b.whole),
    longest: Math.max(a.longest, b.longest),
    extra: Math.max(a.extra, b.extra),
  };
}

function longestRun(doc, marker, hasTrim, fragmentsOnly = false) {
  function text(value) {
    // A later trim can remove intervening spaces, including a flat line.
    if (hasTrim) value = value.trimEnd();
    if (!value) return empty;
    if (!value.includes(marker)) return separator;
    let start = 0;
    let end = 0;
    let longest = 0;
    for (let i = 0; i < value.length; i++) {
      end = value[i] === marker ? end + 1 : 0;
      if (end === i + 1) start = end;
      longest = Math.max(longest, end);
    }
    // A front matter closer must occupy a line by itself. Exclude
    // delimiters within quoted scalars or other non-marker text.
    if (fragmentsOnly && start !== value.trimEnd().length) return separator;
    return {
      start,
      end,
      whole: end === value.length ? end : -Infinity,
      longest,
      extra: 0,
    };
  }

  // mapDoc visits shared fragments only once, including all expanded states.
  const runs = utils.mapDoc(doc, (part) => {
    if (typeof part === "string") return text(part);
    if (Array.isArray(part)) return part.reduce(concat, empty);
    if (part.type === "fill") return part.parts.reduce(concat, empty);
    if (part.type === "line")
      return (part.soft || hasTrim) && !part.hard ? empty : separator;
    if (part.type === "if-break") {
      const either = choice(part.breakContents, part.flatContents);
      // A named group might never be bound in the selected layout.
      return part.groupId == null ? either : choice(either, empty);
    }
    if (part.expandedStates) return part.expandedStates.reduce(choice);
    if (part.type === "indent-if-break") return choice(part.contents, empty);
    // Suffixes and indentation can land next to different text. Reserve
    // only their exposed ends in addition to the longest internal run.
    const suffix = part.type === "line-suffix";
    if (suffix || (part.type === "align" && typeof part.n === "string")) {
      const edge = suffix ? part.contents : text(part.n);
      const base = suffix ? empty : part.contents;
      const exposed = suffix ? edge.start : edge.end;
      return {
        ...base,
        longest: Math.max(base.longest, edge.longest - exposed),
        extra: base.extra + edge.extra + exposed,
      };
    }
    return part.contents ?? empty;
  });
  return runs.longest + runs.extra;
}

function printFrontMatter(block, body, complete) {
  // A guest may move a document marker to column zero in any layout.
  const closer = frontMatterCloser(block.opening);
  let unsafe = false;
  let hasTrim = false;
  const fragments = new Set();
  const doc = utils.replaceEndOfLine(body);
  const last = utils.mapDoc(doc, (part) => {
    if (typeof part === "string") {
      unsafe ||= closer?.test(part);
      if (/^(?:-{1,2}|\+{1,2}|\.{1,2})[ \t]*$/u.test(part))
        fragments.add(part[0]);
      return part ? "text" : "";
    }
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
  if (unsafe) return;
  // Plugins may split a closing delimiter over adjacent text nodes.
  for (const marker of fragments) {
    if (
      closer?.test(marker.repeat(3)) &&
      longestRun(doc, marker, hasTrim, true) >= 3
    )
      return;
  }
  // textToDoc strips the layout line from a complete SWC document.
  // A Prettier guest can retain it inside the alignment of a YAML scalar.
  return builders.markAsRoot([
    block.opening,
    builders.hardline,
    doc,
    last && (complete || last !== "line") ? builders.literalline : "",
    block.closing,
  ]);
}
