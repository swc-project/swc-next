import { encodeTs } from "./encode-ts.js";

export { encodeJs } from "./encode-js.js";
export { encodeTs, encodeTs as encode };

const HEADER_FLAGS_OFFSET = 32;
const HEADER_LANG_SHIFT = 2;
const HEADER_LANG_MASK = 7 << HEADER_LANG_SHIFT;
const MAX_JOIN_CACHE_BYTES = 16 * 1024 * 1024;
let joinBuffer = new Uint8Array(0);

function preserveHeaderLang(incoming, outgoingHeader) {
  const incomingLang =
    (incoming[HEADER_FLAGS_OFFSET] & HEADER_LANG_MASK) >> HEADER_LANG_SHIFT;
  const outByte = outgoingHeader[HEADER_FLAGS_OFFSET];
  const outIsTs = ((outByte & HEADER_LANG_MASK) >> HEADER_LANG_SHIFT) === 1;
  let lang = incomingLang;
  if (outIsTs) {
    if (lang === 0) lang = 1;
    else if (lang === 2) lang = 3;
  }
  outgoingHeader[HEADER_FLAGS_OFFSET] =
    (outByte & ~HEADER_LANG_MASK) | (lang << HEADER_LANG_SHIFT);
}

/**
 * Encode an ESTree Program into a single contiguous little-endian AST transfer
 * buffer backed by reusable scratch storage. Consume synchronously before the
 * next call.
 */
export function encodeBuffer(program, options) {
  const [header, spans, kinds, flags, payloads, extra, strings] = encodeTs(program, options);
  const incoming = options?.incomingBuffer;
  if (incoming !== undefined) {
    preserveHeaderLang(incoming, header);
  }
  const prePayloadLen = header.length + spans.length + kinds.length + flags.length;
  const payloadStart = (prePayloadLen + 7) & ~7;
  const contentEnd = payloadStart + payloads.length + extra.length + strings.length;
  const totalLength = (contentEnd + 3) & ~3;
  let bytes;
  if (totalLength <= MAX_JOIN_CACHE_BYTES) {
    if (joinBuffer.length < totalLength) {
      let next = joinBuffer.length || 4096;
      while (next < totalLength) next *= 2;
      joinBuffer = new Uint8Array(Math.min(next, MAX_JOIN_CACHE_BYTES));
    }
    bytes = joinBuffer.subarray(0, totalLength);
  } else {
    bytes = new Uint8Array(totalLength);
  }
  let offset = 0;
  bytes.set(header, offset);
  offset += header.length;
  bytes.set(spans, offset);
  offset += spans.length;
  bytes.set(kinds, offset);
  offset += kinds.length;
  bytes.set(flags, offset);
  offset += flags.length;
  if (offset < payloadStart) bytes.fill(0, offset, payloadStart);
  offset = payloadStart;
  bytes.set(payloads, offset);
  offset += payloads.length;
  bytes.set(extra, offset);
  offset += extra.length;
  bytes.set(strings, offset);
  offset += strings.length;
  if (offset < totalLength) bytes.fill(0, offset, totalLength);
  return bytes;
}
