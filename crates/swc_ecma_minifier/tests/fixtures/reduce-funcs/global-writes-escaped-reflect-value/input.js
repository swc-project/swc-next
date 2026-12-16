var a = 1;
var holder = {};
Reflect.set(holder, "root", globalThis);
holder.root.a = 2;
console.log(a);
