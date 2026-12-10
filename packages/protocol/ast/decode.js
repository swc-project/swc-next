import { decodeJs } from "./decode-js.js";
import { decodeTs } from "./decode-ts.js";

export { decodeJs, decodeTs };

const FLAGS_OFFSET = 32;
const LANG_SHIFT = 2;

function readFlagsByte(buffer) {
  if (buffer instanceof Uint8Array) return buffer[FLAGS_OFFSET];
  const arrayBuffer = buffer instanceof ArrayBuffer ? buffer : buffer.buffer;
  return new Uint8Array(arrayBuffer, (buffer.byteOffset ?? 0) + FLAGS_OFFSET, 1)[0];
}

export function decode(buffer, source, options) {
  const lang = (readFlagsByte(buffer) >> LANG_SHIFT) & 7;
  return lang === 1 || lang === 3 || lang === 4
    ? decodeTs(buffer, source, options)
    : decodeJs(buffer, source, options);
}
