import type { Plugin } from "prettier";

interface Root {
  type: "SWCFMT_JSON";
  source: string;
  jsonc: boolean;
}

export declare const languages: Plugin<Root>["languages"];
export declare const parsers: Plugin<Root>["parsers"];
export declare const printers: Plugin<Root>["printers"];
export declare const options: Plugin<Root>["options"];
