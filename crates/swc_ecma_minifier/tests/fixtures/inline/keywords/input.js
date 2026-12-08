async function a() { return (function () { return await; })(); }
function* b() { return (function () { return yield; })(); }
async function c() { return { d(await) { return await; } }; }
use(a, b, c);
