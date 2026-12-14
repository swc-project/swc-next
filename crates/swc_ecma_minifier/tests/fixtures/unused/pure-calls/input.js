function f(g) { var lazy = (fn) => () => fn(); var a = lazy(() => g()); function wrap(value) { return { value }; } var b = wrap(g); }
function g(h) { var a = lazy(() => h()); var lazy = (fn) => () => fn(); }
function h(i) { var run = () => i(); var a = run(); var push = (value) => [value]; var b = push(i()); var c = push(...i); }
function i(j) { let lazy = (fn) => () => fn(); lazy = j; var a = lazy(() => j()); function inner() { return lazy(j); } }
function j(k) { var lazy = (fn) => () => fn(); return function () { var a = lazy(() => k()); }; }
function k(l) { var make = function () { return this; }; var a = make(); var gen = function* () {}; var b = gen(); var later = async () => () => {}; var c = later(); }
