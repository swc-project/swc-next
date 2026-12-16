function send() { console.log("default"); }
function install(name, fn) { globalThis[name] = fn; }
install("send", () => console.log("override"));
send();
