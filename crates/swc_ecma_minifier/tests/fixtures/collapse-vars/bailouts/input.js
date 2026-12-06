export function between(f) {
  var a = f();
  g();
  return a;
}
export function global(f) {
  var a = f();
  return g(a);
}
export function getter(f, o) {
  var a = f();
  return o.m(a);
}
export function branch(f, c) {
  var a = f();
  return c ? a : 0;
}
export function loop(f) {
  var a = f();
  while (c()) g(a);
}
export function closure(f) {
  var a = f();
  return () => a;
}
export function callee(o) {
  var m = o.m;
  return m();
}
export function deleted(f) {
  var a = f();
  return delete a.b;
}
export function pureBranch(c) {
  var m = [1];
  return c && m;
}
export function memberTarget(b) {
  var f;
  f = b;
  f[b] = 0;
  return f;
}
export function forOfLexical(o) {
  var a;
  a = o.items;
  for (let o of a) g(o);
}
export function forInLexical(o) {
  var a = o.items;
  for (let o in a) g(o);
}
export function forLexical(o) {
  var a = o.n;
  for (let o = a; o; o--) g(o);
}
export function* generatorVar() {
  yield function (it) {
    var a = it.next();
    return [x, a.done];
  };
  var x = 1;
}

export function* generatorDefaultVar(p = 0) {
  yield function (it) {
    var a = it.next();
    return [x, a.done];
  };
  var x = 1;
}

export function asyncCapturedVar() {
  var p = (async function () {
    var r = await Promise.resolve(2);
    return [x, r];
  })();
  var x = 1;
  return p;
}

export function asyncCapturedBranch(k) {
  var p = (async function () {
    var r = await Promise.resolve(2);
    return [k ? x : 0, r];
  })();
  var x = 1;
  return p;
}

export function capturedBranch(g) {
  var x = f();
  return function (o, k) {
    var d = o.d || x;
    return g(k ? x : 0, d);
  };
}

export function hoistedRead() {
  var a = compute();
  var cache = {};
  return a;
  function compute() {
    return cache === undefined;
  }
}

export function logicalAssignment(x) {
  var a = function () {};
  x ||= a;
  return x.name;
}
