type X = [
  A,

  (/* Accept legacy input. */ LegacyInput | ModernInput) extends null
    ? Result<K, V>
    : undefined,
];
