import { _await } from "./_await.js";

export function _async_generator(generator, receiver, args, newTarget) {
  if (newTarget !== void 0) throw new TypeError("Async generators are not constructors");
  const iterator = Reflect.apply(generator, receiver, args);
  let head, tail;

  function settle(success, value) {
    const current = head;
    head = current.next;
    if (!head) tail = void 0;
    if (success) current.resolve(value);
    else current.reject(value);
    if (head) start();
  }

  function fail(error) {
    resume("throw", error);
  }

  function wait(value, success) {
    try {
      Promise.resolve(value).then(success, fail);
    } catch (error) {
      // PromiseResolve can fail synchronously while reading the constructor.
      fail(error);
    }
  }

  function resume(method, value) {
    try {
      const result = iterator[method](value);
      const output = result.value;
      if (result.done) {
        settle(true, result);
      } else if (output instanceof _await) {
        if (output.method === "yield") {
          settle(true, { value: output.value, done: false });
        } else {
          wait(output.value, value => resume(output.method, value));
        }
      } else {
        wait(output, value => settle(true, { value, done: false }));
      }
    } catch (error) {
      settle(false, error);
    }
  }

  function start() {
    if (head.method === "return") {
      wait(head.value, value => resume("return", value));
    } else {
      resume(head.method, head.value);
    }
  }

  function request(method, value) {
    return new Promise((resolve, reject) => {
      const entry = { method, value, resolve, reject, next: void 0 };
      if (tail) {
        tail.next = entry;
        tail = entry;
      } else {
        head = tail = entry;
        start();
      }
    });
  }

  return {
    next(value) { return request("next", value); },
    return(value) { return request("return", value); },
    throw(error) { return request("throw", error); },
    [Symbol.asyncIterator || Symbol.for("Symbol.asyncIterator")]() { return this; },
  };
}
