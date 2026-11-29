export function reactVisitor(count) {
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
