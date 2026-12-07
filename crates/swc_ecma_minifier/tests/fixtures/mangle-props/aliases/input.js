const fs = require("node:fs");
const io = fs.promises;
const files = io;
export const read = (path) => files.readFile(path);
const { promises: { readdir: list } } = require("node:fs");
const { argv: [runtime = ""] } = require("node:process");
export const listed = [list.readdirCustom, runtime.runtimeCustom];
export const local = { renamed: 1, readdirCustom: 2, runtimeCustom: 3 };
export function versions() {
  const found = [];
  for (const { _version } of globalThis.records) found.push(_version);
  for (const record of globalThis.records) found.push(record._build);
  return found;
}
export const record = { _version: 1, _build: 2 };
export function assigned() {
  let record, first, fs;
  for (record of globalThis.records);
  [first] = globalThis.records;
  fs = require("node:fs");
  return [record._last, first._first, fs.readFileCustom];
}
export const defaulted = (io = require("node:fs")) => io.readdirDefault;
export const assignedLocal = { _last: 1, _first: 2, readFileCustom: 3, readdirDefault: 4 };
