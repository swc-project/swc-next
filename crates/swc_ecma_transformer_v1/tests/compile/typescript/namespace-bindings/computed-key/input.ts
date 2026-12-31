const key = "outer";

namespace N {
  export const key = "inner";
  export const count = 1;
  const { [key]: [value = count] } = { inner: [], outer: [99] };
  console.log(value);
}
