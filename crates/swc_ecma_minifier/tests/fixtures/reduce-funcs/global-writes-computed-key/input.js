function send() { console.log("default"); }
function install(name) { Object.assign(globalThis, { [name]() { console.log("override"); } }); }
install("send");
send();
