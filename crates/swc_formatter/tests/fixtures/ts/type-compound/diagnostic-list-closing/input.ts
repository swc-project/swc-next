// @ts-expect-error
function g<T>(value: MissingType, otherValue: T): void {}

// @ts-expect-error
type Callable = (value: MissingType, otherValue: number) => void;

// @ts-expect-error
type Tuple = [MissingType, AnotherVeryLongType];

// @ts-expect-error
enum Covered { firstValue = missingValue, secondValue = 2 }

// @ts-expect-error
const { firstMember, secondMember } = missingObject;

// @ts-expect-error
const [firstValue,,lastValue] = missingIterable;

type BrokenTuple = [
  // @ts-expect-error
  MissingType,
];
