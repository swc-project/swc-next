// Start the generator inside the promise executor. Destructuring and
// default parameters can throw before the first iterator step.
export function _async(generator, receiver, args, newTarget) {
  if (newTarget !== void 0) throw new TypeError("Async functions are not constructors");
  return new Promise((resolve, reject) => {
    const iterator = Reflect.apply(generator, receiver, args);
    function step(method, input) {
      let result;
      try {
        result = iterator[method](input);
      } catch (error) {
        reject(error);
        return;
      }
      if (result.done) {
        resolve(result.value);
        return;
      }
      try {
        Promise.resolve(result.value).then(resume, fail);
      } catch (error) {
        fail(error);
      }
    }
    function resume(value) {
      step("next", value);
    }
    function fail(error) {
      step("throw", error);
    }
    resume();
  });
}
