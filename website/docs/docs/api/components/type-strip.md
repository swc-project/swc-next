---
title: Type strip
description: Remove erasable TypeScript syntax while preserving source positions.
---

# Type strip

Type stripping replaces erasable TypeScript syntax with spaces, preserving UTF-16 offsets and line breaks. 

## Example

```ts filename="input.ts"
let value: number = 1;
```

```js filename="output.js"
let value         = 1;
```
