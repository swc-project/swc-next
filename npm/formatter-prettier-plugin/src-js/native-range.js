import { readDocument } from "@swc-next/protocol/document";
import {
  decodeRangeRecord,
  validateSourceRange,
} from "@swc-next/protocol/formatter";
import { getBinding } from "./load-binding.js";

export function formatNativeRange(formatDoc, source, requested, options) {
  const range = validateSourceRange(source, requested);
  const config = options ?? {};
  if (typeof config !== "object" || Array.isArray(config))
    throw new TypeError("options must be an object");
  const docBuffer = formatDoc(getBinding(), source, config, range);
  const bounds = decodeRangeRecord(
    readDocument(docBuffer).labelData,
    source.length,
  );
  return bounds && { ...bounds, docBuffer };
}
