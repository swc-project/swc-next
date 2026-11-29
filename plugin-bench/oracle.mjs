import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(new URL("../npm/core/package.json", import.meta.url));
const { parse } = require("@babel/parser");

const parseOptions = { sourceType: "module", plugins: ["jsx"], createParenthesizedExpressions: true };

function walk(node, visit, parents = []) {
  if (!node || typeof node.type !== "string") return;
  visit(node, parents);
  const stack = [...parents, node];
  for (const [key, child] of Object.entries(node)) {
    if (key.endsWith("Comments") || key === "loc" || key === "extra") continue;
    if (Array.isArray(child)) for (const item of child) walk(item, visit, stack);
    else walk(child, visit, stack);
  }
}

function rootStyle(tag) {
  if (tag.type === "MemberExpression" && !tag.computed && tag.object.type === "Identifier") return tag.object.name;
  if (tag.type !== "CallExpression") return undefined;
  const { callee } = tag;
  return callee.type === "Identifier" ? callee.name
    : (callee.type === "MemberExpression" && !callee.computed && callee.property.name === "attrs"
      ? rootStyle(callee.object) : undefined);
}

function member(node) {
  if (node.type !== "MemberExpression") return undefined;
  return node.computed ? node.property.type === "StringLiteral" ? node.property.value : undefined
    : node.property.type === "Identifier" ? node.property.name : undefined;
}

const envValues = { MODE: '"production"', DEV: "false", PUBLIC_LABEL: '"café 🧪"' };

function isRead(node, parents) {
  let child = node;
  for (let index = parents.length - 1; index >= 0; index--) {
    const parent = parents[index];
    if (parent.type === "ParenthesizedExpression" || parent.type === "ObjectPattern" || parent.type === "ArrayPattern"
        || parent.type === "RestElement" || (parent.type === "ObjectProperty" && parent.value === child)
        || (parent.type === "AssignmentPattern" && parent.left === child)) {
      child = parent;
      continue;
    }
    return !((parent.type === "AssignmentExpression" || parent.type === "ForOfStatement" || parent.type === "ForInStatement") && parent.left === child)
      && parent.type !== "UpdateExpression" && !(parent.type === "UnaryExpression" && parent.operator === "delete");
  }
  return true;
}

export function expected(source, names) {
  const program = parse(source, parseOptions).program;
  const mutations = [];
  if (names.includes("styled")) {
    const imports = program.body.flatMap(statement => statement.type === "ImportDeclaration" && statement.source.value === "styled-components"
      ? statement.specifiers.filter(specifier => specifier.type === "ImportDefaultSpecifier").map(specifier => specifier.local.name) : []);
    for (const statement of program.body) {
      const node = statement.type === "ExportNamedDeclaration" ? statement.declaration : statement;
      if (node?.type !== "VariableDeclaration") continue;
      for (const { id, init } of node.declarations) {
        if (id.type === "Identifier" && init?.type === "TaggedTemplateExpression" && imports.includes(rootStyle(init.tag))) {
          mutations.push({ kind: "styled", start: init.tag.end, end: init.tag.end, text: `.withConfig({displayName:${JSON.stringify(id.name)}})` });
        }
      }
    }
  }
  walk(program, (node, parents) => {
    if (names.includes("react") && node.type === "JSXAttribute" && node.name.type === "JSXIdentifier"
      && /^(?:data-test-|data-testid$)/.test(node.name.name)) {
      mutations.push({ kind: "react", start: node.start, end: node.end, text: "" });
    }
    if (names.includes("env") && node.type === "MemberExpression") {
      const key = member(node);
      if (!Object.hasOwn(envValues, key) || member(node.object) !== "env") return;
      const meta = node.object.object;
      if (meta.type !== "MetaProperty" || meta.meta.name !== "import" || meta.property.name !== "meta" || !isRead(node, parents)) return;
      mutations.push({ kind: "env", start: node.start, end: node.end, text: envValues[key] });
    }
  });
  const removals = mutations.filter(edit => edit.kind === "react");
  const insideRemoved = (edit) => removals.some(outer => outer !== edit && outer.start <= edit.start && edit.end <= outer.end);
  const effective = mutations.filter(edit => !insideRemoved(edit)).sort((left, right) => right.start - left.start);
  let code = source;
  let last = source.length;
  for (const edit of effective) {
    assert(edit.end <= last, "overlapping oracle edits");
    code = code.slice(0, edit.start) + edit.text + code.slice(edit.end);
    last = edit.start;
  }
  const hiddenEnv = mutations.filter(edit => edit.kind === "env" && insideRemoved(edit)).length;
  return { code, mutations: mutations.length, serialMutations: mutations.length - hiddenEnv, effective: effective.length };
}

export function normalized(code) {
  return JSON.stringify(parse(code, parseOptions).program, (key, value) =>
    ["start", "end", "loc", "extra", "leadingComments", "trailingComments", "innerComments"].includes(key) ? undefined : value);
}
