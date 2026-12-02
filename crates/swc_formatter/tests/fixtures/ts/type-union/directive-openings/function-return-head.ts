type Value = string;

// @ts-expect-error LegacyKey is unavailable in this build.
function read(key: LegacyKey):
  (/* cached */ Value | undefined) { return undefined; }

// @ts-expect-error LegacyKey is unavailable in this build.
function readLong(key: LegacyKey):
  (/* cached result */ Value | undefined) { return undefined; }
