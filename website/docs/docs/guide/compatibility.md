---
title: Compatibility
description: Compatibility with SWC APIs, configuration, plugins, capabilities, and ESTree tooling.
---

# Compatibility

SWC Next is a ground-up rewrite with its own Rust crates, JavaScript packages, configuration model, AST format, and plugin system. It is not a drop-in replacement for SWC.

## Relationship with SWC

The long-term goal is for SWC Next to replace SWC. Reaching that point requires complete, reliable functionality and broad community adoption and migration, so SWC Next will remain a separate set of packages (`@swc-next/*`) in the long term.

## Capabilities

SWC Next selects modern, commonly used capabilities from SWC and provides equivalent implementations aligned with modern standards and defaults (for example, TypeScript, React/JSX, decorators, and module transforms).

Older or specialized transforms—such as ES6-to-ES5 lowering, Jest transforms, and other legacy or framework-specific transforms—are not built into core and will be provided through official plugins.

## SWC

### APIs

SWC Next's Rust crates and JavaScript packages (`@swc-next/core`) are separate from SWC's crates and [`@swc/core`](https://swc.rs/docs/usage/core). Their public APIs and AST types are not compatible.

| Capability | SWC Next API |
| --- | --- |
| Parsing | [`parseSync`](/api/javascript/parser) parses JavaScript and TypeScript into an AST. |
| AST traversal and editing | [`walk`](/api/javascript/walk) visits and modifies AST nodes. |
| Code generation | [`generateSync`](/api/javascript/generator) prints an AST as source code. |
| Transformation | [`transformSync`](/api/javascript/transformer) compiles TypeScript, JSX, decorators, modules, and modern JavaScript syntax with optional source maps. |
| Minification | [`minifySync`](/api/javascript/minifier) compresses and mangles JavaScript via `@swc-next/minifier`. |

### Configuration

SWC Next uses its own component-based options for parser, transformer, minifier, and generator stages. It does not load [`.swcrc` files](https://swc.rs/docs/configuration/swcrc) and is not configuration-compatible with SWC.

Comprehensive migration documentation is planned to help users move from SWC configurations. Available options are documented in the [Parser](/api/javascript/parser), [Generator](/api/javascript/generator), [Transformer](/api/javascript/transformer), and [Minifier](/api/javascript/minifier) references.

### Plugins

Existing SWC WebAssembly plugins target SWC's AST and ABI and cannot be loaded directly in SWC Next. Equivalent plugin capabilities will be provided through SWC Next's own plugin ecosystem, including JavaScript plugins built with [`walk`](/api/javascript/walk).

## AST format

The JavaScript API produces ASTs compatible with the [ESTree specification](https://github.com/estree/estree), using [typescript-eslint's AST format](https://typescript-eslint.io/packages/typescript-estree/ast-spec/) for TypeScript and JSX nodes.

This differs from SWC's AST format, so existing AST visitors and transformations need adaptation. The JavaScript packages export [AST types](/api/javascript/types) for working with these nodes.
