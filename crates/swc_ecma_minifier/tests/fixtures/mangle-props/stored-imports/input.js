const holder = {};
holder.ns = await import("./dep.js");
export const assigned = holder.ns.exportedName;
const literal = { ns: await import("./dep.js") };
export const initialized = literal.ns.literalName;
export const local = { localOnly: 1 };
console.log(local.localOnly);
