let o={};o.h=await import("./dep.js");export const assigned=o.h.exportedName;let l={h:await import("./dep.js")};export const initialized=l.h.literalName;export const local={i:1};console.log(local.i);
