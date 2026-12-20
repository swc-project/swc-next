(function (enabled) {
  function id(x) { return x; }
  function isEnabled() {
    if (!enabled) return false;
    return FLAG;
  }
  console.log(id(isEnabled()), id(isEnabled()));
})();
