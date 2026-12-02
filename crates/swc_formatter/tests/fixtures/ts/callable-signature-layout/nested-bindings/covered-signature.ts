// @ts-expect-error
declare function f(x: number, { a, b: { c } }: Unknown): void;
