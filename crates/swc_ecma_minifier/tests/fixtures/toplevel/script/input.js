var a = 1, unused = 2;
function dead() {
  return a;
}
const b = 3;
f(b);
try {
  throw "before";
} catch (error) {
  var error = "after";
  console.log(error);
}
