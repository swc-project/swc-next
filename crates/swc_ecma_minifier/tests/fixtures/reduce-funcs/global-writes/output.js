function send(){console.log("default")}function f(){return globalThis.f=null,f}globalThis.send=()=>console.log("override"),send(),console.log(f());
