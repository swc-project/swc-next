import * as dep from "./dep.js";
import def, { named } from "./dep.js";
export const values = [dep.exported, def.defaultProp, named.nestedProp];
const ns = await import("./dep.js");
const { destructured } = await import("./dep.js");
export const loaded = [ns.loadedProp, destructured, (await import("./dep.js")).directProp];
export const local = { ownProp: 1 };
