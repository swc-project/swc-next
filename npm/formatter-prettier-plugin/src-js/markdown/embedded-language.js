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
  for (let index = plugins.length - 1; index >= 0; index--) {
    for (const candidate of plugins[index].languages ?? []) {
      const extension = candidate.extensions?.find((ext) => ext === `.${name}`);
      const filename = candidate.filenames?.find((file) => file === name);
      const matches =
        candidate.name.toLowerCase() === name ||
        candidate.aliases?.includes(name) ||
        extension ||
        filename;
      if (!matches || !candidate.parsers[0]) continue;
      const fileExtension = extension ?? candidate.extensions?.[0] ?? "";
      return {
        parser: candidate.parsers[0],
        filepath: filename ?? `embedded${fileExtension}`,
      };
    }
  }
}
