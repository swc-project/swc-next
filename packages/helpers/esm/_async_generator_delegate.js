import { _async_iterator } from "./_async_iterator.js";
import { _await } from "./_await.js";

// A synchronous yield* first yields a request for the async iterator step.
// On resumption it receives the settled iterator result, including done.
export function _async_generator_delegate(source) {
  const iterator = _async_iterator(source);
  let waiting = false;
  function step(method, input) {
    if (waiting) {
      waiting = false;
      if (method === "throw") throw input;
      // Async delegation forwards the iterator's value without awaiting
      // it a second time. Read each result accessor exactly once.
      const result = iterator.check(input);
      if (result.done) return { done: true, value: result.value };
      return { done: false, value: new _await(result.value, "yield") };
    }
    const fn = iterator[method];
    let result;
    if (fn) {
      result = fn(input);
    } else if (method === "return") {
      return { done: true, value: input };
    } else {
      const close = iterator.return;
      result = Promise.resolve(close && close()).then(() => {
        throw new TypeError("The iterator does not provide a throw method");
      });
    }
    waiting = true;
    return { done: false, value: new _await(result, method === "return" ? "return" : "next") };
  }
  return {
    next(input) { return step("next", input); },
    throw(error) { return step("throw", error); },
    return(value) { return step("return", value); },
    [Symbol.iterator]() { return this; },
  };
}
