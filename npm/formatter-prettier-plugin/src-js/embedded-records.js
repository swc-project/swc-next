import { utf16Cursor } from "./positions.js";

const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
export const invalidBlock = () => new Error("Invalid Markdown embedded block");

// All label records start with a kind, two byte offsets, a language and a body.
// Only the producer knows the extra fields of its own block kinds.
class BlockReader {
  constructor(bytes) {
    this.bytes = bytes;
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    this.offset = 0;
  }

  take(length) {
    const start = this.offset;
    this.offset += length;
    if (this.offset > this.bytes.length) throw invalidBlock();
    return start;
  }

  word() {
    return this.view.getUint32(this.take(4), true);
  }

  data() {
    const start = this.take(this.word());
    return this.bytes.subarray(start, this.offset);
  }

  text() {
    return utf8.decode(this.data());
  }
}

export function decodeBlocks(records, source, readOther) {
  // Blocks arrive in source order. Convert their UTF-8 ranges in one pass.
  const position = utf16Cursor(source);
  const sourcePosition = (byte) => {
    const offset = position(byte);
    if (offset === undefined) throw invalidBlock();
    return offset;
  };

  return records.map((bytes) => {
    const reader = new BlockReader(bytes);
    const kind = reader.word();
    const block = {
      start: sourcePosition(reader.word()),
      end: sourcePosition(reader.word()),
      language: reader.text(),
      body: reader.text(),
    };
    if (kind === 1) {
      block.opening = reader.text();
      block.closing = reader.text();
    } else if (readOther) {
      readOther(kind, block, reader);
    } else throw invalidBlock();
    if (reader.offset !== bytes.length) throw invalidBlock();
    return block;
  });
}
