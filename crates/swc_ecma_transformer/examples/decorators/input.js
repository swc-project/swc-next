function double(_, context) {
  if (context.kind === "field") return value => value * 2;
}

export class Counter {
  @double count = 1;
}
