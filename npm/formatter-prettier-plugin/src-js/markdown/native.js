import { readDocument } from "@swc-next/protocol/document";
import {
  decodeRangeRecord,
  validateSourceRange,
} from "@swc-next/protocol/formatter";
import { getBinding } from "../load-binding.js";
import { formatMarkdownDocBuffer } from "./format.js";

export function formatRange(source, requested, options) {
  const selection = validateSourceRange(source, requested);
  const docBuffer = formatMarkdownDocBuffer(
    getBinding(),
    source,
    options ?? {},
    selection,
  );
  const range = decodeRangeRecord(
    readDocument(docBuffer).labelData,
    source.length,
  );
  return range && { ...range, docBuffer };
}
