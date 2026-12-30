import { formatNativeRange } from "../native-range.js";
import { formatTomlDoc } from "./format.js";

export function formatRange(source, requested, options) {
  return formatNativeRange(formatTomlDoc, source, requested, options);
}
