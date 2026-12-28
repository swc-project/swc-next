import { createRequire } from "node:module";

// Prettier calls print synchronously. Use the same lazy loader in every
// entry so a concurrent import cannot race the first require.
const load = createRequire(import.meta.url);
let binding;

export function getBinding() {
  return (binding ??= load("#formatter-binding"));
}
