// Normalize both iterator protocols. Only a sync iterator requires
// unwrapping the value of each iterator result.
export function _async_iterator(source) {
  const method = source[Symbol.asyncIterator || Symbol.for("Symbol.asyncIterator")];
  const sync = method === null || method === void 0;
  const iterator = check(Reflect.apply(sync ? source[Symbol.iterator] : method, source, []));
  const advance = iterator.next;

  function check(value) {
    if (Object(value) !== value) throw new TypeError("Iterator result is not an object");
    return value;
  }

  function invoke(fn, args, closing) {
    if (!sync) return Reflect.apply(fn, iterator, args);
    try {
      const result = check(Reflect.apply(fn, iterator, args));
      return unwrap(!!result.done, result.value, closing);
    } catch (reason) {
      return Promise.reject(reason);
    }
  }

  function unwrap(done, value, closing) {
    function fail(reason) {
      if (!done && !closing) {
        try {
          const close = iterator.return;
          if (close != null) Reflect.apply(close, iterator, []);
        } catch (_) {
          // The original rejection wins over a failure while closing.
        }
      }
      throw reason;
    }

    let pending;
    try {
      pending = Promise.resolve(value);
    } catch (reason) {
      // Close immediately, before the rejected step reaches the loop.
      return fail(reason);
    }
    return pending.then(value => ({ value, done }), fail);
  }

  return {
    next(...args) { return invoke(advance, args); },
    get return() {
      const close = iterator.return;
      if (close != null) return (...args) => invoke(close, args, true);
    },
    get throw() {
      const fail = iterator.throw;
      if (fail != null) return (...args) => invoke(fail, args);
    },
    check,
  };
}
