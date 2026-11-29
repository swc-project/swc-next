const literal = (value) => ({ type: "Literal", value, raw: JSON.stringify(value) });
const replacements = new Map([["MODE", "production"], ["DEV", false], ["PUBLIC_LABEL", "café 🧪"]]);
const staticKey = (node) => node.type === "MemberExpression" && !node.optional
  ? node.computed
    ? node.property.type === "Literal" && typeof node.property.value === "string" ? node.property.value : undefined
    : node.property.type === "Identifier" ? node.property.name : undefined
  : undefined;

export function envVisitor(count) {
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
