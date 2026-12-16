export function clear(){let e=delete globalThis?.debug;return[typeof debug,e]}export function replace(e){let o=(globalThis?.console).debug=e;return[console.debug,o]}
