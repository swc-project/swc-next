export function f(a) {
  // eslint-disable-next-line no-undef
  if (typeof window !== "undefined" && window.someVeryLongPropertyName && a.anotherProperty) {
    a.run();
  }
}
