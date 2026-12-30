# @swc-next/formatter

Encode Prettier documents and print them with SWC's native or WebAssembly
bindings for Node.js. For source files, start with the
[language plugins](../formatter-prettier-plugin).

## Printing a document

The [encoder](src-js/document.d.ts) works without loading a binding.
Use a matching [printer](src-js/index.d.ts) for the resulting buffer.
The API and binary format are experimental. Keep package versions in sync.

```js
import { printDocBufferSync } from "@swc-next/formatter";
import { encodeDoc } from "@swc-next/formatter/document";

const { buffer } = encodeDoc(["hello", { type: "line", hard: true }, "world"]);
const text = printDocBufferSync(buffer);
// "hello\nworld"
```

Use `printDocBufferWithCursorSync` when the document contains cursor
markers and you need their positions in UTF-16 code units.

## Range formatting

Pass the complete source to both calls. The language plugin expands a
half-open UTF-16 selection to complete syntax. The printer uses the
original line prefix to place the replacement.

```js
import { formatRange } from "@swc-next/formatter-prettier-plugin/javascript/native";
import { printRange } from "@swc-next/formatter";

const source = "const xs=get();\n[0].forEach(log);";
const document = formatRange(source, { start: 6, end: 8 }, {
  semicolons: "as-needed",
});
const edit = printRange(source, document, { lineWidth: 80, indentWidth: 2 });
const result = edit
  ? source.slice(0, edit.start) + edit.replacement + source.slice(edit.end)
  : source;
// "const xs = get();\n[0].forEach(log);"
```

Apply the returned bounds, which can include a separator needed by the
next statement. `printRange` returns `null` when no edit is needed.
Set width and indentation on the printer. If the input can contain JSX,
pass the same `lineEnding` to both calls to preserve attribute values.

## Testing

Build the bindings, then run `pnpm --filter @swc-next/formatter test`
from the workspace root. Use `test:wasm` to exercise WebAssembly.
