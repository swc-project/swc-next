import { formatNativeRange } from "../native-range.js";
import { formatYamlDoc } from "./format.js";

export function formatRange(source, requested, options) {
  return formatNativeRange(formatYamlDoc, source, requested, options);
}
