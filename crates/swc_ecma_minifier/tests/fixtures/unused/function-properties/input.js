function unusedIcon(load, react) {
    var svg = load();
    var Icon = function (props) { return react.createElement(svg, props); };
    Icon.displayName = "Icon";
    var unused = /*#__PURE__*/ react.forwardRef(Icon);
}
function exportedIcon(react) {
    var Icon = function () {};
    Icon.displayName = "Icon";
    return /*#__PURE__*/ react.forwardRef(Icon);
}
function effects() {
    function Icon() {}
    Icon["displayName"] = first();
    Icon.extra = second();
}
function lexical() {
    const Icon = () => {};
    Icon.displayName = "Icon";
    /*@__PURE__*/ wrap(Icon);
}
function fromFactory() {
    var Icon = /*#__PURE__*/ factory();
    Icon.extra = 1;
    Icon.displayName = "Icon";
}
function reassigned(other) {
    var Icon = () => {};
    Icon = other;
    Icon.displayName = "Icon";
}
function conditional(enabled) {
    if (enabled) { var Icon = () => {}; }
    Icon.displayName = "Icon";
}
function nested(run) {
    run(() => { Icon.displayName = "Icon"; });
    const Icon = () => {};
}
function readOnly() {
    "use strict";
    var Icon = () => {};
    Icon.name = "Icon";
}
function dynamicKey() {
    var Icon = () => {};
    Icon[key()] = value();
}
