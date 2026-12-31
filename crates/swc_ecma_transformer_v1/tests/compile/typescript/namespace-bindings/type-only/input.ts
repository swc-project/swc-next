namespace N {
  export namespace X {
    export type T = number;
  }
  const X = 7;
  const { [X]: value, fallback = X } = { 7: 1 };
  console.log(value, fallback);
}
