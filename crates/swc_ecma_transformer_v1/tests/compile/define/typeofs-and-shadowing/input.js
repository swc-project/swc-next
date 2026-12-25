const a = typeof window;
function f(window) {
  return typeof window;
}
process.env.x = "foo";
delete process.env.x;
const b = process.env.x;
