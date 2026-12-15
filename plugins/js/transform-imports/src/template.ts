export interface TemplateContext {
  matches: readonly string[];
  member?: string;
  memberMatches?: readonly string[];
}

function isWordDelimiter(ch: string): boolean {
  return ch === "_" || ch === "-" || ch === " " || ch === "\t" || ch === "\n";
}

function isUpper(ch: string): boolean {
  return ch >= "A" && ch <= "Z";
}

function isLower(ch: string): boolean {
  return ch >= "a" && ch <= "z";
}

function isDigit(ch: string): boolean {
  return ch >= "0" && ch <= "9";
}

/**
 * Splits words matching Rust `convert_case` boundaries: `_`, `-`, whitespace,
 * lower/digit-to-upper transitions, and acronym-to-word transitions while
 * preserving path separators such as `/` (e.g. `InputNumber/style` -> `input-number/style`).
 */
function splitWords(input: string): string[] {
  const words: string[] = [];
  let current = "";
  for (let i = 0; i < input.length; i++) {
    const ch = input[i];
    if (isWordDelimiter(ch)) {
      if (current.length > 0) {
        words.push(current);
        current = "";
      }
      continue;
    }

    if (current.length > 0) {
      const prev = current[current.length - 1];
      const next = i + 1 < input.length ? input[i + 1] : "";
      if (
        ((isLower(prev) || isDigit(prev)) && isUpper(ch)) ||
        (isUpper(prev) && isUpper(ch) && isLower(next))
      ) {
        words.push(current);
        current = ch;
        continue;
      }
    }

    current += ch;
  }
  if (current.length > 0) {
    words.push(current);
  }
  return words;
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L514>
function helperLowerCase(input: string): string {
  return input.toLowerCase();
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L527>
function helperUpperCase(input: string): string {
  return input.toUpperCase();
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L540>
function helperCamelCase(input: string): string {
  const words = splitWords(input);
  if (words.length === 0) return "";
  return words
    .map((word, index) => {
      const lower = word.toLowerCase();
      return index === 0 ? lower : lower[0].toUpperCase() + lower.slice(1);
    })
    .join("");
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L554>
function helperKebabCase(input: string): string {
  return splitWords(input)
    .map((word) => word.toLowerCase())
    .join("-");
}

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L55>
const HELPERS: Record<string, (value: string) => string> = {
  lowerCase: helperLowerCase,
  upperCase: helperUpperCase,
  camelCase: helperCamelCase,
  kebabCase: helperKebabCase,
};

function resolvePath(expr: string, ctx: TemplateContext): string {
  const trimmed = expr.trim();
  if (
    (trimmed.startsWith('"') && trimmed.endsWith('"')) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'"))
  ) {
    return trimmed.slice(1, -1);
  }
  if (trimmed === "member") {
    return ctx.member ?? "";
  }
  const arrayMatch = /^(matches|memberMatches)\.\[(\d+)\]$/.exec(trimmed);
  if (arrayMatch) {
    const [, key, indexStr] = arrayMatch;
    const arr = key === "matches" ? ctx.matches : ctx.memberMatches;
    return arr?.[Number(indexStr)] ?? "";
  }
  return "";
}

function evalExpression(expr: string, ctx: TemplateContext): string {
  const trimmed = expr.trim();
  if (trimmed.startsWith("(") && trimmed.endsWith(")")) {
    return evalExpression(trimmed.slice(1, -1), ctx);
  }

  const spaceIdx = trimmed.search(/\s/);
  if (spaceIdx !== -1) {
    const helperName = trimmed.slice(0, spaceIdx);
    const argExpr = trimmed.slice(spaceIdx + 1).trim();
    const helper = HELPERS[helperName];
    if (!helper) {
      throw new Error(`transform-imports: unknown template helper "${helperName}"`);
    }
    return helper(evalExpression(argExpr, ctx));
  }

  return resolvePath(trimmed, ctx);
}

/**
 * Renders the Handlebars template subset supported by `@swc/plugin-transform-imports`:
 * `{{member}}`, `{{matches.[N]}}`, `{{memberMatches.[N]}}`, and helpers
 * `lowerCase`, `upperCase`, `camelCase`, `kebabCase` (including nested calls).
 *
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L84>
 */
export function renderTemplate(template: string, ctx: TemplateContext): string {
  let out = "";
  let cursor = 0;

  while (cursor < template.length) {
    const open = template.indexOf("{{", cursor);
    if (open === -1) {
      out += template.slice(cursor);
      break;
    }
    out += template.slice(cursor, open);
    const close = template.indexOf("}}", open + 2);
    if (close === -1) {
      throw new Error(`transform-imports: unclosed template tag in "${template}"`);
    }
    out += evalExpression(template.slice(open + 2, close), ctx);
    cursor = close + 2;
  }

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/src/lib.rs#L166>
  return out.replaceAll("//", "/");
}
