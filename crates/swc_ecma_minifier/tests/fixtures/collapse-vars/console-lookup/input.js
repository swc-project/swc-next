export function replace(namespace, f) { const logger = globalThis[namespace]; const v = (logger.debug = f); return console.debug === v; }
