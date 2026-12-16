function send(){console.log("default")}globalThis.send=()=>console.log("override"),send();
