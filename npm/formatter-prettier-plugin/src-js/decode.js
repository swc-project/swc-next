import { readDocument } from "@swc-next/protocol/document";
import { builders as b } from "prettier/doc";

const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const invalid = () => new Error("Invalid SWCFMT document buffer");
const contents = (parts) => (parts.length === 1 ? parts[0] : parts);

class FillEntry {
  constructor(contents) {
    this.contents = contents;
  }
}

// Private ABI v0; keep the instruction tags in sync with document/encode.rs.
function readFragment(view, offset, end, count, emit, visitReference) {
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
    visitReference?.(id);
    return id;
  };
  while (offset < end) {
    const op = byte();
    switch (op) {
      case 0:
      case 23:
      case 32:
        emit(op, integer(), integer());
        break;
      case 2:
      case 17:
        emit(op, byte());
        break;
      case 3:
      case 7:
      case 8:
        emit(op, byte(), integer());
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
        emit(op);
        break;
      case 6:
      case 19:
      case 29:
      case 30:
      case 33:
      case 34:
      case 35:
        emit(op, integer());
        break;
      case 9:
        emit(op, reference());
        break;
      case 10: {
        const length = integer();
        if (length < 1 || length > (end - offset) / 4) throw invalid();
        emit(op, Array.from({ length }, reference));
        break;
      }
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
        let states;
        if (flags & 2) {
          const length = integer();
          if (length < 1 || length > (end - offset) / 4) throw invalid();
          states = Array.from({ length }, reference);
        }
        emit(op, flags, id, contents, states);
        break;
      }
      default:
        throw invalid();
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
  const { stringPool, labelData } = readDocument(
    buffer,
    (fragmentView, start, end, count) => {
      view = fragmentView;
      fragments.push({ start, end });
      const children = [];
      readFragment(view, start, end, count, ignoreInstruction, (id) =>
        children.push(id),
      );
      references.push(children);
    },
  );
  return {
    view,
    fragments,
    order: fragmentOrder(references),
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
    const key = `${start}:${length}`;
    if (!strings.has(key))
      strings.set(key, utf8.decode(stringPool.subarray(start, start + length)));
    return strings.get(key);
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
  const docs = new Array(fragments.length);
  const entryLists = new WeakSet();
  const hasEntries = (doc) => doc instanceof FillEntry || entryLists.has(doc);
  const context = {
    text,
    group,
    tabWidth,
    useTabs,
    label,
    entryLists,
    hasEntries,
  };
  for (const id of order) {
    docs[id] = build(view, fragments[id], docs, context);
  }
  if (hasEntries(docs[0])) throw invalid();
  return { doc: docs[0], labelData, fragments: docs };
}

// Validate every fragment, including unreachable ones, without recursive walks.
function fragmentOrder(references) {
  const state = new Uint8Array(references.length);
  const order = [];
  for (let id = 0; id < references.length; id++) {
    if (state[id] === 2) continue;
    const work = [{ id, index: 0 }];
    state[id] = 1;
    while (work.length) {
      const frame = work.at(-1);
      const children = references[frame.id];
      if (frame.index === children.length) {
        state[frame.id] = 2;
        order.push(frame.id);
        work.pop();
        continue;
      }
      const child = children[frame.index++];
      if (state[child] === 1) throw invalid();
      if (state[child] === 0) {
        state[child] = 1;
        work.push({ id: child, index: 0 });
      }
    }
  }
  return order;
}

function fillParts(parts, entryLists) {
  const output = [];
  const pending = [parts[Symbol.iterator]()];
  while (pending.length !== 0) {
    const { value, done } = pending.at(-1).next();
    if (done) pending.pop();
    else if (value instanceof FillEntry) output.push(value.contents);
    else if (entryLists.has(value)) pending.push(value[Symbol.iterator]());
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

function build(
  view,
  { start, end },
  docs,
  { text, group, tabWidth, useTabs, label, entryLists, hasEntries },
) {
  const stack = [{ op: -1, parts: [] }];
  const append = (doc) => stack.at(-1).parts.push(doc);
  function emit(op, first, second, third, fourth) {
    switch (op) {
      case 0: {
        const value = text(first, second);
        append(value);
        break;
      }
      case 2: {
        const line = [
          b.line,
          b.softline,
          b.hardline,
          b.hardlineWithoutBreakParent,
          b.literalline,
          b.markAsRoot(b.literalline),
          b.literallineWithoutBreakParent,
          { type: "line", literal: true },
          { type: "line", literal: true, soft: true },
        ][first];
        if (!line) throw invalid();
        append(line);
        break;
      }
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
        if (op === 12 && stack.length !== 1 && stack.at(-1).op !== 11)
          throw invalid();
        stack.push({ op, first, second, parts: [] });
        break;
      case 9:
        append(docs[first]);
        break;
      case 10:
        if (first.some((id) => hasEntries(docs[id]))) throw invalid();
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
        if (hasEntries(docs[third]) || hasEntries(docs[fourth]))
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
        if (hasEntries(docs[second]) || hasEntries(docs[third]))
          throw invalid();
        // Both branches remain visible to Prettier's breakParent propagation.
        append(b.ifBreak(docs[second], docs[third], { groupId: group(first) }));
        break;
      case 22:
        if (
          hasEntries(docs[third]) ||
          fourth?.some((id) => hasEntries(docs[id]))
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
        if (stack.length === 1) throw invalid();
        const frame = stack.pop();
        if (
          frame.op !== first &&
          !(first === 4 && [7, 19, 32, 33, 35].includes(frame.op))
        )
          throw invalid();
        if (frame.op !== 11 && frame.parts.some(hasEntries)) throw invalid();
        const doc = contents(frame.parts);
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
            append(b.fill(fillParts(frame.parts, entryLists)));
            break;
          case 12:
            append(new FillEntry(doc));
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
  readFragment(view, start, end, docs.length, emit);
  if (stack.length !== 1) throw invalid();
  const parts = stack[0].parts;
  const doc = contents(parts);
  if (Array.isArray(doc) && parts.some(hasEntries)) entryLists.add(doc);
  return doc;
}
