// @ts-expect-error
type Inline = { value: MissingType, otherValue: number };

// @ts-expect-error
interface InlineInterface { value: MissingType; otherValue: number }

// @ts-expect-error
type InlineMapped = { [K in "event"]: MissingType };

type Broken = {
  // @ts-expect-error
  value: MissingType
};
