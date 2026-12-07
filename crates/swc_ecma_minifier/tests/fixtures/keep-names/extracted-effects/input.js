function f(g) { let a = g(), b = function () {}; return b.name; }
function h(g) { var a = g(), b = class {}; return b.name; }
function k(g) { let a = g(), b = () => {}, c = g(); return [b.name, c]; }
function m() { const Plugin = class { static { console.log(this.name); } }; }
