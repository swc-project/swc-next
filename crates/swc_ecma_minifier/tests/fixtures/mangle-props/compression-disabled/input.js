var getter = Reflect.get;
var getter = (o, key) => key;
export const redeclaredConfig = { redeclared: 1 };
export const redeclaredValue = getter(redeclaredConfig, "redeclared");
var reflected = Reflect;
var reflected = { get: (o, key) => key };
export const redeclaredObject = reflected.get(redeclaredConfig, "redeclared");
