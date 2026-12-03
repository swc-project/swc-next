const object = { first: 1, "second": 2, method() { return this.first; } };
object.first = object["second"] + object.method();
const { first, second: alias } = object;
class Widget { field = 1; get value() { return this.field; } }
Object.defineProperty(object, "third", { value: "first" in object });
export { first, alias, Widget };
