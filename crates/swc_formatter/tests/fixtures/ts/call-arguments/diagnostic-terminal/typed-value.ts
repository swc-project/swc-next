declare function take<T>(value: number): void;
const last = (take<string>(// @ts-expect-error
"text"));
