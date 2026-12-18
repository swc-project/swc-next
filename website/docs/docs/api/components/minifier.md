---
title: Minifier
description: Compress JavaScript expressions, remove unused local variables, and shorten local names.
---

# Minifier

:::warning
The minifier is under active development. Its optimizations, behavior, and options are incomplete and may change.
:::

The minifier shortens expressions and removes unused local variables. It also mangles names by default: it shortens the names of local bindings. Top-level names and the bindings that `eval` or a `with` statement can see keep their names. Set `MinifierOptions { mangle: None, .. }` to keep all names. Compression can be combined with compact printing.

## Example

The output uses the default options.

```js filename="input.js"
function choose(value) {
  return value ? [true] : { flag: false };
}
```

```js filename="output.js"
function choose(e){return e?[!0]:{flag:!1}}
```
