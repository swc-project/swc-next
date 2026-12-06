const fs = require("node:fs");
const io = fs.promises;
const files = io;
export const read = (path) => files.readFile(path);
export const local = { renamed: 1 };
