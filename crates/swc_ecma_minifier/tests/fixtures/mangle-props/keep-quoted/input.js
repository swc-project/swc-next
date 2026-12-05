export const object = { quoted: 1, plain: 2 };
object["quoted"] += object.plain;
Object.defineProperty(object, "defined", { value: "tested" in object });
export const values = [object.defined, object.tested];
