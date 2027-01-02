// A context belongs to one lexical scope. Its caller performs each await so
// native async functions, generators and top-level code share the same stack.
export function _using_ctx() {
  const stack = [];
  let failed = false;
  let error;
  let needsAwait = false;
  let hasAwaited = false;

  function fail(reason) {
    error = failed ? suppress(reason, error) : reason;
    failed = true;
  }

  return {
    fail,
    value: void 0,
    use(value, isAsync) {
      if (value === null || value === void 0) {
        if (isAsync) stack.push(null);
        return value;
      }
      if (Object(value) !== value) throw new TypeError("Expected a disposable object");
      let method;
      if (isAsync) method = value[Symbol.asyncDispose || Symbol.for("Symbol.asyncDispose")];
      const fallback = method === null || method === void 0;
      if (fallback) method = value[Symbol.dispose || Symbol.for("Symbol.dispose")];
      if (typeof method !== "function") throw new TypeError("Missing dispose method");
      stack.push({ value, method, isAsync, fallback });
      return value;
    },
    // Drain synchronous entries until the caller needs to await this.value.
    // A null async resource still introduces an await before the next sync one.
    dispose() {
      this.value = void 0;
      while (stack.length) {
        const entry = stack[stack.length - 1];
        if (entry === null) {
          stack.pop();
          needsAwait = true;
          continue;
        }
        if (!entry.isAsync && needsAwait && !hasAwaited) {
          needsAwait = false;
          return true;
        }
        stack.pop();
        try {
          const result = Reflect.apply(entry.method, entry.value, []);
          if (!entry.isAsync) continue;
          // Async-from-sync disposal ignores a synchronous method's return value.
          if (!entry.fallback) this.value = result;
        } catch (reason) {
          if (!entry.isAsync || !entry.fallback) {
            fail(reason);
            continue;
          }
          this.value = Promise.reject(reason);
        }
        hasAwaited = true;
        return true;
      }
      if (needsAwait && !hasAwaited) {
        needsAwait = false;
        return true;
      }
      if (failed) throw error;
      return false;
    },
  };
}

function suppress(error, suppressed) {
  if (typeof SuppressedError === "function") return new SuppressedError(error, suppressed);
  return Object.defineProperties(new Error(), {
    name: { value: "SuppressedError", configurable: true, writable: true },
    error: { value: error, configurable: true, writable: true },
    suppressed: { value: suppressed, configurable: true, writable: true },
  });
}
