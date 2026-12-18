function a() { "use strict"; return function () { "use strict"; return this; }; }
function b() { "use strict"; "use strict"; return this; }
function c() { return function () { "use strict"; return this; }; }
function d() { "use strict"; return () => { "use strict"; return this; }; }
function e() { "use strict"; return function () { "use strict"; "use client"; return this; }; }
function f() { "use strict"; return class { m() { "use strict"; return this; } }; }
x = [a, b, c, d, e, f];
