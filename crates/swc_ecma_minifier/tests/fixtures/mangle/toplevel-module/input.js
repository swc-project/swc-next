import { value } from "x";
const local = value + 1;
export const exported = local;
export function run(argument) {
  return local + argument;
}
class Local {}
export { Local };
