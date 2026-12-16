---
title: Isolated declarations
description: Generate TypeScript declaration files.
---

# Isolated declarations

Isolated declaration generation produces `.d.ts` output describing a module's public types. It retains declaration signatures and removes implementations, without full TypeScript type checking.

## Example

```ts filename="input.ts"
export function greet(name: string): string {
  return "Hello, " + name;
}
```

```ts filename="output.d.ts"
export declare function greet(name: string): string;
```
