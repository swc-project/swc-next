const logger = globalThis.console;
export function replace(f) { const v = (logger.debug = f); return console.debug === v; }
