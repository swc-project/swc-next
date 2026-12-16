var mode = "default";
function install(root) { root.mode = "override"; }
setTimeout(install, 0, globalThis);
setTimeout(function () { console.log(mode); }, 1);
