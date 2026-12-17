import { builders, printer, utils } from "prettier/doc";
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
    const printWidth = mixed ? 65535 : block.bodyWidth;
    const jsx = mixed || block.language === "mdx-jsx";
    try {
      const doc = await textToDoc(jsx ? `<$>${block.body}</$>` : block.body, {
        parser: jsx ? "__js_expression" : "babel",
        rootMarker: jsx ? "mdx" : undefined,
        __onHtmlBindingRoot: jsx ? undefined : validateModule,
        printWidth,
        [requestedRange]: undefined,
        __swcMarkdownEmbedDepth: depth + 1,
      });
      if (!mixed) return doc;
      // Keep JSX text on the same logical lines as in the native host.
      const { formatted } = printer.printDocToString(doc, {
        ...options,
        printWidth,
        endOfLine: "lf",
      });
      return utils.replaceEndOfLine(formatted);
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
      printWidth: block.bodyWidth ?? options.printWidth,
      // The guest formats its own source, independently of the Markdown selection.
      [requestedRange]: undefined,
      __swcMarkdownEmbedDepth: depth + 1,
    };
    let doc;
    if (
      options.parser === "swc-mdx" &&
      block.language === "jsx" &&
      source.trimStart().startsWith("<")
    ) {
      // Prettier suppresses the statement terminator for one JSX expression
      // only when it recognizes its parent parser.
      try {
        doc = await textToDoc(source, { ...config, parser: "__js_expression" });
      } catch {
        // A JSX fence may also contain a complete program.
      }
    }
    doc ??= await textToDoc(source, config);
    if (frontMatter) {
      // A guest can return either a fragment or a complete document with a
      // significant final newline, as in a YAML keep-chomped block scalar.
      const { formatted } = printer.printDocToString(doc, {
        ...options,
        endOfLine: "lf",
      });
      // textToDoc stripped the document's layout line. Earlier newlines
      // belong to the body, even when the last line is empty.
      return printFrontMatter(
        block,
        complete && formatted ? formatted + "\n" : formatted,
      );
    }
    // The first label is the opening delimiter. Its default text supplies
    // both the marker and minimum length for the two matching delimiters.
    const { doc: template } = decodeDoc(block.template, options, [
      "delimiter",
      "body",
    ]);
    // Prettier guests expect the fence's hardline to trim the last row.
    // The shared template uses a literal line to retain guest content.
    const body =
      block.blankLines === "trim" && !complete ? [doc, builders.trim] : doc;
    let replacements;
    return utils.mapDoc(template, (part) => {
      if (part.type !== "label") return part;
      replacements ??= prepareFence(body, part.contents, block, options);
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
  if (parts.at(-1) === "") parts.push(builders.trim);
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
