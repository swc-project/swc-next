x = [new Object, new Array(3), new Function("a", "return a"), new Error("a"), new TypeError, new AggregateError([]), new EvalError, new RangeError, new ReferenceError, new SyntaxError, new URIError];
x = new Error("a").stack;
x = [new Date, new Map, new String("a"), new Promise(f)];
