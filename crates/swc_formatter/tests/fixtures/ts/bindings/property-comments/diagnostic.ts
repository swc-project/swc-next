declare const source: Record<string, number>;
const {
  [missingKey]: // @ts-expect-error
    value = missingDefault,
} = source;
