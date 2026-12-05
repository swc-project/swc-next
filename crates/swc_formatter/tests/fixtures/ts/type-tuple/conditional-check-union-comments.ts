type Inline = [A, /* check */ V1 | V2 extends null ? Map<K, V> : undefined];
type Trailing = [A, // separator
  V1 | V2 extends null ? Map<K, V> : undefined
];
type Constraint = [Flag, A | B extends T /* constraint */ ? Yes : No];
