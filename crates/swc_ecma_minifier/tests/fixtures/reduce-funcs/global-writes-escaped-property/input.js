function send() { console.log("default"); }
const context = { root: globalThis };
context.root.send = () => console.log("override");
send();
