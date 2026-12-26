globalThis.read = function (object) {
  var value;
  return (value = object.item) === null || value === void 0 ? void 0 : value.id;
};
use(
  function guard(a) { var b; if ((b = a.c) !== null && b !== void 0) use(b); },
  function swapped(a) { var b; return void 0 === (b = a.c) || null === b ? 1 : b; },
  function typeofs(a) { var b; return typeof (b = a.c) !== "undefined" && b !== null ? b : 1; },
  function chain(a, b) { var c; return a || (c = b.d) === null || c === void 0 ? 1 : c; },
  function nested(a) { var b, c; return (c = (b = a.d) === null || b === void 0 ? void 0 : b.e) === null || c === void 0 ? void 0 : c.f; },
  function other(a) { var b, c; return (b = c = a.d) === null || c === void 0 ? b : c; },
  function compound(a) { var b = ""; return (b += a) === null || b === void 0 ? 1 : b; },
  function global(a) { return (b = a.c) === null || b === void 0 ? 1 : b; },
  function self(a) { if (a) self = b; else self = c; return self(a); },
  function name(a) { return (name = a.b) === null || name === void 0 ? 1 : name; },
);
