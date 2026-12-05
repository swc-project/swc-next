async function* a() { return void 0; }
async function* b(c) { return d(), void 0; }
async function* e(c) { if (c) return 1; return; }
async function* f(c) { if (c) return 1; else return; }
async function* g(c, d) { if (c) return 1; if (d) return 2; h(); }
async function* i(c) { return c ? void 0 : 1; }
async function* j(c) { yield () => { return c ? void 0 : 1; }; }
