import { utils } from "prettier/doc";

// A run can cross text boundaries and omitted soft lines. A whole run
// connects both neighbours only if one alternative consists solely of markers.
const empty = { start: 0, end: 0, whole: 0, longest: 0, extra: 0 };
const separator = { ...empty, whole: -Infinity };

function concat(a, b) {
  return {
    start: Math.max(a.start, a.whole + b.start),
    end: Math.max(b.end, b.whole + a.end),
    whole: a.whole + b.whole,
    longest: Math.max(a.longest, b.longest, a.end + b.start),
    extra: a.extra + b.extra,
  };
}

function choice(a, b) {
  return {
    start: Math.max(a.start, b.start),
    end: Math.max(a.end, b.end),
    whole: Math.max(a.whole, b.whole),
    longest: Math.max(a.longest, b.longest),
    extra: Math.max(a.extra, b.extra),
  };
}

export function longestRun(doc, marker, hasTrim) {
  function text(value) {
    // A later trim can remove intervening spaces, including a flat line.
    if (hasTrim) value = value.trimEnd();
    if (!value) return empty;
    if (!value.includes(marker)) return separator;
    let start = 0;
    let end = 0;
    let longest = 0;
    for (let i = 0; i < value.length; i++) {
      end = value[i] === marker ? end + 1 : 0;
      if (end === i + 1) start = end;
      longest = Math.max(longest, end);
    }
    return {
      start,
      end,
      whole: end === value.length ? end : -Infinity,
      longest,
      extra: 0,
    };
  }

  return maximum(doc, text, hasTrim);
}

// Each exposed edge contributes one. Empty fragments can connect the two
// edges, including spaces a subsequent trim may discard.
export function mayPrintPair(doc, left, right, withinText) {
  function text(value) {
    value = value.trimEnd();
    if (!value) return empty;
    const start = Number(value.startsWith(right));
    const end = Number(value.endsWith(left));
    const longest =
      withinText && value.includes(left + right) ? 2 : Math.max(start, end);
    return { ...separator, start, end, longest };
  }
  return maximum(doc, text, true) >= 2;
}

function maximum(doc, text, hasTrim) {
  // mapDoc visits shared fragments only once, including all expanded states.
  const runs = utils.mapDoc(doc, (part) => {
    if (typeof part === "string") return text(part);
    if (Array.isArray(part)) return part.reduce(concat, empty);
    if (part.type === "fill") return part.parts.reduce(concat, empty);
    if (part.type === "line")
      return (part.soft || hasTrim) && !part.hard ? empty : separator;
    if (part.type === "if-break") {
      const either = choice(part.breakContents, part.flatContents);
      // A named group might never be bound in the selected layout.
      return part.groupId == null ? either : choice(either, empty);
    }
    if (part.expandedStates) return part.expandedStates.reduce(choice);
    if (part.type === "indent-if-break") return choice(part.contents, empty);
    // Suffixes and indentation can land next to different text. Reserve
    // only their exposed ends in addition to the longest internal run.
    const suffix = part.type === "line-suffix";
    if (suffix || (part.type === "align" && typeof part.n === "string")) {
      const edge = suffix ? part.contents : text(part.n);
      const base = suffix ? empty : part.contents;
      const exposed = suffix ? edge.start : edge.end;
      return {
        ...base,
        longest: Math.max(base.longest, edge.longest - exposed),
        extra: base.extra + edge.extra + exposed,
      };
    }
    return part.contents ?? empty;
  });
  return runs.longest + runs.extra;
}
