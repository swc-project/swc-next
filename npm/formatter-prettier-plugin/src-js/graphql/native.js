import { formatNativeRange } from "../native-range.js";
import { formatGraphqlDoc } from "./format.js";

export function formatRange(source, requested, options) {
  return formatNativeRange(formatGraphqlDoc, source, requested, options);
}
