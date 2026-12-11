function own() { var value = 1; let blocked = 2; { function blocked() {} } return value; }
function outer() { var value = 1; return function () { let blocked = 2; { function blocked() {} } return value; }; }
function nested() { var value = 1; return function () { { let blocked = 2; { function blocked() {} } } return value; }; }
