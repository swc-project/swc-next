namespace N {
  export const count = 1;
  const { value = count } = {};

  function read(count: number) {
    const { value = count } = {};
    return value;
  }
  console.log(value, read(7));
}
