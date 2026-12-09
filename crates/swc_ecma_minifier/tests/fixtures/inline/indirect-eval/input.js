function call(eval) { return (run => run("typeof arguments"))(eval); }
function optional(eval) { return (run => run?.("typeof arguments"))(eval); }
function value(eval) { return (run => [run])(eval); }
