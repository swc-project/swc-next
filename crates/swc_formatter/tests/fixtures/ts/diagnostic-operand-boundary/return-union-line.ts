function field(
  node: Input,
  // @ts-expect-error
):
  | StringField
  | NumberField
  | BooleanField
  | undefined {
  return node;
}
