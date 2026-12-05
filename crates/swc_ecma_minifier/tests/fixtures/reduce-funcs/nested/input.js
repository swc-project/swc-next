function f(a) { function g() { return h(a); } function h(b) { return [b]; } return g(); }
function i() { function j() { k(); } function k() { j(); } }
