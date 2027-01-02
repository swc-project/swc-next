function select(get) {
  var item = get(), pick;
  pick = function (p) { return p.x && p.y; };
  return pick(item);
}
function pair(get) {
  var item = get(), pick;
  pick = p => [p.x, p.y];
  return pick(item);
}
