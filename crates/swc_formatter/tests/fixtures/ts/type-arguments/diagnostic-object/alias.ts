// @ts-expect-error
type T = TaggedEnum<{
  A: { readonly tag: "A" };
  B: { readonly value: number };
}>;
