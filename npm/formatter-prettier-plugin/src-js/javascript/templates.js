import { builders, printer, utils } from "prettier/doc";
import { utf16Cursor } from "../positions.js";

const invalid = () => new Error("Invalid SWC embedded template record");
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const languages = ["css", "graphql", "html", "angular", "markdown"];
const releaseCallee = 0x80;
const checkGuestBreak = 0x40;
const sourceBreak = 0x20;
const holeIndex = Symbol("SWC template interpolation");
export const interpolationSlot = (index) =>
  builders.label({ [holeIndex]: index }, "");

// A template record carries its language, raw quasi spans and complete Rust
// interpolation fragments. Cooked values share the raw span when both agree.
export function decodeTemplates(records, fragments, source) {
  const embeds = [];
  if (!records.length) return { embeds, layouts: [] };
  const positions = new Map();
  const templates = records.map((bytes, index) => {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let offset = 1;
    const word = () => {
      if (offset + 4 > bytes.length) throw invalid();
      const value = view.getUint32(offset, true);
      offset += 4;
      return value;
    };
    const fragment = () => {
      const id = word();
      if (!id || id >= fragments.length) throw invalid();
      return fragments[id];
    };
    if (bytes[0] === 2) {
      if (bytes.length !== 9) throw invalid();
      return { expression: fragment(), multiline: fragment() };
    }
    if (bytes[0] === 1) {
      const template = word();
      if (
        (bytes.length !== 9 && bytes.length !== 13) ||
        template >= index ||
        records[template][0] !== 0
      )
        throw invalid();
      const alternate = fragment();
      return {
        template,
        alternate,
        separate: offset < bytes.length ? fragment() : undefined,
      };
    }
    const flags = bytes[offset++];
    const language = languages[flags & 0x1f];
    if (flags & sourceBreak && !(flags & checkGuestBreak)) throw invalid();
    const count = word();
    if (bytes[0] !== 0 || !language || !count) throw invalid();
    const ranges = [];
    const holes = [];
    let previous = 0;
    for (let i = 0; i < count; i++) {
      const start = word(),
        end = word();
      if (start < previous || end < start) throw invalid();
      positions.set(start, undefined);
      positions.set(end, undefined);
      let cooked;
      if (language !== "css") {
        const length = word();
        if (length !== 0xffffffff) {
          if (offset + length > bytes.length) throw invalid();
          cooked = utf8.decode(bytes.subarray(offset, offset + length));
          offset += length;
        }
      }
      ranges.push({ start, end, cooked });
      previous = end;
      if (i + 1 < count) holes.push(fragment());
    }
    let margin;
    if (language === "markdown") {
      // The host classifies the dedented Markdown for both printers.
      const mode = ["indent", "fixed", "frontMatter", "verbatim"][
        bytes[offset++]
      ];
      const prefix = utf8.decode(bytes.subarray(offset));
      if (count !== 1 || !mode || /[^\t ]/u.test(prefix)) throw invalid();
      margin = { mode, prefix };
    } else if (offset !== bytes.length) throw invalid();
    return {
      language,
      margin,
      ranges,
      holes,
      call: {
        start: ranges[0].start - 1,
        releaseCallee: Boolean(flags & releaseCallee),
        sourceBreak:
          flags & checkGuestBreak ? Boolean(flags & sourceBreak) : undefined,
      },
    };
  });
  const sourcePosition = utf16Cursor(source);
  let lastByte = 0;
  for (const byte of positions.keys()) {
    if (byte < lastByte) {
      mapNestedPositions(source, positions);
      break;
    }
    positions.set(byte, sourcePosition(byte));
    lastByte = byte;
  }
  const byStart = new Map();
  const layouts = templates.map((record) => {
    if (!("ranges" in record)) return record;
    const { language, ranges, holes, call } = record;
    const start = positions.get(ranges[0].start);
    if (byStart.has(start)) return { site: byStart.get(start), holes, call };
    const quasis = ranges.map((range) => {
      const a = positions.get(range.start),
        b = positions.get(range.end);
      if (a === undefined || b === undefined) throw invalid();
      const raw = source.slice(a, b).replace(/\r\n?/gu, "\n");
      return { raw, cooked: range.cooked ?? raw };
    });
    const site = embeds.length;
    byStart.set(start, site);
    embeds.push({
      type: "embedded-template",
      language,
      margin: record.margin,
      start: start - 1,
      end: positions.get(ranges.at(-1).end) + 1,
      quasis,
    });
    return { site, holes, call };
  });
  return { embeds, layouts };
}

// Nested templates can precede their parents in the records. A single
// indexed scan bounds the work independently of nesting depth.
function mapNestedPositions(source, positions) {
  let byte = 0;
  for (let i = 0; i <= source.length;) {
    if (positions.has(byte)) positions.set(byte, i);
    if (i === source.length) break;
    const scalar = source.codePointAt(i);
    byte += scalar < 0x80 ? 1 : scalar < 0x800 ? 2 : scalar < 0x10000 ? 3 : 4;
    i += scalar > 0xffff ? 2 : 1;
  }
}

// The host can release a callee without introducing a break. Compare the
// substituted Doc with the source but send the guest's own break separately,
// so Rust can observe nested JS expressions again in the selected layout.
export function templateCallLayouts(layouts, guests) {
  const decisions = new Map();
  let changed = false;
  for (const { site, holes, call } of layouts) {
    if (!call) continue;
    const guest = guests[site];
    if (!guest) continue;
    const body = holes.length ? insertInterpolations(guest, holes) : guest;
    if (!body) continue;
    const breaks = utils.willBreak(guest);
    const layoutBreaks = holes.length ? utils.willBreak(body) : breaks;
    const release =
      call.releaseCallee && (typeof guest !== "string" || !layoutBreaks);
    changed ||=
      release ||
      (call.sourceBreak !== undefined && call.sourceBreak !== layoutBreaks);
    decisions.set(call.start, Number(release) | (Number(breaks) << 1));
  }
  if (!changed) return;
  const bytes = new Uint8Array(decisions.size * 5);
  const view = new DataView(bytes.buffer);
  let offset = 0;
  for (const [start, flags] of decisions) {
    view.setUint32(offset, start, true);
    bytes[offset + 4] = flags;
    offset += 5;
  }
  return bytes;
}

export function substituteTemplates(doc, layouts, guests, options) {
  if (!guests.some(Boolean)) return doc;
  const bodies = [],
    hug = [];
  // SWCD records children before parents, including nested interpolation fragments.
  const roots = layouts.map((layout) => {
    if ("expression" in layout)
      return builders.label(layout, [layout.expression, layout.multiline]);
    if ("alternate" in layout)
      return builders.label(layout, [layout.alternate, layout.separate ?? ""]);
    return builders.label(layout, layout.holes);
  });
  roots.push(doc);
  return utils
    .mapDoc(roots, (part) => {
      if (part.type !== "label") return part;
      const { label, contents } = part;
      if (typeof label === "number") return bodies[label] ?? contents;
      if ("expression" in label) {
        const [expression, multiline] = contents;
        const { formatted } = printer.printDocToString(expression, {
          ...options,
          printWidth: Infinity,
          endOfLine: "lf",
        });
        bodies.push(formatted.includes("\n") ? multiline : formatted);
      } else if ("alternate" in label) {
        const choice = hug[label.template];
        bodies.push(
          choice === true
            ? contents[0]
            : choice === false && label.separate
              ? contents[1]
              : undefined,
        );
      } else {
        const guest = guests[label.site];
        const body =
          guest &&
          (contents.length ? insertInterpolations(guest, contents) : guest);
        bodies.push(body || undefined);
        if (body && typeof guest !== "string")
          hug[bodies.length - 1] = guest.label?.hug !== false;
      }
      return "";
    })
    .at(-1);
}

// Every layout must evaluate every JS expression exactly once, in source order.
// A malformed guest uses the complete ordinary JS template stored in its label.
function insertInterpolations(guest, holes) {
  const ranges = new Map();
  let valid = true;
  function join(left, right) {
    if (!left || !right) return left ?? right;
    if (left[1] !== right[0]) valid = false;
    return [left[0], right[1]];
  }
  function either(left, right) {
    if (left?.[0] !== right?.[0] || left?.[1] !== right?.[1]) valid = false;
    return left;
  }
  const result = utils.mapDoc(guest, (part) => {
    let range;
    if (typeof part === "string") return part;
    if (part.type === "label" && part.label?.[holeIndex] !== undefined) {
      const id = part.label[holeIndex];
      if (id >= holes.length) valid = false;
      range = [id, id + 1];
      part = [holes[id] ?? ""];
    } else if (Array.isArray(part) || part.type === "fill") {
      for (const child of Array.isArray(part) ? part : part.parts)
        range = join(range, ranges.get(child));
    } else if (part.type === "if-break") {
      range = either(
        ranges.get(part.breakContents),
        ranges.get(part.flatContents),
      );
    } else {
      range = ranges.get(part.contents);
      if (range && part.type === "line-suffix") valid = false;
      for (const state of part.expandedStates ?? [])
        either(range, ranges.get(state));
    }
    if (range) ranges.set(part, range);
    return part;
  });
  either(ranges.get(result), [0, holes.length]);
  if (valid) return result;
}
