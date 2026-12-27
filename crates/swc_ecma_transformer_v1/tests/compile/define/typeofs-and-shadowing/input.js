const a = typeof window;
function f(window, __DEV__) {
  return [typeof window, __DEV__];
}
function g() {
  let process = {};
  return process.env.x;
}
const globalDev = __DEV__;
process.env.x = "foo";
delete process.env.x;
process.env[__KEY__] = 1;
getObj(__KEY__).x = 2;
const b = process.env.x;
const opt1 = obj?.prop;
const opt2 = obj.prop?.trim();
