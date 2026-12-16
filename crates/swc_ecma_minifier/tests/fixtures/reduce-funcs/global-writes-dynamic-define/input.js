function send() { console.log("default"); }
function install(name) { Object.defineProperty(globalThis, name, { value: () => console.log("override") }); }
install("send");
send();
