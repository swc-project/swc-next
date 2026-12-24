import { builders, utils } from "prettier/doc";
import { requestedRange } from "../range.js";
import { frontMatterCloser } from "../markdown/front-matter.js";
import { interpolationSlot } from "./templates.js";

const {
  align,
  dedentToRoot,
  group,
  hardline,
  indent,
  join,
  label,
  line,
  literalline,
  softline,
} = builders;
const escapeCooked = (text) =>
  text.replace(/([\\`]|\$\{)/gu, "\\$1").replaceAll("\r", "\\r");
const mapStrings = (doc, map) =>
  utils.mapDoc(doc, (part) => (typeof part === "string" ? map(part) : part));

function withMarkers(quasis, value, marker) {
  return quasis
    .map((quasi, i) => (i ? marker(i - 1) + quasi[value] : quasi[value]))
    .join("");
}

function markInterpolations(doc, pattern, text) {
  return mapStrings(doc, (part) => {
    const pieces = [];
    let start = 0;
    for (const match of part.matchAll(pattern)) {
      pieces.push(
        utils.replaceEndOfLine(text(part.slice(start, match.index))),
        interpolationSlot(Number(match[1])),
      );
      start = match.index + match[0].length;
    }
    if (!pieces.length) return text(part);
    pieces.push(utils.replaceEndOfLine(text(part.slice(start))));
    return pieces;
  });
}

// An opaque at-rule owns its semicolon and consumes a preceding ignore
// directive. Use a comment for standalone lines without a terminator.
function cssMarkers(quasis) {
  let boundary = true;
  return (index) => {
    let left = quasis[index].raw.trimEnd();
    while (left.endsWith("*/")) {
      const start = left.lastIndexOf("/*", left.length - 2);
      if (start < 0) break;
      left = left.slice(0, start).trimEnd();
    }
    const after = quasis[index + 1].raw;
    const start = /[;{}]$/u.test(left) || (boundary && !left);
    boundary = start && after.length > 0 && /^[ \t]*(?:[\r\n]|$)/u.test(after);
    if (start && after.trimStart().startsWith(";"))
      return `@\uE001${index}\uE001`;
    return boundary ? `/*\uE001${index}*/` : `\uE000${index}\uE001`;
  };
}

function css({ quasis }, options) {
  const swc = options.plugins.some((plugin) => plugin.parsers?.["swc-scss"]);
  // Keep CSS identifiers intact across holes. The SWC guest treats these
  // private-use characters as part of an identifier, including after a number.
  if (
    swc
      ? quasis.some(({ raw }) => /[\\\uE000\uE001]/u.test(raw))
      : quasis.length > 1 &&
        quasis.some(({ raw }) => raw.includes("@prettier-placeholder-"))
  )
    return;
  const source = withMarkers(
    quasis,
    "raw",
    swc ? cssMarkers(quasis) : (i) => `@prettier-placeholder-${i}-id`,
  );
  const marker = swc
    ? /(?:\uE000|(?:\/\*|@)\uE001)(\d+)(?:\uE001|\*\/)/gu
    : /@prettier-placeholder-(\d+)-id/gu;
  return async (textToDoc) => {
    const doc = await textToDoc(source, {
      parser: swc ? "swc-scss" : "scss",
      __swcCssTemplate: swc,
      [requestedRange]: undefined,
    });
    const body =
      quasis.length === 1 ? doc : markInterpolations(doc, marker, (s) => s);
    return ["`", indent([hardline, body]), softline, "`"];
  };
}

function prettierHtmlMarker(quasis, start) {
  // Prettier uses uint32 IDs when an HTML <script> contains its own HTML embed.
  // Keep the recognized numeric marker syntax and give the outer JS host a disjoint range.
  let id = 0x1_0000_0000 + start;
  if (quasis.length > 1) {
    const used = new Set();
    for (const { cooked } of quasis) {
      for (const match of cooked.matchAll(
        /PRETTIER_HTML_PLACEHOLDER_\d+_(\d+)_IN_JS/gu,
      ))
        used.add(match[1]);
    }
    while (used.has(String(id))) id++;
  }
  return (i) => `PRETTIER_HTML_PLACEHOLDER_${i}_${id}_IN_JS`;
}

function html({ language, quasis, start }, options) {
  const swc = options.plugins.some(
    (plugin) => plugin.parsers?.[`swc-${language}`],
  );
  // SWC keeps substitutions opaque across nested language boundaries.
  if (swc && quasis.some(({ cooked }) => /[\uE000\uE001]/u.test(cooked)))
    return;
  const marker = swc
    ? (i) => `\uE000${i}\uE001`
    : prettierHtmlMarker(quasis, start);
  const pattern = new RegExp(marker("(\\d+)"), "gu");
  const source = withMarkers(quasis, "cooked", marker);
  return async (textToDoc) => {
    let multiple = false;
    const doc = await textToDoc(source, {
      parser: swc ? `swc-${language}` : language,
      __swcMarkupTemplate: swc
        ? (hasSiblings) => {
            multiple = hasSiblings;
          }
        : undefined,
      [requestedRange]: undefined,
      __onHtmlRoot(root) {
        multiple = root.children.length > 1;
      },
    });
    const escape = (s) => {
      const escaped = escapeCooked(s);
      return options.__embeddedInHtml
        ? escaped.replace(/<\/(?=script\b)/giu, "<\\/")
        : escaped;
    };
    const content = group(
      quasis.length === 1
        ? mapStrings(doc, escape)
        : markInterpolations(doc, pattern, escape),
    );
    // Restore only the whitespace trimmed by the guest. Non-breaking
    // spaces, for example, are part of the SWC fragment itself.
    const leading = (swc ? /^[\t\n\f\r ]/u : /^\s/u).test(source) ? " " : "";
    const trailing = (swc ? /[\t\n\f\r ]$/u : /\s$/u).test(source) ? " " : "";
    const boundary =
      options.htmlWhitespaceSensitivity === "ignore"
        ? hardline
        : leading && trailing
          ? line
          : null;
    if (boundary)
      return group(["`", indent([boundary, content]), boundary, "`"]);
    return label(
      { hug: false },
      group([
        "`",
        leading,
        multiple ? indent(content) : content,
        trailing,
        "`",
      ]),
    );
  };
}

function graphqlComments(lines) {
  const parts = [];
  let blank = false;
  for (const line of lines) {
    const comment = line.trim();
    if (comment) {
      if (blank && parts.length) parts.push("");
      parts.push(comment);
    }
    blank = !comment;
  }
  if (parts.length) return join(hardline, parts);
}

function graphql({ quasis }, options) {
  const parser = options.plugins.some(
    (plugin) => plugin.parsers?.["swc-graphql"],
  )
    ? "swc-graphql"
    : "graphql";
  return async (textToDoc) => {
    const parts = [];
    for (const [index, { cooked }] of quasis.entries()) {
      const last = index === quasis.length - 1;
      const lines = cooked.split("\n");
      if (!last && /#[^\n\r]*$/u.test(lines.at(-1))) return;
      const doc = lines.every((s) => /^\s*(?:#[^\n\r]*)?$/u.test(s))
        ? graphqlComments(lines)
        : await textToDoc(cooked, { parser, [requestedRange]: undefined });
      const leading = lines.length > 2 && !lines[0].trim() && !lines[1].trim();
      const trailing =
        lines.length > 2 && !lines.at(-1).trim() && !lines.at(-2).trim();
      if (index && leading && (doc || !last)) parts.push("");
      if (doc) {
        parts.push(mapStrings(doc, escapeCooked));
        if (!last && trailing) parts.push("");
      }
      if (!last) parts.push(interpolationSlot(index));
    }
    return ["`", indent([hardline, join(hardline, parts)]), hardline, "`"];
  };
}

function markdown({ quasis, margin }) {
  const { raw, cooked } = quasis[0];
  // A tag can read raw escape spellings as well as its cooked Markdown.
  if (raw !== cooked && raw.replace(/\\([\\`]|\$\{)/gu, "$1") !== cooked)
    return;
  const lines = cooked.split("\n");
  const { prefix: indentation, fixed } = margin;
  // Check both sides of the margin. A second pass could strip residual
  // code indentation as a new template margin.
  const codeIndent = /^(?: {4}| {0,3}\t)/u;
  const indentedCode = (rows) =>
    rows.every((line) => !line.trim() || codeIndent.test(line));
  const sharedMargin = cooked.startsWith("\n") && codeIndent.test(indentation);
  if (indentation && !sharedMargin && indentedCode(lines)) return;
  const contentLines = indentation
    ? lines.map((line) =>
        line.startsWith(indentation) ? line.slice(indentation.length) : line,
      )
    : lines;
  if (indentedCode(contentLines)) return;
  const closer = frontMatterCloser(contentLines[0]);
  const frontMatter =
    closer &&
    contentLines.some((line, index) => index > 0 && closer.test(line));
  if ((indentation && frontMatter) || contentLines[0].startsWith("\uFEFF"))
    return;
  const source = indentation ? contentLines.join("\n") : cooked;
  return async (textToDoc) => {
    const doc = await textToDoc(source, {
      parser: "markdown",
      __inJsTemplate: true,
    });
    const content = mapStrings(doc, escapeCooked);
    if (frontMatter)
      return [
        "`",
        dedentToRoot(content),
        source.endsWith("\n") ? literalline : "",
        "`",
      ];
    if (indentation) {
      const body = [hardline, content];
      const aligned = fixed
        ? dedentToRoot(align(indentation, body))
        : indent(body);
      return ["`", aligned, hardline, "`"];
    }
    return ["`", literalline, dedentToRoot(content), softline, "`"];
  };
}

export function embedTemplate(site, options) {
  if (site.quasis.length === 1 && !site.quasis[0].raw.trim()) return "``";
  switch (site.language) {
    case "css":
      return css(site, options);
    case "html":
    case "angular":
      return html(site, options);
    case "graphql":
      return graphql(site, options);
    case "markdown":
      return markdown(site);
  }
}
