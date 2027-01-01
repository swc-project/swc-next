import type { Doc, Plugin } from "prettier";

interface EmbeddedTemplate {
  type: "embedded-template";
  start: number;
  end: number;
  language: "css" | "graphql" | "html" | "angular" | "markdown";
  quasis: { raw: string; cooked: string }[];
}

interface TemplateDocument {
  doc: Doc;
  embeds: EmbeddedTemplate[];
  layouts: (
    | {
        site: number;
        holes: Doc[];
        call?: { start: number; releaseCallee: boolean; sourceBreak?: boolean };
      }
    | { template: number; alternate: Doc; separate?: Doc }
    | { expression: Doc; multiline: Doc }
  )[];
}

interface Root extends Partial<TemplateDocument> {
  type: "SWCFMT";
  source: string;
  lang: "jsx" | "ts" | "tsx";
  bounds?: { start: number; end: number } | null;
  refineCalls?: (decisions: Uint8Array) => TemplateDocument;
}

type Node = Root | EmbeddedTemplate;

export declare const languages: Plugin<Node>["languages"];
export declare const parsers: Plugin<Node>["parsers"];
export declare const printers: Plugin<Node>["printers"];
export declare const options: Plugin<Node>["options"];
