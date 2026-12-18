function object() { return { method(x) { return x.value; } }; }
function caught() { try { run(); } catch (e) { recover(); } }
