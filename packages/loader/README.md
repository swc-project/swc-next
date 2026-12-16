# `@swc-next/loader`

Webpack and Rspack loader powered by `@swc-next/core`.

## Usage

```js
// webpack.config.js / rspack.config.js
export default {
  module: {
    rules: [
      {
        test: /\.[cm]?[jt]sx?$/,
        exclude: /node_modules/,
        use: {
          loader: "@swc-next/loader",
          options: {
            transformer: {
              target: "es2022",
            },
          },
        },
      },
    ],
  },
};
```

## Options

`@swc-next/loader` accepts all `TransformApiOptions` from `@swc-next/core`.

When omitted:

- `filename` defaults to the loader's `resourcePath`, which `@swc-next/core` uses to infer language and source type.
- `sourceMap` defaults to the bundler's `this.sourceMap` flag. Generated source maps are passed to the bundler callback as Source Map v3 objects.
- `inputSourceMap` defaults to the source map from the previous loader. When source maps are enabled, the generated source map is composed with it and points to the original sources.

## Customization

Use `createLoader` to wrap `@swc-next/loader` with custom per-file option resolution or output post-processing:

```js
import { createLoader } from "@swc-next/loader";

export default createLoader({
  options(options, context) {
    return { ...options, comments: "none" };
  },
});
```

The `options` hook receives these defaults on its input options object. A hook that returns a new object must copy them, for example with `...options`, to keep them.

The `result` hook receives the map after composition with the previous loader's source map, so the hook must not compose `inputSourceMap` again. To get a map to the loader's direct input instead, return `inputSourceMap: null` from the `options` hook.

## Limitations

- Execution is synchronous (`transformSync`); async `transform` and a `sync` toggle are not yet available.

## Testing

```sh
pnpm --filter @swc-next/loader test
```
