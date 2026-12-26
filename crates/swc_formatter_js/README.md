# swc_formatter_js

JavaScript, JSX, TypeScript, and TSX document production for SWC Next. Converts source text or an existing program AST into document IR for shared formatting sessions. Source-to-string and AST-to-string formatting live in [`swc_formatter`](../swc_formatter).

**Experimental and unstable.** Syntax support is incomplete, and output can differ from Prettier. Unsupported syntax returns an error.

## Usage

```rust
use swc_next_formatter_host::FormatSession;
use swc_next_formatter_js::{EcmaDocumentProducer, SyntaxOptions};

let session = FormatSession::default();
let producer = EcmaDocumentProducer::default();
let document = session.produce(&producer, "const answer=42", &SyntaxOptions::default())?;
let encoded = document.encode();
```

See the [crate API](src/lib.rs) for formatting options and AST input requirements.

## Ignored statements and fields

`prettier-ignore` preserves the body of a statement or class field, including
its internal whitespace. The surrounding statement list or class places the
semicolon before trailing comments. A directive that targets the separator
itself keeps it in place.

SWC applies the semicolon setting only where the grammar allows a statement
or field to take a terminator. This rule applies regardless of file extension
or whether the declaration is ambient.

With `semicolons: "always"`, SWC adds a semicolon to an ignored
`export type T = {}`. An ignored `export enum E { A }` is complete at `}`,
as are exported classes, interfaces, functions with bodies and namespaces
with bodies.

[Prettier 3.10.2](https://github.com/prettier/prettier/pull/20557) adds a
semicolon after the enum, creating a separate empty statement. SWC avoids
creating that statement even where it would be legal. In a `.d.ts` file,
for example, TypeScript rejects the empty statement with TS1036.

## Testing

Module unit tests cover internal document construction. API and fixture tests live in [`swc_formatter`](../swc_formatter/tests).

```sh
cargo test -p swc_next_formatter_js --locked
```

See the [test documentation](../swc_formatter/tests) for fixtures and Prettier conformance coverage.
