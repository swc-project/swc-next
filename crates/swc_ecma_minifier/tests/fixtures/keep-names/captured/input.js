export function run(value) {
  function read() {
    return value;
  }
  function call() {
    function value() {
      return read();
    }
    return value();
  }
  return call();
}
