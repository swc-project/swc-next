export const object = { quoted: 1, plain: 2, tested: 3 };
object["quoted"] += object.plain;
export const has = "tested" in object;
export const values = [object.quoted, object.plain, object.tested];
