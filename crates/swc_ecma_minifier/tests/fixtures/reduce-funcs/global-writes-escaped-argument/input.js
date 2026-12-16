function send() { console.log("default"); }
function install(root) { root.send = () => console.log("override"); }
install(globalThis);
send();
