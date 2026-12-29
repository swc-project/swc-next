// Mirror the shared front matter delimiters. Only YAML accepts a document end
// marker in place of a second opening delimiter.
export function frontMatterCloser(opening) {
  const delimiter = opening.slice(0, 3);
  const language = opening.slice(3).trim();
  if (!/^[\w-]*$/u.test(language)) return;
  if (delimiter === "+++") return /^\+\+\+[ \t]*$/u;
  if (delimiter === "---") {
    return !language || language === "yaml" || language === "yml"
      ? /^(?:---|\.\.\.)[ \t]*$/u
      : /^---[ \t]*$/u;
  }
}
