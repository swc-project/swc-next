import { initial as initialValue } from "state";
let currentValue = initialValue;
export function update(value) {
  currentValue = value;
}
export { currentValue, currentValue as "current-value", initialValue as start };
export { currentValue as original } from "state";
