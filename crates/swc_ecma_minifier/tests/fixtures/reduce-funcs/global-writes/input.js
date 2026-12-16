function send() { console.log("default"); }
globalThis.send = () => console.log("override");
send();
function f() { globalThis.f = null; return f; }
console.log(f());
