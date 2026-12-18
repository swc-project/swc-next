import type { Node } from "@swc-next/types";
import type { DecodeResult } from "./ast/decode.js";
import type { SemanticView } from "./semantic/view.js";

/** Encode parser options into the bridge option word.
 * Internal API/format, not covered by semver. Use a matching SWC Next binding.
 */
export declare function encodeParserConfig(options?: object | null): number;
export declare function encodeParseApiOptions(options?: object | null): number;

export interface SemanticDecodeResult<TNode extends object = Node>
  extends DecodeResult {
  readonly semantic: SemanticView<TNode>;
}

export declare function decodeWithSemantic<TNode extends object = Node>(
  buffer: Uint8Array,
  source: string,
  errorRecovery?: boolean,
): SemanticDecodeResult<TNode>;
