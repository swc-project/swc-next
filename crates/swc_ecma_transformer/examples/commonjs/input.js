import { increment } from "./counter.js";

export let count = 0;
export function next() {
  count = increment(count);
}
