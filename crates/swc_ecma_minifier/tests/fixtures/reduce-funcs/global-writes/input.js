function send() { console.log("default"); }
globalThis.send = () => console.log("override");
send();
function f() { globalThis.f = null; return f; }
console.log(f());
var counter = 1;
function increment() { globalThis.counter++; }
increment();
console.log(counter);
var first = 1;
[globalThis.first] = [2];
console.log(first);
var second = 1;
({ second: self.second } = { second: 3 });
console.log(second);
function notify() { console.log("default"); }
this.notify = () => console.log("override");
notify();
var total = 1;
this.total = 2;
console.log(total);
