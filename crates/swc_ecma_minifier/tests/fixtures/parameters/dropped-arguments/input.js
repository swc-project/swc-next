function start(root) {
  var ready = false;
  (function (previous, value) { ready = value; })(ready, true, root.document);
  log("done");
}
function load(getUrl) {
  var base = "https://example.com/api/v1";
  function resolve(unused, fallback) { return base || fallback; }
  return resolve(base, getUrl());
}
(function (arg) {
  (function (name, version) {
    (function (tag) { log("ready"); })(version);
  })(arg, VERSION);
})(window);
