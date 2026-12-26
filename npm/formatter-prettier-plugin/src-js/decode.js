import { readDocument } from "@swc-next/protocol/document";
import { builders as b } from "prettier/doc";

const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const utf8Slice =
  typeof Buffer !== "undefined" &&
  typeof Buffer.prototype.utf8Slice === "function"
    ? Buffer.prototype.utf8Slice
    : undefined;
const invalid = () => new Error("Invalid SWCFMT document buffer");

function decodeText(pool, start, end) {
  if (utf8Slice) {
    // Decode without allocating a view per string. A replacement character
    // may be literal or signal invalid bytes, so validate that range strictly.
    const value = utf8Slice.call(pool, start, end);
    if (!value.includes("\uFFFD")) return value;
  }
  return utf8.decode(pool.subarray(start, end));
}

class FillEntry {
  constructor(contents) {
    this.contents = contents;
  }
}

// Private ABI v0. Keep the instruction tags in sync with document/encode.rs.
// Share one variable-length reader per pass across all fragment ranges.
function referenceReader(view, count, emit, children) {
  let offset;
  let end;
  const byte = () => {
    if (offset >= end) throw invalid();
    return view.getUint8(offset++);
  };
  const integer = () => {
    if (offset + 4 > end) throw invalid();
    const value = view.getUint32(offset, true);
    offset += 4;
    return value;
  };
  const reference = () => {
    const id = integer();
    if (id >= count) throw invalid();
    children?.push(id);
    return id;
  };
  const referenceList = () => {
    const length = integer();
    if (length < 1 || length > (end - offset) / 4) throw invalid();
    const ids = children ? undefined : [];
    for (let index = 0; index < length; index++) {
      const id = reference();
      ids?.push(id);
    }
    return ids;
  };
  return (op, start, limit) => {
    offset = start;
    end = limit;
    switch (op) {
      case 9:
        emit(op, reference());
        break;
      case 10:
        emit(op, referenceList());
        break;
      case 31: {
        const min = byte();
        const max = byte();
        if (min > max || max > 64) throw invalid();
        emit(op, min, max, reference(), reference());
        break;
      }
      case 21:
        emit(op, integer(), reference(), reference());
        break;
      case 22: {
        const flags = byte();
        if (flags & ~3) throw invalid();
        const id = integer();
        const contents = reference();
        const states = flags & 2 ? referenceList() : undefined;
        emit(op, flags, id, contents, states);
        break;
      }
      default:
        throw invalid();
    }
    return offset;
  };
}

function readFragment(view, offset, end, emitFixed, readReference) {
  // Indexing only needs references. Check the boundaries of fixed-width
  // instructions without reading their operands in that pass.
  while (offset < end) {
    const op = view.getUint8(offset++);
    switch (op) {
      case 0:
      case 23:
      case 32:
        if (offset + 8 > end) throw invalid();
        emitFixed?.(
          op,
          view.getUint32(offset, true),
          view.getUint32(offset + 4, true),
        );
        offset += 8;
        break;
      case 2:
      case 17:
        if (offset >= end) throw invalid();
        emitFixed?.(op, view.getUint8(offset));
        offset++;
        break;
      case 3:
      case 7:
      case 8:
        if (offset + 5 > end) throw invalid();
        emitFixed?.(
          op,
          view.getUint8(offset),
          view.getUint32(offset + 1, true),
        );
        offset += 5;
        break;
      case 4:
      case 11:
      case 12:
      case 14:
      case 15:
      case 16:
      case 24:
      case 25:
      case 26:
      case 27:
      case 28:
        emitFixed?.(op);
        break;
      case 6:
      case 19:
      case 29:
      case 30:
      case 33:
      case 34:
      case 35:
        if (offset + 4 > end) throw invalid();
        emitFixed?.(op, view.getUint32(offset, true));
        offset += 4;
        break;
      default:
        if (readReference === undefined) throw invalid();
        offset = readReference(op, offset, end);
    }
  }
}

const ignoreInstruction = () => {};

// Keep only the fragment ranges and references during indexing. Once ordered,
// each fragment can decode straight into its Prettier Doc.
function indexDocument(buffer) {
  const fragments = [];
  const references = [];
  let view;
  let readReference;
  const { stringPool, labelData } = readDocument(
    buffer,
    (fragmentView, start, end, count) => {
      view = fragmentView;
      const next = references.length;
      // Only a multi-fragment document can contain valid references.
      if (count > 1) {
        readReference ??= referenceReader(
          view,
          count,
          ignoreInstruction,
          references,
        );
        readFragment(view, start, end, undefined, readReference);
      }
      fragments.push({ start, end, next, limit: references.length, state: 0 });
    },
  );
  return {
    view,
    fragments,
    order: fragments.length === 1 ? [0] : fragmentOrder(fragments, references),
    stringPool,
    labelData,
  };
}

// Project native indentation choices using Prettier's tab width and style.
// Prettier's printer decides which layouts fit the available line width.
export function decodeDoc(buffer, options = {}, labels = []) {
  const { tabWidth = 2, useTabs = false } = options;
  if (!Number.isInteger(tabWidth) || tabWidth < 0 || tabWidth > 64)
    throw new RangeError("Invalid tab width");
  const { view, fragments, order, stringPool, labelData } =
    indexDocument(buffer);
  const strings = new Map();
  const text = (start, length) => {
    if (start + length > stringPool.length) throw invalid();
    if (length === 1 && stringPool[start] < 0x80)
      return String.fromCharCode(stringPool[start]);
    // Pool offsets include the end position for empty text. Fall back to
    // the exact pair if a large pool would lose precision in a numeric key.
    const packed = length * (stringPool.length + 1) + start;
    const key = Number.isSafeInteger(packed) ? packed : `${start}:${length}`;
    let value = strings.get(key);
    if (value === undefined) {
      value = decodeText(stringPool, start, start + length);
      strings.set(key, value);
    }
    return value;
  };
  const groups = new Map();
  const group = (id) => {
    if (id === 0) return undefined;
    if (!groups.has(id)) groups.set(id, Symbol());
    return groups.get(id);
  };
  const label = (id) => {
    if (labelData.length !== 0) {
      if (id >= labelData.length) throw invalid();
      return id;
    }
    if (!Array.isArray(labels) || !Object.hasOwn(labels, id)) throw invalid();
    return labels[id];
  };
  const docs = build(view, fragments, order, {
    text,
    group,
    tabWidth,
    useTabs,
    label,
  });
  return { doc: docs[0], labelData, fragments: docs };
}

// Use each fragment's reference range as its DFS cursor. Visit unreachable
// fragments too so they cannot hide cycles.
function fragmentOrder(fragments, references) {
  const order = [];
  const work = [];
  for (let root = 0; root < fragments.length; root++) {
    if (fragments[root].state === 2) continue;
    fragments[root].state = 1;
    work.push(root);
    while (work.length) {
      const id = work[work.length - 1];
      const frame = fragments[id];
      if (frame.next === frame.limit) {
        frame.state = 2;
        order.push(id);
        work.pop();
        continue;
      }
      const child = references[frame.next++];
      const target = fragments[child];
      if (target.state === 1) throw invalid();
      if (target.state === 0) {
        target.state = 1;
        work.push(child);
      }
    }
  }
  return order;
}

function fillParts(parts, entryDocs) {
  const output = [];
  const pending = [parts[Symbol.iterator]()];
  while (pending.length !== 0) {
    const { value, done } = pending.at(-1).next();
    if (done) pending.pop();
    else if (value instanceof FillEntry) output.push(value.contents);
    else if (entryDocs.has(value)) pending.push(value[Symbol.iterator]());
    else output.push(value);
  }
  return output;
}

// A template prefix records literal source indentation. Tabs advance to
// the next stop even when the host prints indentation with spaces.
function prefixWidth(prefix, tabWidth) {
  const unit = Math.max(1, tabWidth);
  let column = 0;
  for (const char of prefix) {
    if (char === " ") column++;
    else if (char === "\t") column += unit - (column % unit);
    else throw invalid();
  }
  return column;
}

function absoluteIndent(doc, width, tabWidth) {
  return width > 0 && tabWidth > 0
    ? b.addAlignmentToDoc(doc, width, tabWidth)
    : b.dedentToRoot(b.align(width, doc));
}

function lineDoc(kind) {
  switch (kind) {
    case 0:
      return b.line;
    case 1:
      return b.softline;
    case 2:
      return b.hardline;
    case 3:
      return b.hardlineWithoutBreakParent;
    case 4:
      return b.literalline;
    case 5:
      return b.markAsRoot(b.literalline);
    case 6:
      return b.literallineWithoutBreakParent;
    case 7:
      return { type: "line", literal: true };
    case 8:
      return { type: "line", literal: true, soft: true };
    default:
      throw invalid();
  }
}

// Reuse frames by depth. Only their contents escape into the projected Doc.
function resetScope(stack, depth, op, first, second) {
  const frame = (stack[depth] ??= {});
  frame.op = op;
  frame.first = first;
  frame.second = second;
  frame.parts = op === 11 ? [] : null;
  frame.single = undefined;
  frame.expandEntries = false;
  return frame;
}

function contents(frame) {
  return frame.parts ?? frame.single ?? [];
}

function build(
  view,
  fragments,
  order,
  { text, group, tabWidth, useTabs, label },
) {
  const docs = new Array(fragments.length);
  // A fragment may expose a single fill entry or a list of entries.
  // Track both by identity so ordinary Doc arrays stay intact.
  const entryDocs = new WeakSet();
  let current;
  const stack = [{}];
  let depth = 0;
  // Many scopes hold just one Doc. Keep it directly until a second
  // child appears. A fill always needs its array of parts.
  const append = (doc) => {
    if (current.parts) current.parts.push(doc);
    else if (current.single === undefined) current.single = doc;
    else current.parts = [current.single, doc];
  };

  // Only a fill part or a referenced fragment can introduce entries.
  // Check the enclosing scope there instead of rescanning completed Docs.
  let rootHasEntries;
  const checkFillEntry = () => {
    if (depth === 0) rootHasEntries = true;
    else if (current.op !== 11) throw invalid();
  };

  function emit(op, first, second, third, fourth) {
    switch (op) {
      case 0:
        append(text(first, second));
        break;
      case 2:
        append(lineDoc(first));
        break;
      case 3:
      case 4:
      case 6:
      case 7:
      case 8:
      case 11:
      case 12:
      case 14:
      case 19:
      case 23:
      case 24:
      case 25:
      case 26:
      case 29:
      case 30:
      case 32:
      case 33:
      case 35:
        if ((op === 3 || op === 7 || op === 8) && first > 1) throw invalid();
        if (op === 12) checkFillEntry();
        depth++;
        current = resetScope(stack, depth, op, first, second);
        break;
      case 9:
        if (entryDocs.has(docs[first])) {
          checkFillEntry();
          current.expandEntries = true;
        }
        append(docs[first]);
        break;
      case 10:
        if (first.some((id) => entryDocs.has(docs[id]))) throw invalid();
        append(b.conditionalGroup(first.map((id) => docs[id])));
        break;
      case 15:
        append(b.lineSuffixBoundary);
        break;
      case 16:
        append(b.breakParent);
        break;
      case 27:
        append(b.trim);
        break;
      case 28:
        append(b.cursor);
        break;
      case 31: {
        if (entryDocs.has(docs[third]) || entryDocs.has(docs[fourth]))
          throw invalid();
        // Only the selected branch participates in breakParent propagation.
        const matches = first <= tabWidth && tabWidth <= second;
        append(docs[matches ? third : fourth]);
        break;
      }
      case 34:
        append(useTabs ? "\t" : " ".repeat(Math.max(1, tabWidth - first)));
        break;
      case 21:
        if (entryDocs.has(docs[second]) || entryDocs.has(docs[third]))
          throw invalid();
        // Both branches remain visible to Prettier's breakParent propagation.
        append(b.ifBreak(docs[second], docs[third], { groupId: group(first) }));
        break;
      case 22:
        if (
          entryDocs.has(docs[third]) ||
          fourth?.some((id) => entryDocs.has(docs[id]))
        ) {
          throw invalid();
        }
        // Prettier's stripTrailingHardline can change contents independently of the states.
        append(
          b.group(docs[third], {
            id: group(second),
            shouldBreak: Boolean(first & 1),
            expandedStates: fourth?.map((id) => docs[id]),
          }),
        );
        break;
      case 17: {
        if (depth === 0) throw invalid();
        const frame = current;
        depth--;
        current = stack[depth];
        if (
          frame.op !== first &&
          !(first === 4 && [7, 19, 32, 33, 35].includes(frame.op))
        )
          throw invalid();
        const doc = contents(frame);
        switch (frame.op) {
          case 3:
            append(
              b.group(doc, {
                shouldBreak: Boolean(frame.first),
                id: group(frame.second),
              }),
            );
            break;
          case 4:
            append(b.indent(doc));
            break;
          case 6:
            append(b.align(frame.first, doc));
            break;
          case 7:
            append(
              b.indentIfBreak(doc, {
                groupId: group(frame.second),
                negate: Boolean(frame.first),
              }),
            );
            break;
          case 8:
            append(
              b.ifBreak(frame.first ? doc : "", frame.first ? "" : doc, {
                groupId: group(frame.second),
              }),
            );
            break;
          case 11:
            // Direct fill entries are already in their final order. Only a
            // referenced list can require a separate expansion.
            append(
              b.fill(frame.expandEntries ? fillParts(doc, entryDocs) : doc),
            );
            break;
          case 12:
            append(current.op === 11 ? doc : new FillEntry(doc));
            break;
          case 14:
            append(b.lineSuffix(doc));
            break;
          case 19:
            append(absoluteIndent(doc, frame.first, tabWidth));
            break;
          case 32: {
            const prefix = text(frame.first, frame.second);
            append(
              absoluteIndent(doc, prefixWidth(prefix, tabWidth), tabWidth),
            );
            break;
          }
          case 33:
            append(
              !useTabs && tabWidth > frame.first
                ? b.align(tabWidth - frame.first, doc)
                : doc,
            );
            break;
          case 35:
            // Express a whole level as an indent so the printer controls
            // whether it becomes spaces or a tab.
            if (useTabs || (frame.first && tabWidth === frame.first))
              append(b.indent(doc));
            else append(frame.first ? b.align(frame.first, doc) : doc);
            break;
          case 23:
            append(b.align(text(frame.first, frame.second), doc));
            break;
          case 24:
            append(b.dedent(doc));
            break;
          case 25:
            append(b.markAsRoot(doc));
            break;
          case 26:
            append(b.dedentToRoot(doc));
            break;
          case 29:
            append({
              type: "label",
              label: label(frame.first),
              contents: doc,
            });
            break;
          case 30: {
            // Zero requests one indent level. Keep syntax-required spaces
            // literal so Prettier cannot merge them into a following tab.
            const width = frame.first || Math.max(1, tabWidth);
            if (width > 65535) throw invalid();
            append(b.align(" ".repeat(width), doc));
            break;
          }
          default:
            throw invalid();
        }
        break;
      }
      default:
        throw invalid();
    }
  }

  const readReference =
    docs.length === 1 ? undefined : referenceReader(view, docs.length, emit);

  // Every fragment starts and ends at the root scope.
  for (const id of order) {
    const { start, end } = fragments[id];
    current = resetScope(stack, depth, -1);
    rootHasEntries = false;
    readFragment(view, start, end, emit, readReference);
    if (depth !== 0) throw invalid();
    const doc = contents(current);
    if (rootHasEntries) entryDocs.add(doc);
    docs[id] = doc;
  }
  if (entryDocs.has(docs[0])) throw invalid();
  return docs;
}
