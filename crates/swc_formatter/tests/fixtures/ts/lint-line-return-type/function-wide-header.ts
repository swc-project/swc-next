export async function getJSDocRoot<T extends NodeWithSourceLocation>(node: T): Promise<JSDoc | undefined> { // eslint-disable-line no-restricted-syntax
  return node;
}
