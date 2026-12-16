function send() { console.log("default"); }
const overrides = {};
overrides.send = () => console.log("override");
Object.assign(globalThis, overrides);
send();
