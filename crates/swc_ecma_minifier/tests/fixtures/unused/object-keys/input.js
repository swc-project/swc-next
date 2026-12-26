(function () {
  const items = { a: [1] };
  const count = Object.keys(items).length;
  run();
})();
Object.keys({ a: b() }).length;
Object.keys([c, d()]);
use(
  function () { const items = [1]; items.push(2); const keys = Object.keys(items); run(); },
  function () { const count = Object.keys({ a: b(), c: 1 }).length; run(); },
  function () { const count = Object.keys({ ...a }).length; run(); },
  function (items) { const count = Object.keys(items).length; run(); },
  function () { const count = Object.keys(items).length; var items = {}; run(); },
  function (a) { if (a) var items = {}; const count = Object.keys(items).length; run(); },
  function (a) { let items = {}; items = a; const count = Object.keys(items).length; run(); },
  function (a) { switch (a) { case 0: let items = {}; break; case 1: const count = Object.keys(items).length; run(); } },
  function () { use(read); var items = {}; function read() { const count = Object.keys(items).length; run(); } },
  function () { const data = [1, 2]; const count = Object.keys({ read: () => data, write: a() }).length; run(); },
  function (Object) { const count = Object.keys({}).length; run(); },
  function () { const count = Object.keys({}).a.b; run(); },
  function () { const count = Object.keys({}, a()).length; run(); },
);
