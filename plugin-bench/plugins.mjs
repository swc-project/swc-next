import { performance } from "node:perf_hooks";

const identifier = (name) => ({ type: "Identifier", name });
const literal = (value) => ({ type: "Literal", value, raw: JSON.stringify(value) });

function styledBinding(tag) {
  while (true) {
    if (tag.type === "MemberExpression" && !tag.computed && !tag.optional
        && tag.property.type === "Identifier" && tag.object.type === "Identifier") return tag.object.name;
    if (tag.type !== "CallExpression" || tag.optional) return;
    const callee = tag.callee;
    if (callee.type === "Identifier") return callee.name;
    if (callee.type !== "MemberExpression" || callee.computed || callee.optional
        || callee.property.type !== "Identifier" || callee.property.name !== "attrs") return;
    tag = callee.object;
  }
}

function styledVisitor(count) {
  let imports, candidates, declarations;
  return {
    Program: {
      enter(program) {
        imports = new Set();
        candidates = [];
        declarations = new Set();
        for (const statement of program.body) {
          const node = statement.type === "ExportNamedDeclaration" ? statement.declaration : statement;
          if (node?.type === "VariableDeclaration") declarations.add(node);
        }
      },
      leave() {
        for (const [init, local, name] of candidates) {
          if (!imports.has(local)) continue;
          init.tag = {
            type: "CallExpression", optional: false,
            callee: {
              type: "MemberExpression", optional: false, computed: false,
              object: init.tag, property: identifier("withConfig"),
            },
            arguments: [{
              type: "ObjectExpression",
              properties: [{
                type: "Property", key: identifier("displayName"), value: literal(name),
                kind: "init", method: false, shorthand: false, computed: false,
              }],
            }],
          };
          count();
        }
      },
    },
    ImportDeclaration(node, context) {
      if (context.parent.type !== "Program" || node.source.value !== "styled-components"
          || node.importKind === "type" || node.phase != null) return;
      for (const specifier of node.specifiers) {
        if (specifier.type === "ImportDefaultSpecifier") imports.add(specifier.local.name);
      }
    },
    VariableDeclarator(node, context) {
      if (node.id.type !== "Identifier" || node.init?.type !== "TaggedTemplateExpression"
          || !declarations.has(context.parent)) return;
      const local = styledBinding(node.init.tag);
      if (local !== undefined) candidates.push([node.init, local, node.id.name]);
    },
  };
}

function reactVisitor(count) {
  return {
    JSXOpeningElement: {
      leave(node) {
        let write = 0;
        const attributes = node.attributes;
        for (const attribute of attributes) {
          if (attribute.type === "JSXAttribute" && attribute.name.type === "JSXIdentifier"
              && (attribute.name.name.startsWith("data-test-") || attribute.name.name === "data-testid")) {
            count();
          } else {
            attributes[write++] = attribute;
          }
        }
        attributes.length = write;
      },
    },
  };
}

const replacements = new Map([["MODE", "production"], ["DEV", false], ["PUBLIC_LABEL", "café 🧪"]]);
const staticKey = (node) => node.type === "MemberExpression" && !node.optional
  ? node.computed
    ? node.property.type === "Literal" && typeof node.property.value === "string" ? node.property.value : undefined
    : node.property.type === "Identifier" ? node.property.name : undefined
  : undefined;

function envVisitor(count) {
  const isWrite = (node, child) => (node.type === "AssignmentExpression" && node.left === child)
    || node.type === "UpdateExpression" || (node.type === "UnaryExpression" && node.operator === "delete")
    || ((node.type === "ForInStatement" || node.type === "ForOfStatement") && node.left === child);
  return {
    MemberExpression: {
      leave(node, context) {
        const key = staticKey(node);
        if (!replacements.has(key) || staticKey(node.object) !== "env") return;
        const meta = node.object.object;
        if (meta.type !== "MetaProperty" || meta.meta.name !== "import" || meta.property.name !== "meta") return;
        let child = node;
        let parent = context.parent;
        if (parent.type === "ParenthesizedExpression" || parent.type === "AssignmentPattern"
            || parent.type === "RestElement" || parent.type === "ArrayPattern" || parent.type === "Property") {
          const ancestors = context.ancestors();
          for (let index = ancestors.length - 1; index >= 0; index--) {
            parent = ancestors[index];
            if (parent.type === "ParenthesizedExpression" || parent.type === "RestElement"
                || parent.type === "ArrayPattern" || parent.type === "ObjectPattern"
                || (parent.type === "Property" && parent.value === child)
                || (parent.type === "AssignmentPattern" && parent.left === child)) {
              child = parent;
            } else break;
          }
        }
        if (parent.type === "ChainExpression" || parent.type.startsWith("TS") || isWrite(parent, child)) return;
        context.replace(literal(replacements.get(key)));
        count();
      },
    },
  };
}

export function jsPlugins(names, metrics) {
  const count = metrics ? () => metrics.edits++ : () => {};
  return names.map((name, index) => {
    const create = { styled: styledVisitor, react: reactVisitor, env: envVisitor, empty: () => ({}) }[name];
    const visitor = create(count);
    if (metrics && index === 0) {
      const enter = visitor.Program?.enter;
      visitor.Program = { ...visitor.Program, enter(node, context) {
        metrics.start = performance.now();
        enter?.(node, context);
      } };
    }
    if (metrics && index === names.length - 1) {
      const leave = visitor.Program?.leave;
      visitor.Program = { ...visitor.Program, leave(node, context) {
        leave?.(node, context);
        metrics.ns += (performance.now() - metrics.start) * 1e6;
        metrics.passes++;
      } };
    }
    return { name, visitor };
  });
}
