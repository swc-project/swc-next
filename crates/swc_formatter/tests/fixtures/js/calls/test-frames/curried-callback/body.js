it("returns a function", () => () => { return 1; });

test.only("the name stays attached when the callback wraps", () => () => { return 1; });

it("the name stays attached when the returned expression wraps", () => () => 1);

describe("outer", () => { it("inner", () => () => // body
{ return 1; }); });

consume("ordinary call", () => () => { return 1; });

test("single signature", (first, second) => { return first + second; });
