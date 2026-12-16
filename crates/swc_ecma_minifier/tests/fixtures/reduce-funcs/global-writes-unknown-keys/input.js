function send() { console.log("default"); }
function load() { return { send() { console.log("override"); } }; }
Object.assign(globalThis, load());
send();
