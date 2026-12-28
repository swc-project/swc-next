import type { FormatRangeOptions as ScriptOptions } from "../javascript/native.js";

export interface FormatRangeOptions extends Omit<
  ScriptOptions,
  "lang" | "sourceType" | "semanticErrors"
> {
  /** Defaults to the dialect inferred from filepath, then HTML. */
  dialect?: "html" | "vue" | "angular" | "astro" | "svelte" | "xml";
  filepath?: string;
  htmlWhitespaceSensitivity?: "css" | "strict" | "ignore";
  vueIndentScriptAndStyle?: boolean;
  includeEmbeds?: boolean;
}

/** Expand a half-open UTF-16 selection to complete markup nodes. */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): {
  start: number;
  end: number;
  sourceWhitespace: "ascii";
  docBuffer: Uint8Array;
} | null;
