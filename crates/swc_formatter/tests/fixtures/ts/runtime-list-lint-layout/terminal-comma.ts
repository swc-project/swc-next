declare function render(t: string, n: number, w: number, f: unknown): void;
declare const fallback: unknown;
render(
  // @ts-expect-error legacy count
  "title", "1",
  80,
  fallback,); // eslint-disable-line no-undef
