import { utf16Cursor } from "../positions.js";

const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const proseWrapModes = ["preserve", "always", "never"];
const lineEndings = ["lf", "crlf", "cr"];
const fenceBlankLines = ["unindented", "trim", "preserve"];
const invalidBlock = () => new Error("Invalid Markdown embedded block");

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
  // Blocks arrive in source order. Convert their UTF-8 ranges in one pass.
  const position = utf16Cursor(source);
  const sourcePosition = (byte) => {
    const offset = position(byte);
    if (offset === undefined) throw invalidBlock();
    return offset;
  };

  return records.map((bytes) => {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let offset = 0;
    const take = (length) => {
      const start = offset;
      offset += length;
      if (offset > bytes.length) throw invalidBlock();
      return start;
    };
    const word = () => view.getUint32(take(4), true);
    const text = () => {
      const start = take(word());
      return utf8.decode(bytes.subarray(start, offset));
    };

    const kind = word();
    const block = {
      start: sourcePosition(word()),
      end: sourcePosition(word()),
      language: text(),
      body: text(),
    };
    if (kind === 0) {
      block.meta = text() || undefined;
      const sourceInfo = text();
      if (sourceInfo) block.sourceInfo = sourceInfo;
      block.blankLines = fenceBlankLines[word()];
      if (!block.blankLines) throw invalidBlock();
      const start = take(word());
      if (start === offset) throw invalidBlock();
      block.template = bytes.subarray(start, offset);
    } else if (kind === 1) {
      block.opening = text();
      block.closing = text();
    } else if (kind === 2) {
      if (!["mdx-jsx", "mdx-jsx-text", "mdx-esm"].includes(block.language))
        throw invalidBlock();
      block.mdx = true;
    } else throw invalidBlock();
    if (offset !== bytes.length) throw invalidBlock();
    return block;
  });
}
