import { utils } from "prettier/doc";
import { requestedRange } from "./range.js";

// A guest formats its own source independently of the host selection.
export function guestOptions(options, child) {
  return {
    ...child,
    [requestedRange]: undefined,
    __swcEmbedDepth: (options.__swcEmbedDepth ?? 0) + 1,
  };
}

// These SWC printers own the final layout line of a full document.
export function printsCompleteDocument(parser) {
  return parser === "swc-yaml" || parser === "swc-toml";
}

// A terminal line can survive textToDoc's removal of the file separator.
// An empty alternative exposes the preceding sibling's ending. Keep every
// possibility until the whole Doc has been examined, including shared Docs.
const empty = 1;
const text = 2;
const line = 4;
const rootLine = 8;

function append(previous, next) {
  return next & empty ? (next & ~empty) | previous : next;
}

export function documentEnding(doc, inspect) {
  const end = utils.mapDoc(doc, (part) => {
    inspect?.(part);
    if (typeof part === "string") return part ? text : empty;
    if (Array.isArray(part)) return part.reduce(append, empty);
    if (part.type === "fill") return part.parts.reduce(append, empty);
    if (part.type === "line") {
      const broken = part.literal ? rootLine : line;
      return part.hard ? broken : broken | (part.soft ? empty : text);
    }
    if (part.type === "if-break")
      return (
        part.flatContents |
        part.breakContents |
        (part.groupId == null ? 0 : empty)
      );
    if (part.expandedStates)
      return part.expandedStates.reduce((a, b) => a | b, part.contents);
    const contents = part.contents ?? empty;
    if (part.type === "indent-if-break") return contents | empty;
    if (part.type === "align" && part.n === Number.NEGATIVE_INFINITY)
      return contents & line ? (contents & ~line) | rootLine : contents;
    // A closing delimiter must also return to the host's margin.
    if ((part.type === "indent" || part.type === "align") && contents & line)
      return contents | text;
    return contents;
  });
  if (end === empty) return "empty";
  if (end === text) return "text";
  if (!(end & (text | empty))) return "line";
  // No single separator is safe for all layouts. Keep the source fallback.
  return undefined;
}

export function resolveEmbeddedLanguage(language, plugins) {
  const registered = findLanguage(language, plugins);
  if (registered) return registered;
  if (language === "angular-ts") return findLanguage("typescript", plugins);
  if (
    language === "angular-html" &&
    plugins.some((plugin) => Object.hasOwn(plugin.parsers ?? {}, "angular"))
  ) {
    return { parser: "angular", filepath: "embedded.html" };
  }
}

// Keep the case of the requested language, as Prettier does; only language
// names are compared in lower case.
function findLanguage(name, plugins) {
  if (!name) return;
  let fallback;
  for (let index = plugins.length - 1; index >= 0; index--) {
    const plugin = plugins[index];
    for (const candidate of plugin.languages ?? []) {
      // Prefer SWC only when it registers this language and name.
      // Unrelated aliases can share a parser without sharing a grammar.
      if (fallback && candidate.name !== fallback.name) continue;
      const extension = candidate.extensions?.find((ext) => ext === `.${name}`);
      const filename = candidate.filenames?.find((file) => file === name);
      const matches =
        candidate.name.toLowerCase() === name ||
        candidate.aliases?.includes(name) ||
        extension ||
        filename;
      if (!matches || !candidate.parsers[0]) continue;
      const fileExtension = extension ?? candidate.extensions?.[0] ?? "";
      const parser = candidate.parsers[0];
      const filepath = filename ?? `embedded${fileExtension}`;
      if (parser === "swc" || parser.startsWith("swc-"))
        return { parser, filepath };
      fallback ??= { name: candidate.name, parser, filepath };
    }
  }
  if (fallback) return { parser: fallback.parser, filepath: fallback.filepath };
}
