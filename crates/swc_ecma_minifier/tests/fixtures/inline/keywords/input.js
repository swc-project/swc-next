async function a() { return (function () { return await; })(); }
function* b() { return (function () { return yield; })(); }
async function c() { return { d(await) { return await; } }; }
use(a, b, c);
async function e() { return (() => await)(); }
function* f() { return (() => yield)(); }
async function g() { return (() => (await) => 1)(); }
use(e, f, g);
