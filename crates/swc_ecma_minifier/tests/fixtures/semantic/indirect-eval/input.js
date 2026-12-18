function builtins(longName) { var unused = 1; return [longName, eval]; }
function optional(longName) { return [eval?.("typeof longName"), longName]; }
function indirect(longName) { return [(0, eval)("typeof longName"), longName]; }
function alias(longName) { var run = eval; return [run("typeof longName"), longName]; }
function returned(longName) { return [(() => eval)()("typeof longName"), longName]; }
function local(eval, longName) { return (eval)("longName"); }
function passed(eval, longName) { return [((run) => run("typeof longName"))(eval), longName]; }
class Example { #longName = 1; read() { return [this.#longName, eval]; } }
function method() { return { getEval() { return eval; } }; }
function heritage(makeBase) { "use strict"; (class Named extends makeBase(eval) {}); }
function loop() { for (;;) { if (check(eval)) break; const item = next(); use(() => item); } }
