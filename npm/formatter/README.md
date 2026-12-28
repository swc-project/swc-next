# @swc-next/formatter

Document encoding and printing for SWC Next, with native and WebAssembly bindings for Node.js. Supports Prettier Docs, layout options, and cursor positions.

**Experimental and unstable.** APIs, document formats, and output may change.

## Usage

```js
import { encodeDoc } from "@swc-next/formatter/document";
import { printDocBufferSync } from "@swc-next/formatter";

const { buffer } = encodeDoc(["hello", { type: "line", hard: true }, "world"]);
console.log(printDocBufferSync(buffer));
```

Document buffers require matching package versions. The document encoder can be used without loading a native or WebAssembly binding. See the [printing API](src-js/index.d.ts) and [encoder API](src-js/document.d.ts).

### Range formatting

Pass the complete source and a half-open UTF-16 selection to the language plugin. It returns the actual replacement bounds and an unprinted SWCD buffer. Pass that result and the same source to `printRange` to obtain a text edit. Set line width and indentation on `printRange`. When JavaScript, markup, or Markdown can contain JSX, pass the same `lineEnding` to both calls to preserve literal newlines in attributes.

```js
import { formatRange } from "@swc-next/formatter-prettier-plugin/javascript/native";
import { printRange } from "@swc-next/formatter";

const source = "const xs=get();\n[0].forEach(log);";
const layout = { lineWidth: 80, indentWidth: 2 };
const document = formatRange(source, { start: 6, end: 8 }, {
  semicolons: "as-needed",
});
const edit = printRange(source, document, layout);
// { start: 0, end: 15, replacement: "const xs = get();" }
```

`printRange` returns `null` for an empty, ignored, or unchanged selection. Apply a returned edit to the original source using its `start` and `end`. The host accepts the same document shape from other language plugins.

For Markdown, import `formatRange` from `@swc-next/formatter-prettier-plugin/markdown/native` and pass the resulting block range to the same `printRange` function.

## Testing

API tests cover document encoding, layout options, string handling, errors, and cursor positions.

From the workspace root, run `pnpm --filter @swc-next/formatter test` for native API tests, or `pnpm --filter @swc-next/formatter test:wasm` with WebAssembly bindings built.
