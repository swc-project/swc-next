import type { Plugin } from "prettier";

interface Root {
  type: "SWCFMT_MARKDOWN";
  source: string;
}

export declare const languages: Plugin<Root>["languages"];
export declare const parsers: Plugin<Root>["parsers"];
export declare const printers: Plugin<Root>["printers"];
