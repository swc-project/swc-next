listen(event, (a: {
  b: string }, c: number) => { use(a, c); });
listen((a = {
  b: 1 }, c) => use(a, c));
listen((a, c): {
  b: number } => { return { b: a + c }; });
listen((a: {
  b: string }) => { use(a); });
