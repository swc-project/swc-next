namespace N {
  export const count = 1;
  export let { value = count } = {};
  for (const [next = ++value] of [[]]) {
    console.log(next);
  }
}
