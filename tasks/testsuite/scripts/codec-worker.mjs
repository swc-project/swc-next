// Persistent Node worker for Rust-driven AST codec round-trip conformance.
//
// Binary framing on stdin/stdout (little-endian):
//   Request : [bufLen: u32][sourceLen: u32][incomingBuffer: bufLen][sourceUtf8: sourceLen]
//   Response: [status: u8][payloadLen: u32][payload: payloadLen]
//             status 0 = encoded AST transfer buffer, status 1 = UTF-8 error message.

import { decode } from "../../../packages/protocol/ast/decode.js";
import { encode, encodeBuffer } from "../../../packages/protocol/ast/encode.js";
import { createRoundtripMetadata } from "../../../packages/protocol/ast/roundtrip.js";

// Keep stdout reserved exclusively for binary protocol frames.
console.log = console.error;
console.info = console.error;

const textDecoder = new TextDecoder();
const textEncoder = new TextEncoder();

function encodeStandalone(program) {
  const [header, spans, kinds, flags, payloads, extra, strings] = encode(program);
  const flagPadding = Buffer.alloc((8 - ((kinds.byteLength + flags.byteLength) % 8)) % 8);
  const stringPadding = Buffer.alloc((4 - (strings.byteLength % 4)) % 4);
  // Copy reusable encoder storage before the next encode overwrites it.
  const buffer = Buffer.concat([
    header, spans, kinds, flags, flagPadding, payloads, extra, strings, stringPadding,
  ]);
  // Decoder source-backed fields use original source spans. Keep encoded strings
  // in the pool so their offsets are independent of the original source text.
  buffer.writeUInt32LE(strings.byteLength, 8);
  buffer.writeUInt32LE(0, 12);
  buffer.writeUInt32LE(0, 36);
  return buffer;
}

function roundtrip(incomingBuffer, sourceBytes) {
  const source = textDecoder.decode(sourceBytes);
  const metadata = createRoundtripMetadata({ parameterSpans: true, bindingEnds: true });
  const { program } = decode(incomingBuffer, source, { metadata });

  // Standalone transfers must still stabilize after the first encode.
  const buffer = encodeStandalone(program);
  const decoded = decode(buffer, source);
  if (!buffer.equals(encodeStandalone(decoded.program))) {
    throw new Error("Codec buffer differs after decode/encode");
  }

  // Return the first ESTree to Rust using the plugin transfer format.
  return encodeBuffer(program, {
    source,
    sourceByteLength: sourceBytes.byteLength,
    incomingBuffer,
    metadata,
  });
}

function waitDrain() {
  return new Promise((resolve) => process.stdout.once("drain", resolve));
}

async function writeResponse(status, payload) {
  const header = Buffer.allocUnsafe(5);
  header[0] = status;
  header.writeUInt32LE(payload.byteLength, 1);
  if (!process.stdout.write(header)) {
    await waitDrain();
  }
  if (payload.byteLength > 0 && !process.stdout.write(payload)) {
    await waitDrain();
  }
}

const chunks = [];
let pendingBytes = 0;

function peekHeader() {
  if (chunks[0].length < 8) {
    const combined = Buffer.concat(chunks, pendingBytes);
    chunks.length = 0;
    chunks.push(combined);
  }
  return [chunks[0].readUInt32LE(0), chunks[0].readUInt32LE(4)];
}

function takeFrame(frameLen) {
  if (chunks.length === 1 && chunks[0].length === frameLen) {
    pendingBytes = 0;
    return chunks.pop();
  }
  const combined = chunks.length === 1 ? chunks[0] : Buffer.concat(chunks, pendingBytes);
  chunks.length = 0;
  if (combined.length === frameLen) {
    pendingBytes = 0;
    return combined;
  }
  const rest = combined.subarray(frameLen);
  chunks.push(rest);
  pendingBytes = rest.length;
  return combined.subarray(0, frameLen);
}

for await (const chunk of process.stdin) {
  if (chunk.length === 0) continue;
  chunks.push(chunk);
  pendingBytes += chunk.length;

  while (pendingBytes >= 8) {
    const [bufLen, sourceLen] = peekHeader();
    const frameLen = 8 + bufLen + sourceLen;
    if (pendingBytes < frameLen) break;

    const frame = takeFrame(frameLen);
    // Copy into an owned, 8-byte-aligned buffer before typed-array decoding.
    const incomingBuffer = Uint8Array.prototype.slice.call(frame, 8, 8 + bufLen);
    const sourceBytes = frame.subarray(8 + bufLen, frameLen);

    try {
      const encoded = roundtrip(incomingBuffer, sourceBytes);
      await writeResponse(0, encoded);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      await writeResponse(1, textEncoder.encode(message));
    }
  }
}
