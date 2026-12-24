globalThis.run = function () {
  if (/* #__PURE__ */ check() && false) a();
  return /* #__PURE__ */ check() || true ? b() : c();
};

function wrappers(items) {
  function disabled() {
    return false;
  }
  function first(value) {
    return value;
  }
  function noop() {}
  while (ready()) if (disabled(/* #__PURE__ */ build())) log();
  for (const item of items) show(first(item, /* #__PURE__ */ build()));
  noop(/* #__PURE__ */ build());
  noop(/* #__PURE__ */ new Build());
}
function movedWrapper() {
  function pick(a, b) { return b; }
  if (check() && false) use(pick);
  return pick(/* #__PURE__ */ build(), 1);
}
