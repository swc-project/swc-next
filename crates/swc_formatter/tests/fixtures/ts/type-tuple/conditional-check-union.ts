type Later = [A, B, V1 | V2 extends null ? Map<K, V> : undefined];
type Parenthesized = [A, (V1 | V2) extends null ? Map<K, V> : undefined];
type Long = [A, VeryLongIdentifierNameForTypesHereVeryLongIdentifierNameForTypesHere | VeryLongIdentifierNameForTypesHereVeryLongIdentifierNameForTypesHere extends null ? Map<K, V> : undefined];

type AuthoredBlank = [
  A,

  V1 | V2 extends null ? Map<K, V> : undefined,
];

type FlatCheck = [VeryLongFirstThatMustBreakThisTuple, A | B extends C ? D : E];

type FlatCheckBlank = [VeryLongFirstThatMustBreakThisTuple,

  | A | B extends C ? D : E];

type ObjectCheck = [A,

  | { a: A } | null extends Target ? Yes : No];
