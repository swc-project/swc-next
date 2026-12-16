export function clear() { const d = delete globalThis?.debug; return [typeof debug, d]; }
export function replace(f) { const v = ((globalThis?.console).debug = f); return [console.debug, v]; }
