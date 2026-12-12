let seen: boolean;
namespace N.M {
  export const x = 1;
  const original = M;
  Object.defineProperty(N, "M", { value: {}, configurable: true });
  seen = M === original;
}
