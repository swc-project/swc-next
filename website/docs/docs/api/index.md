---
title: API reference
description: JavaScript interfaces for parsing, AST traversal, code generation, transformation, and minification.
---

# API reference

Parse source text into an AST compatible with [ESTree](https://github.com/estree/estree), inspect or edit its nodes, generate code, transform JavaScript and TypeScript, or minify JavaScript directly with SWC Next's JavaScript packages.

## JavaScript

| API | Functions and types |
| --- | --- |
| [Core](/api/javascript/core) | Node.js and browser packages, exports, and WebAssembly initialization |
| [Parser](/api/javascript/parser) | `parseSync`, parser options, results, and diagnostics |
| [Walk](/api/javascript/walk) | `walk`, visitor hooks, traversal context, and `createWalker` |
| [Generator](/api/javascript/generator) | `generateSync`, formatting options, and generated output |
| [Transformer](/api/javascript/transformer) | `transformSync`, transform options, source maps, and diagnostics |
| [Minifier](/api/javascript/minifier) | `minifySync`, compression and mangling options, source maps, and diagnostics |
| [AST types](/api/javascript/types) | Node declarations and source positions |
| [Semantic](/api/javascript/semantic) | Read-only scopes, bindings, references, and UID generation |

## Compiler components

[Compiler components](/api/components/) operate on the flat AST to resolve names, lower syntax, optimize programs, and generate declarations.
