const encoder = new TextEncoder();

const hasNodeBufferFrom =
  typeof Buffer === "function" && typeof Buffer.from === "function";

/** Encode source as an owned UTF-8 Uint8Array that can be retained safely across parses. */
export function encodeSourceOwned(source) {
  if (typeof source !== "string") throw new TypeError("source must be a string");
  return hasNodeBufferFrom ? Buffer.from(source, "utf8") : encoder.encode(source);
}
