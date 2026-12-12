// @ts-expect-error
const result = createThing({ name: "aaaaaaaaaaaaaaaaaaaa", items: [first(), second(), third()], options: { deep: true } });
