import { builders, utils } from "prettier/doc";
import { requestedRange } from "../range.js";
import { frontMatterCloser } from "../markdown/front-matter.js";
import { interpolationSlot } from "./templates.js";

const {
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

function css({ quasis }) {
  if (
    quasis.length > 1 &&
    quasis.some(({ raw }) => raw.includes("@prettier-placeholder-"))
  )
    return;
  const source = withMarkers(
    quasis,
    "raw",
    (i) => `@prettier-placeholder-${i}-id`,
  );
  return async (textToDoc) => {
    const doc = await textToDoc(source, { parser: "scss" });
    const body =
      quasis.length === 1
        ? doc
        : markInterpolations(doc, /@prettier-placeholder-(\d+)-id/gu, (s) => s);
    return ["`", indent([hardline, body]), softline, "`"];
  };
}

function html({ language, quasis, start }, options) {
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
  const marker = (i) => `PRETTIER_HTML_PLACEHOLDER_${i}_${id}_IN_JS`;
  const pattern = new RegExp(marker("(\\d+)"), "gu");
  const source = withMarkers(quasis, "cooked", marker);
  return async (textToDoc) => {
    let children = 0;
    const doc = await textToDoc(source, {
      parser: language,
      __onHtmlRoot(root) {
        children = root.children.length;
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
    const leading = /^\s/u.test(source) ? " " : "";
    const trailing = /\s$/u.test(source) ? " " : "";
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
        children > 1 ? indent(content) : content,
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
  const parser = options.plugins.some((plugin) => plugin.parsers?.["swc-graphql"])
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

function commonIndent(lines) {
  let indent;
  for (const line of lines) {
    if (!line.trim()) continue;
    if (indent === undefined) {
      indent = /^[\t ]*/u.exec(line)[0];
    } else {
      let width = 0;
      while (width < indent.length && indent[width] === line[width]) width++;
      indent = indent.slice(0, width);
    }
    if (!indent) break;
  }
  return indent ?? "";
}

function markdown({ quasis }) {
  const { raw, cooked } = quasis[0];
  // A tag can read raw escape spellings as well as its cooked Markdown.
  if (raw !== cooked && raw.replace(/\\([\\`]|\$\{)/gu, "$1") !== cooked)
    return;
  const lines = cooked.split("\n");
  const indentation = commonIndent(lines);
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
    if (indentation) return ["`", indent([hardline, content]), hardline, "`"];
    return ["`", literalline, dedentToRoot(content), softline, "`"];
  };
}

export function embedTemplate(site, options) {
  if (site.quasis.length === 1 && !site.quasis[0].raw.trim()) return "``";
  switch (site.language) {
    case "css":
      return css(site);
    case "html":
    case "angular":
      return html(site, options);
    case "graphql":
      return graphql(site, options);
    case "markdown":
      return markdown(site);
  }
}
