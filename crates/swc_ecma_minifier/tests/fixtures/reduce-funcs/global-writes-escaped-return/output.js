function send(){console.log("default")}function getGlobal(){return"u">typeof self?self:globalThis}getGlobal().send=()=>console.log("override"),send();
