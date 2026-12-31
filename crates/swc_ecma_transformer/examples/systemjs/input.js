import { step } from "./settings.js";

export let count = 0;
export function advance() {
  count += step;
}
