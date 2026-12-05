export function define(Constructor, protoProps) {
    function defineProperties(target, props) {
        for (var i = 0; i < props.length; i++) target[props[i]] = i;
    }
    function createClass(Constructor, protoProps, staticProps) {
        if (protoProps) defineProperties(Constructor.prototype, protoProps);
        if (staticProps) defineProperties(Constructor, staticProps);
        return Constructor;
    }
    return createClass(Constructor, protoProps);
}
export function iife(value) {
    function describe(item) {
        return "item " + item;
    }
    return (function (value, verbose) {
        return verbose ? describe(value) : value;
    })(value);
}
