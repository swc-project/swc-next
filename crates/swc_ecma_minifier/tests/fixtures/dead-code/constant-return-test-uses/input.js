function main() {
  function choose(value) {
    if (false) var value = readDebugDefault();
    return value;
  }
  if (choose(0)) logDebug();
  record(choose(1));
}
