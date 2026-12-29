// SWCD v0. Keep the wire tags in sync with the Rust and Prettier decoders.

const utf8 = new TextEncoder();
const documentMagic = 0x44435753;
const invalidDoc = () => new TypeError("Invalid document");
const invalidBuffer = () => new TypeError("Invalid SWCD document buffer");

/** Read the SWCD frame. Fragment instruction decoding belongs to the visitor. */
export function readDocument(buffer, visitFragment) {
  const bytes = new Uint8Array(
    buffer.buffer,
    buffer.byteOffset,
    buffer.byteLength,
  );
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let offset = 0;
  const word = () => {
    if (offset + 4 > bytes.length) throw invalidBuffer();
    const value = view.getUint32(offset, true);
    offset += 4;
    return value;
  };
  if (word() !== documentMagic || word() !== 0) throw invalidBuffer();
  const count = word();
  const stringLength = word();
  const fragmentLimit = bytes.length - stringLength;
  if (count === 0 || count > (fragmentLimit - offset) / 4)
    throw invalidBuffer();

  for (let index = 0; index < count; index++) {
    if (offset + 4 > fragmentLimit) throw invalidBuffer();
    const length = word();
    const end = offset + length;
    if (end > fragmentLimit) throw invalidBuffer();
    visitFragment?.(view, offset, end, count);
    offset = end;
  }
  const poolEnd = offset + stringLength;
  const stringPool = bytes.subarray(offset, poolEnd);
  offset = poolEnd;
  const labelData = [];
  if (offset !== bytes.length) {
    const length = word();
    if (length !== bytes.length - offset) throw invalidBuffer();
    const labels = word();
    if (labels === 0 || labels > (bytes.length - offset) / 4)
      throw invalidBuffer();
    for (let id = 0; id < labels; id++) {
      const length = word();
      const end = offset + length;
      if (end > bytes.length) throw invalidBuffer();
      labelData.push(bytes.subarray(offset, end));
      offset = end;
    }
    if (offset !== bytes.length) throw invalidBuffer();
  }
  return { stringPool, labelData };
}

// All fragments share a byte stream. Reserve each length field and fill
// it in after writing the corresponding fragment.
class InstructionBuffer {
  data = new Uint8Array(64);
  length = 0;

  reserve(extra) {
    const required = this.length + extra;
    if (required <= this.data.length) return;
    const data = new Uint8Array(Math.max(required, this.data.length * 2));
    data.set(this.data);
    this.data = data;
  }

  byte(value) {
    this.reserve(1);
    this.data[this.length++] = value;
  }

  setWord(offset, value) {
    if (!Number.isInteger(value) || value < 0 || value > 0xffffffff) {
      throw new RangeError("SWCD field exceeds u32 capacity");
    }
    this.data[offset] = value;
    this.data[offset + 1] = value >>> 8;
    this.data[offset + 2] = value >>> 16;
    this.data[offset + 3] = value >>> 24;
  }

  word(value) {
    this.reserve(4);
    this.setWord(this.length, value);
    this.length += 4;
  }

  bytes() {
    return this.data.subarray(0, this.length);
  }
}

// Each fragment has one contiguous range in children, bounded by successive
// starts. Strings are leaves and cannot participate in a cycle.
function checkAcyclic(starts, children) {
  const states = new Uint8Array(starts.length - 1);
  // Save each parent and its next child index together when descending.
  const pending = [];
  let id = 0;
  let next = 0;
  states[id] = 1;
  for (;;) {
    if (next === starts[id + 1]) {
      states[id] = 2;
      if (pending.length === 0) return;
      next = pending.pop();
      id = pending.pop();
      continue;
    }
    const child = children[next++];
    if (states[child] === 1) throw new TypeError("Cyclic document");
    if (states[child] === 0) {
      states[child] = 1;
      pending.push(id, next);
      id = child;
      next = starts[child];
    }
  }
}

// ASCII code units fit directly in the final byte pool. For longer
// strings the native encoder is faster than a scalar copy.
function poolData(value) {
  if (value.length <= 64 && !/[^\x00-\x7f]/u.test(value)) return value;
  const valid = value.isWellFormed?.() ?? !/[\uD800-\uDFFF]/u.test(value);
  if (!valid) {
    throw new TypeError("Document text contains an isolated surrogate");
  }
  return utf8.encode(value);
}

/**
 * Encodes a Prettier Doc, keeping opaque label values in a separate array.
 * Nonnegative alignment widths must be u32 integers. Finite negative alignment
 * values dedent once; -Infinity restores the marked root.
 */
export function encodeDoc(doc) {
  const ids = new Map([[doc, 0]]);
  const groups = new Map();
  const children = [];
  const starts = [0];
  const labels = [];
  const strings = new Map();
  const ops = new InstructionBuffer();
  let stringLength = 0;

  ops.word(documentMagic);
  ops.word(0); // Version.
  ops.word(0); // Fragment count.
  ops.word(0); // String pool length.

  const group = (id) => {
    if (id === undefined) return 0;
    if (typeof id !== "symbol") throw invalidDoc();
    if (!groups.has(id)) groups.set(id, groups.size + 1);
    return groups.get(id);
  };
  const text = (value) => {
    let range = strings.get(value);
    if (range === undefined) {
      const data = poolData(value);
      range = { offset: stringLength, data };
      stringLength += data.length;
      strings.set(value, range);
    }
    ops.word(range.offset);
    ops.word(range.data.length);
  };

  const ref = (child) => {
    let id = ids.get(child);
    if (id === undefined) {
      id = ids.size;
      ids.set(child, id);
    }
    if (typeof child !== "string") children.push(id);
    ops.word(id);
  };
  const append = (child) => {
    ops.byte(9);
    ref(child);
  };
  const scope = (tag, contents, parameter) => {
    ops.byte(tag);
    parameter?.();
    append(contents);
    ops.byte(17);
    ops.byte(tag);
  };

  // Map iteration visits newly discovered children in wire ID order.
  for (const value of ids.keys()) {
    const start = ops.length;
    ops.word(0);

    if (typeof value === "string") {
      if (value.length !== 0) {
        ops.byte(0);
        text(value);
      }
    } else if (Array.isArray(value)) {
      for (const child of value) append(child);
    } else if (value && typeof value === "object") {
      switch (value.type) {
        case "group": {
          const states = value.expandedStates;
          if (
            states !== undefined &&
            (!Array.isArray(states) || states.length === 0)
          ) {
            throw invalidDoc();
          }
          const expanded = value.break === true || value.break === "propagated";
          ops.byte(22);
          ops.byte(Number(expanded) | (states === undefined ? 0 : 2));
          ops.word(group(value.id));
          ref(value.contents);
          if (states !== undefined) {
            ops.word(states.length);
            for (const state of states) ref(state);
          }
          break;
        }
        case "indent":
          scope(4, value.contents);
          break;
        case "align": {
          const alignment = value.n;
          if (typeof alignment === "string") {
            // Prettier string alignments are literal. Preserve empty strings
            // too, since zero in a native space-only scope means one level.
            scope(23, value.contents, () => text(alignment));
          } else if (alignment === -Infinity) {
            scope(26, value.contents);
          } else if (Number.isFinite(alignment) && alignment < 0) {
            scope(24, value.contents);
          } else if (alignment?.type === "root") {
            scope(25, value.contents);
          } else {
            scope(6, value.contents, () => ops.word(alignment));
          }
          break;
        }
        case "indent-if-break":
          scope(7, value.contents, () => {
            ops.byte(Number(Boolean(value.negate)));
            ops.word(group(value.groupId));
          });
          break;
        case "if-break":
          ops.byte(21);
          ops.word(group(value.groupId));
          ref(value.breakContents);
          ref(value.flatContents ?? "");
          break;
        case "fill":
          if (!Array.isArray(value.parts)) throw invalidDoc();
          ops.byte(11);
          for (const part of value.parts) scope(12, part);
          ops.byte(17);
          ops.byte(11);
          break;
        case "line-suffix":
          scope(14, value.contents);
          break;
        case "line-suffix-boundary":
          ops.byte(15);
          break;
        case "break-parent":
          ops.byte(16);
          break;
        case "trim":
          ops.byte(27);
          break;
        case "cursor":
          ops.byte(28);
          break;
        case "label":
          scope(29, value.contents, () => {
            ops.word(labels.length);
            labels.push(value.label);
          });
          break;
        case "line": {
          const soft = Number(Boolean(value.soft));
          const ordinary = value.literal ? 7 + soft : soft;
          const hard = value.literal ? 6 : 3;
          ops.byte(2);
          ops.byte(value.hard ? hard : ordinary);
          break;
        }
        default:
          throw invalidDoc();
      }
    } else {
      throw invalidDoc();
    }
    starts.push(children.length);
    ops.setWord(start, ops.length - start - 4);
  }

  if (children.length !== 0) checkAcyclic(starts, children);
  ops.setWord(8, ids.size);
  ops.setWord(12, stringLength);
  const buffer = new Uint8Array(ops.length + stringLength);
  buffer.set(ops.bytes());
  for (const { data, offset } of strings.values()) {
    const start = ops.length + offset;
    if (typeof data === "string") {
      for (let i = 0; i < data.length; i++) {
        buffer[start + i] = data.charCodeAt(i);
      }
    } else {
      buffer.set(data, start);
    }
  }
  return { buffer, labels };
}
