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

`prettier-ignore` preserves internal whitespace and semicolons. For example,
when it covers `const f = () => { a(); b() };`, only the semicolon after
the closing brace is optional for the formatter.
The `semicolons` option applies to terminators that the surrounding statement
list or class controls. SWC keeps any separator required to parse the next
statement or field correctly.

With `semicolons: "as-needed"`, a leading semicolon stays on the
expression's line, before any inline JSDoc or optimizer annotation.
If the annotation starts on an earlier line, the preceding statement
gets the separator when one is required.

- An ignored `type T = {}` keeps its original punctuation. In
  `export type T = {}`, the export owns the terminator, so
  `semicolons: "always"` adds one.
- An ignored field keeps the spacing before a retained semicolon when
  only whitespace separates it from the field. A trailing comment can
  move after the semicolon. The class controls the separator even when
  a `prettier-ignore` comment precedes it.
- An ignored `export enum E { A }` ends at `}` in every file. The same
  rule applies to exported classes, interfaces, functions with bodies
  and namespaces with bodies.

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
