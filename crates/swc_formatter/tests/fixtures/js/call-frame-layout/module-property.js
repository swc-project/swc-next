f({ someVeryLongPropertyNameHereThatIsLong: require("a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p") });
const direct = { longWorkflowDefinitionName: /* loader */ require("./workflow") };
const resolved = { someVeryLongPropertyNameHereThatIsLong: require.resolve("a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p") };
