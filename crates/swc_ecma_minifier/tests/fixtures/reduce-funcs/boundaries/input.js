function f() { function g() { return this; } return function () { "use strict"; return g(); }; }
function h() { var i = () => this; return function () { return i(); }; }
function j() { var k = () => this; return () => k(); }
function l() { function m() { return now(); } return class { n = m(); }; }
function o() { "use strict"; function p() { return 1; } return class { q = p(); }; }
function r() { var s = (t = await) => t; return async () => s(); }
function u() { var v = (w = await) => w; return async () => () => v(); }
function x() { var y = (z = await) => z; return async () => ((a = y()) => a)(); }
function aa() { var ab = (ac = await) => ac; var ad = (ae = ab()) => ae; return async () => ad(); }
function af() { var ag = (ah = await) => ah; var ai = (aj = ag()) => aj; var ak = (al = ai()) => al; return async () => ak(); }
