function sign(n) {
  var negative = n < 0, result;
  result = negative ? -1n : 1n;
  return n;
}
function complement(n) {
  var flag = n < 0, result;
  result = flag && ~1n;
  return n;
}
function positive(n) {
  var flag = n < 0, result;
  result = flag && +1n;
  return n;
}
