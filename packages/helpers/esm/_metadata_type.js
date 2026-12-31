// A type name may refer to an erased declaration or a value that is not
// initialized yet. Look up each part of a qualified name only once.
export function _metadata_type(read, path) {
  let value;
  try {
    value = read();
  } catch (error) {
    if (error instanceof ReferenceError) return Object;
    throw error;
  }
  if (path) {
    for (const key of path) {
      if (value == null) return Object;
      value = value[key];
    }
  }
  return typeof value === "function" ? value : Object;
}
