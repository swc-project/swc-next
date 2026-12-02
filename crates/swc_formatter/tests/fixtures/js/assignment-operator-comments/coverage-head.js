function uncovered() {
  const result = /* c8 ignore next */
    missing.get("key").value;
  return result;
}

function covered() {
  const result =
    /* c8 ignore next */
    missing.get("key").value;
  return result;
}
