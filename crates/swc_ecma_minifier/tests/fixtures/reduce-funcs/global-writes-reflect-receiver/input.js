var value = 1;
Reflect.set({}, "value", 2, globalThis);
console.log(value);
