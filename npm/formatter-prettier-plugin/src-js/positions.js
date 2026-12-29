const encoder = new TextEncoder();
const scratch = new Uint8Array(8192);

// Convert increasing UTF-8 byte positions to UTF-16 offsets. encodeInto
// consumes only complete scalars, so a target inside one remains unmapped.
export function utf16Cursor(source) {
  let byte = 0;
  let offset = 0;
  return (target) => {
    while (byte < target && offset < source.length) {
      const output = scratch.subarray(0, target - byte);
      // One extra code unit keeps a surrogate pair intact at the slice edge.
      const { read, written } = encoder.encodeInto(
        source.slice(offset, offset + output.length + 1),
        output,
      );
      if (written === 0) break;
      byte += written;
      offset += read;
    }
    if (byte === target) return offset;
  };
}
