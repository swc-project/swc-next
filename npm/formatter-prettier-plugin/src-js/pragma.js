import { createRequire } from "node:module";

// Prettier calls these hooks synchronously. Load its language plugins only
// when a file pragma option is enabled.
const requirePlugin = createRequire(import.meta.url);

function builtin(name) {
  return requirePlugin(`prettier/plugins/${name}`);
}

export function parserPragmas(plugin, name = plugin) {
  const parser = () => builtin(plugin).parsers[name];
  return {
    hasPragma: (source) => parser().hasPragma(source),
    hasIgnorePragma: (source) => parser().hasIgnorePragma(source),
  };
}

export function pragmaInserter(plugin, astFormat = plugin) {
  return (source) => builtin(plugin).printers[astFormat].insertPragma(source);
}
