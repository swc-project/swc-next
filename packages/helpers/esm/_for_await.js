import { _async_iterator } from "./_async_iterator.js";

// The iterator becomes eligible for closing only after both done and value
// have been read successfully. An abrupt body completion wins over a close
// failure, including errors thrown by a return getter.
export function _for_await(source) {
  const iterator = _async_iterator(source);
  let active = false;
  let failed = false;
  let error;
  let close;
  return {
    next() {
      active = false;
      return iterator.next();
    },
    advance(step) {
      if (iterator.check(step).done) return false;
      this.value = step.value;
      active = true;
      return true;
    },
    value: void 0,
    fail(reason) {
      if (!active) throw reason;
      failed = true;
      error = reason;
    },
    closing() {
      if (!active) return false;
      try {
        close = iterator.return;
      } catch (reason) {
        throw failed ? error : reason;
      }
      if (close) return true;
      if (failed) throw error;
      return false;
    },
    close() {
      let result;
      try {
        result = close();
      } catch (reason) {
        throw failed ? error : reason;
      }
      if (!failed) return Promise.resolve(result).then(iterator.check);
      function raise() { throw error; }
      return Promise.resolve(result).then(raise, raise);
    },
  };
}
