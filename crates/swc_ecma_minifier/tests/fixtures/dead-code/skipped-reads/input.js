export function warn(message) {
    var production = true;
    if (!production) {
        var text = "Warning: " + message;
        console.warn(text);
    }
    if (!production) {
        var value = format(message);
        console.warn(value);
    }
}
export function pick(a) {
    function check(x) { return x > 0; }
    return 1 ? a : check(a);
}
export function base() {
    function Base() {}
    return class extends (null && Base) {};
}
export function unusedLogical() {
    var frozen = null && Object.freeze({ a: 1 });
    var list = null && [frozen];
    return 1;
}
export function loops() {
    var limit = 0;
    function step() {}
    while (limit) step();
    for (; limit; ) step();
    return 2;
}
export function hoisted() {
    var flag = false;
    function helper() {}
    if (flag) {
        helper();
        function inner() {}
    }
    return inner;
}
