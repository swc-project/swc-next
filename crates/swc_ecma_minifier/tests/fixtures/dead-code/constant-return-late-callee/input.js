(function (enabled) {
  function check() {
    if (!enabled) return false;
    return FLAG;
  }
  function wrap() { return check(); }
  record(wrap(), wrap());
})();
