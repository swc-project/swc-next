// Interleave synthetic defaults with real elements. Forward the original
// iterator results unchanged so elisions still skip reading the value.
export function _iterable_with_gaps(source, gaps) {
  return {
    [Symbol.iterator]() {
      const iterator = source[Symbol.iterator]();
      const advance = iterator.next;
      let index = 0;
      let pending = 0;
      return {
        next() {
          if (pending > 0) {
            pending--;
            return { value: void 0, done: false };
          }
          if (index < gaps.length) pending = gaps[index++];
          return Reflect.apply(advance, iterator, []);
        },
        return() {
          const close = iterator.return;
          if (close === null || close === void 0) return { done: true };
          return Reflect.apply(close, iterator, []);
        },
      };
    },
  };
}
