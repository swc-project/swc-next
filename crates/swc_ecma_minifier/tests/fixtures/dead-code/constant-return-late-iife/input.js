(function (enabled) {
  function wrap() {
    return (() => {
      if (!enabled) return false;
      return FLAG;
    })();
  }
  record(wrap(), wrap());
})();
