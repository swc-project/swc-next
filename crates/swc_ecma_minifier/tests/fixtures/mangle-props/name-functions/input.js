export const object = { owned: 1 };
Object["defineProperty"](object, "defined", { value: 2 });
export const values = [Object.hasOwn(object, "owned"), Reflect.get(object, "defined"), object.defined];
export const own = [
  object.hasOwnProperty("owned"),
  Object.prototype.hasOwnProperty.call(object, "owned"),
  object.propertyIsEnumerable("owned"),
];
export const json = JSON.stringify({ answered: 3, skipped: 4 }, ["answered"]);
