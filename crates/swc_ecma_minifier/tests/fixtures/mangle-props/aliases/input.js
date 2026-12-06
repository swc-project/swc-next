const fs = require("node:fs");
const io = fs.promises;
const files = io;
export const read = (path) => files.readFile(path);
const { promises: { readdir: list } } = require("node:fs");
const { argv: [runtime = ""] } = require("node:process");
export const listed = [list.readdirCustom, runtime.runtimeCustom];
export const local = { renamed: 1, readdirCustom: 2, runtimeCustom: 3 };
