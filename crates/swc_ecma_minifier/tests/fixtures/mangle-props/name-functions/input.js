export const object = { owned: 1 };
Object["defineProperty"](object, "defined", { value: 2 });
export const values = [Object.hasOwn(object, "owned"), Reflect.get(object, "defined"), object.defined];
export const own = [
  object.hasOwnProperty("owned"),
  Object.prototype.hasOwnProperty.call(object, "owned"),
  object.propertyIsEnumerable("owned"),
];
export const json = JSON.stringify({ answered: 3, skipped: 4 }, ["answered"]);
export const accessors = { get gotten() { return 1; } };
accessors.__defineGetter__("defined", () => 2);
export const lookups = [accessors.__lookupGetter__("gotten")(), accessors.defined, globalThis.__lookupSetter__("hostSetter")];
export const host = { hostSetter: 3 };
const get = Reflect.get;
const { has } = Reflect;
export const config = { feature: 4 };
export const reflected = [get(config, "feature"), has(config, "feature"), get(globalThis.process, "hostFeature")];
export const hostFeature = { hostFeature: 5 };
const read = get;
const copied = read;
export const copiedConfig = { copiedFeature: 6 };
export const copiedValue = copied(copiedConfig, "copiedFeature");
const replacerKeys = ["listed"];
export const listedJson = JSON.stringify({ listed: 5, unlisted: 6 }, replacerKeys);
export const chosenJson = (flag) => JSON.stringify({ chosen: 7, other: 8 }, flag ? ["chosen"] : ["other"]);
const sharedKeys = ["shared"];
export const sharedJson = [JSON.stringify({ shared: 9 }, sharedKeys), sharedKeys[0]];
const spreadKeys = ["spread"];
export const spreadJson = JSON.stringify({ spread: 10, unspread: 11 }, [...spreadKeys]);
const reflect = Reflect;
export const reflectTarget = { reflected: 12 };
export const reflectedValues = [reflect.get(reflectTarget, "reflected"), globalThis.Reflect.has(reflectTarget, "reflected")];
