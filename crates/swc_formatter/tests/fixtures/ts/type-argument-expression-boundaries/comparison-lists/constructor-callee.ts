record((a < b),
  // prettier-ignore
  cache[new (flag ? Id : Key)(id)] > (lo || hi));
record((a < b), cache[new (flag ? Id : Key)(id)] > (lo || hi));
record((a < b), cache[new /* prettier-ignore */ (Key)(id)] > (lo || hi));
record((a < b),
  // prettier-ignore
  cache[new Key(id)] > (lo || hi));
record((a < b), cache[new (Key)(id)] > (lo || hi));
record((a < b), cache[new (factory())(id)] > (lo || hi));
