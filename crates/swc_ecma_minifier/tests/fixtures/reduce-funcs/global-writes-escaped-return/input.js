function send() { console.log("default"); }
function getGlobal() { return typeof self !== "undefined" ? self : globalThis; }
getGlobal().send = () => console.log("override");
send();
