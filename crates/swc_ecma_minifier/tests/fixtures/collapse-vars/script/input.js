function handler() {}
function run(change) {
  var result = change();
  return [handler, result];
}
function local(change) {
  function inner() {}
  var result = change();
  return [inner, result];
}
