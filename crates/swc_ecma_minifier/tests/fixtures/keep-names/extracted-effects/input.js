function f(g) { let a = g(), b = function () {}; return b.name; }
function h(g) { var a = g(), b = class {}; return b.name; }
function k(g) { let a = g(), b = () => {}, c = g(); return [b.name, c]; }
function m() { const Plugin = class { static { console.log(this.name); } }; }
function n(g) { var x = g(); let A = class extends g() { m() { return x; } }; }
function wrapped() {
  function id(value) { return value; }
  const unused = { item: id(class { static { record(this.name); } }) };
  const also = { item: (0, class { static { record(this.name); } }) };
}
