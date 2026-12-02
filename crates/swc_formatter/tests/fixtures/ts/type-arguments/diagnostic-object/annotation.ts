/* @ts-expect-error */
const x: TaggedEnum<{
  A: { readonly tag: "A" };
}> = 1;
