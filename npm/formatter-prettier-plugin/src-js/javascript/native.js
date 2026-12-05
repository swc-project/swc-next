import { readDocument } from "@swc-next/protocol/document";
import {
  decodeRangeRecord,
  validateSourceRange,
} from "@swc-next/protocol/formatter";
import { formatJsNativeRangeDocBufferSync } from "../binding.js";
import { formatDocument } from "./format.js";

export function formatRange(source, requested, options) {
  const { start, end } = validateSourceRange(source, requested);
  // The parser and formatter encoders each read their own keys from the native options.
  const docBuffer = formatDocument(
    formatJsNativeRangeDocBufferSync,
    source,
    options,
    options,
    start,
    end,
  );
  const range = decodeRangeRecord(
    readDocument(docBuffer).labelData,
    source.length,
  );
  return range && { ...range, docBuffer };
}
