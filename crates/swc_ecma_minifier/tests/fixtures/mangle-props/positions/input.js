const object = { firstItem: 1, "secondItem": 2, method() { return this.firstItem; } };
object.firstItem = object["secondItem"] + object.method();
const { firstItem, secondItem: alias } = object;
class Widget { field = 1; get value() { return this.field; } }
const hasFirst = "firstItem" in object;
export { firstItem, alias, Widget, hasFirst };
