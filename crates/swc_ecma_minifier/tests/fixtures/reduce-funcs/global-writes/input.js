function send() { console.log("default"); }
globalThis.send = () => console.log("override");
send();
function f() { globalThis.f = null; return f; }
console.log(f());
var counter = 1;
function increment() { globalThis.counter++; }
increment();
console.log(counter);
var first = 1;
[globalThis.first] = [2];
console.log(first);
var second = 1;
({ second: self.second } = { second: 3 });
console.log(second);
function notify() { console.log("default"); }
this.notify = () => console.log("override");
notify();
var total = 1;
this.total = 2;
console.log(total);
const root = globalThis;
function report() { console.log("default"); }
root.report = () => console.log("override");
report();
function update() { scope.mode = "updated"; }
var mode = "initial";
var scope = this;
update();
console.log(mode);
var count = 1;
let holder;
holder = globalThis;
holder.count = 2;
console.log(count);
var level = 1;
const base = globalThis;
const copy = base;
copy.level++;
console.log(level);
var host = typeof window !== "undefined" ? window : this;
function emit() { console.log("default"); }
host.emit = () => console.log("override");
emit();
function deliver() { console.log("default"); }
Object.assign(globalThis, { deliver() { console.log("override"); } });
deliver();
var ready = 1;
Object.defineProperty(globalThis, "ready", { value: 2 });
console.log(ready);
var state = 1;
Reflect.defineProperty(root, "state", { value: 2 });
console.log(state);
var phase = 1;
Object.defineProperties(globalThis, { phase: { value: 2 } });
console.log(phase);
function relay() { console.log("default"); }
Object["assign"](globalThis, { relay() { console.log("override"); } });
relay();
function forward() { console.log("default"); }
const overrides = { forward() { console.log("override"); } };
Object.assign(globalThis, overrides);
forward();
function dispatch() { console.log("default"); }
(function (context) { context.dispatch = () => console.log("override"); })(this);
dispatch();
var tally = 1;
(function () { this.tally = 2; }).call(this);
console.log(tally);
var limit = 1;
Reflect.set(globalThis, "limit", 2);
console.log(limit);
var depth = 1;
const depthKey = "depth";
globalThis[depthKey] = 2;
console.log(depth);
function refresh() { globalThis[Symbol.for("app.cache")] = {}; }
refresh();
const marker = Symbol("marker");
function mark() { globalThis[marker] = true; }
mark();
function check() { console.log("default"); }
console.log(typeof globalThis, "fetch" in globalThis, Object.keys(globalThis).length > 0, Reflect.has(root, "fetch"));
check();
function broadcast() { console.log("default"); }
((root = globalThis) => { root.broadcast = () => console.log("override"); })();
broadcast();
function render() { console.log("default"); }
function setup(root = globalThis) { root.render = () => console.log("override"); }
setup();
render();
var port = 1;
global.port = 2;
console.log(port);
function sync() { console.log("default"); }
window.window.sync = () => console.log("override");
sync();
var retries = 1;
Function("return this")().retries = 2;
console.log(retries);
var timeout = 1;
new Function("return this")().timeout = 2;
console.log(timeout);
var theme = "default";
Object.assign(globalThis, { widgets: [] }).theme = "override";
console.log(theme);
function persist() { console.log("default"); }
const merged = Object.assign(globalThis, {});
merged.persist = () => console.log("override");
persist();
var zoom = 1;
function setZoom() { this.zoom = 2; }
setZoom();
console.log(zoom);
var scale = 1;
var setScale = function () { (() => { this.scale = 2; })(); };
setScale();
console.log(scale);
var size = 1;
function Box() { this.width = 2; }
console.log(new Box().width, size);
var tone = 1;
const palette = { apply() { this.tone = 2; } };
palette.apply();
console.log(palette.tone, tone);
