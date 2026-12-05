export const object = { owned: 1 };
Object["defineProperty"](object, "defined", { value: 2 });
export const values = [Object.hasOwn(object, "owned"), Reflect.get(object, "defined"), object.defined];
