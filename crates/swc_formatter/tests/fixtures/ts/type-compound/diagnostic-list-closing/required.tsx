// @ts-expect-error
const identity = <T,>(value: MissingType): T => value;
