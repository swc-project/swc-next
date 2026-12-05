import { readDocument } from "@swc-next/protocol/document";
import {
  decodeRangeRecord,
  validateSourceRange,
} from "@swc-next/protocol/formatter";
import { formatMarkdownRangeDocBufferSync } from "../binding.js";
import { formatMarkdownDocBuffer } from "./format.js";

export function formatRange(source, requested, options) {
  const { start, end } = validateSourceRange(source, requested);
  const docBuffer = formatMarkdownDocBuffer(
    formatMarkdownRangeDocBufferSync,
    source,
    options ?? {},
    start,
    end,
    false,
  );
  const range = decodeRangeRecord(
    readDocument(docBuffer).labelData,
    source.length,
  );
  return range && { ...range, docBuffer };
}
