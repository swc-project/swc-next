function setup() {
  var capture = load();
  function run(value) { capture(value); }
  listen(function (event) {
    if (event) {
      const alias = run;
      alias(event);
      observe(event);
    }
  });
}
