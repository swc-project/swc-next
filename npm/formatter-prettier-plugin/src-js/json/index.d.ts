import type { Plugin } from "prettier";

declare module "prettier" {
  interface Options {
    /** Sort package.json fields, scripts, dependencies and export conditions. Defaults to false. */
    sortPackageJson?: boolean;
  }
}

interface Root {
  type: "SWCFMT_JSON";
  source: string;
  lang: "json" | "jsonc" | "json-stringify";
}

export declare const languages: Plugin<Root>["languages"];
export declare const parsers: Plugin<Root>["parsers"];
export declare const printers: Plugin<Root>["printers"];
export declare const options: Plugin<Root>["options"];
