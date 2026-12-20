function run() {
  function track() {
    if (true) return;
    report();
  }
  return [track(), track()];
}
