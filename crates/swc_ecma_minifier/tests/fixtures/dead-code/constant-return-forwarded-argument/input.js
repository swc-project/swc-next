(function (debug, config) {
  function check(opts) {
    if (!debug) return false;
    return opts.enabled;
  }
  function wrap() { return check(config); }
  console.log(wrap(), wrap());
})();
