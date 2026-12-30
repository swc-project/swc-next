export function hasFrontMatterPrefix(source) {
  return source.startsWith("---") || source.startsWith("+++");
}

export function acceptsDocumentEnd(delimiter, language) {
  return (
    delimiter === "---" &&
    (!language || language === "yaml" || language === "yml")
  );
}

// Mirror the shared front matter delimiters. Only YAML accepts a document end
// marker in place of a second opening delimiter.
export function frontMatterCloser(opening) {
  const delimiter = opening.slice(0, 3);
  const language = opening.slice(3).trim();
  if (!/^[\w-]*$/u.test(language)) return;
  if (delimiter === "+++") return /^\+\+\+[ \t]*$/u;
  if (delimiter === "---") {
    return acceptsDocumentEnd(delimiter, language)
      ? /^(?:---|\.\.\.)[ \t]*$/u
      : /^---[ \t]*$/u;
  }
}
