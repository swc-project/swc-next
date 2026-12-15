import { camelCase, kebabCase } from "change-case";
import Handlebars, { type TemplateDelegate } from "handlebars";

export interface TemplateContext {
  matches: readonly string[];
  member?: string;
  memberMatches?: readonly string[];
}

function asString(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function mapPathSegments(value: string, fn: (segment: string) => string): string {
  return value.includes("/") ? value.split("/").map(fn).join("/") : fn(value);
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L55>
const handlebars = Handlebars.create();

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L514>
handlebars.registerHelper("lowerCase", (value: unknown) =>
  asString(value).toLowerCase(),
);

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L527>
handlebars.registerHelper("upperCase", (value: unknown) =>
  asString(value).toUpperCase(),
);

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L540>
handlebars.registerHelper("camelCase", (value: unknown) =>
  mapPathSegments(asString(value), camelCase),
);

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L554>
handlebars.registerHelper("kebabCase", (value: unknown) =>
  mapPathSegments(asString(value), kebabCase),
);

const compiledTemplates = new Map<string, TemplateDelegate<TemplateContext>>();

function getTemplate(template: string): TemplateDelegate<TemplateContext> {
  let compiled = compiledTemplates.get(template);
  if (compiled === undefined) {
    compiled = handlebars.compile<TemplateContext>(template, {
      noEscape: true,
    });
    compiledTemplates.set(template, compiled);
  }
  return compiled;
}

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L85>
 */
export function renderTemplate(template: string, ctx: TemplateContext): string {
  const rendered = getTemplate(template)(ctx);
  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L166>
  return rendered.replaceAll("//", "/");
}
