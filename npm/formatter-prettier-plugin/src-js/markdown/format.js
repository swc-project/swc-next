import { decodeBlocks, invalidBlock } from "../embedded-records.js";

const proseWrapModes = ["preserve", "always", "never"];
const lineEndings = ["lf", "crlf", "cr"];
const fenceBlankLines = ["unindented", "trim", "preserve", "trimLiteral"];

export function formatMarkdownDocBuffer(
  binding,
  source,
  options = {},
  range,
  deferEmbeds = false,
) {
  if (typeof source !== "string")
    throw new TypeError("source must be a string");
  const {
    proseWrap = "preserve",
    singleQuote = false,
    includeEmbeds = true,
    dialect = "markdown",
  } = options;
  const mode = proseWrapModes.indexOf(proseWrap);
  if (mode < 0) throw new TypeError("invalid Markdown proseWrap");
  if (typeof singleQuote !== "boolean") {
    throw new TypeError("singleQuote must be a boolean");
  }
  if (typeof includeEmbeds !== "boolean") {
    throw new TypeError("includeEmbeds must be a boolean");
  }
  if (dialect !== "markdown" && dialect !== "mdx") {
    throw new TypeError("invalid Markdown dialect");
  }
  const args = [source, mode, singleQuote, includeEmbeds, dialect === "mdx"];
  if (!range) return binding.formatMarkdownDocBufferSync(...args);

  const { lineEnding = "lf" } = options;
  const ending = lineEndings.indexOf(lineEnding);
  if (ending < 0) throw new TypeError("invalid Markdown lineEnding");
  return binding.formatMarkdownRangeDocBufferSync(
    ...args,
    range.start,
    range.end,
    deferEmbeds,
    ending,
  );
}

export function decodeEmbeddedBlocks(records, source) {
  return decodeBlocks(records, source, readMarkdownBlock);
}

function readMarkdownBlock(kind, block, reader) {
  if (kind === 0) {
    block.meta = reader.text() || undefined;
    const sourceInfo = reader.text();
    if (sourceInfo) block.sourceInfo = sourceInfo;
    block.blankLines = fenceBlankLines[reader.word()];
    if (!block.blankLines) throw invalidBlock();
    block.template = reader.data();
    if (!block.template.length) throw invalidBlock();
  } else if (kind === 2) {
    if (!["mdx-jsx", "mdx-jsx-text", "mdx-esm"].includes(block.language))
      throw invalidBlock();
    block.mdx = true;
  } else throw invalidBlock();
}
