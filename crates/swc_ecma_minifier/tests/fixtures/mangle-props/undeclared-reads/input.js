const { readFileSync } = require("fs");
let plugin;
({ myPlugin: plugin } = globalThis);
Object.defineProperty(globalThis, "myGlobal", { value: 1 });
export const object = { readFileSync, myPlugin: plugin, hasPlugin: "hasPlugin" in globalThis, myGlobal: 1, renamed: 2 };
