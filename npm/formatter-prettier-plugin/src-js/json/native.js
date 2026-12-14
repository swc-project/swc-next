import { readDocument } from "@swc-next/protocol/document";
import {
  decodeRangeRecord,
  validateSourceRange,
} from "@swc-next/protocol/formatter";
import * as binding from "../binding.js";
import { formatJsonDoc } from "./format.js";

export function formatRange(source, requested, options) {
  const range = validateSourceRange(source, requested);
  const config = options ?? {};
  if (typeof config !== "object" || Array.isArray(config))
    throw new TypeError("options must be an object");
  const { lang = "json" } = config;
  if (lang !== "json" && lang !== "jsonc") throw new TypeError("Invalid lang");
  const docBuffer = formatJsonDoc(
    binding,
    source,
    lang === "jsonc",
    config,
    range,
  );
  const bounds = decodeRangeRecord(
    readDocument(docBuffer).labelData,
    source.length,
  );
  return bounds && { ...bounds, docBuffer };
}
