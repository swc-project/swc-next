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

export function styledVisitor(count) {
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
