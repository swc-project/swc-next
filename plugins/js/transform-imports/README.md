# `@swc-next/plugin-transform-imports`

SWC Next JS plugin that rewrites module imports, re-exports, and dynamic imports into granular paths.

Ported from [`@swc/plugin-transform-imports`](https://github.com/swc-project/plugins/tree/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports).

## Usage

```js
import { transformSync } from "@swc-next/core";
import transformImports from "@swc-next/plugin-transform-imports";

const { code } = transformSync('import { Grid, Row } from "react-bootstrap";', {
  filename: "App.tsx",
  plugins: [
    transformImports({
      "react-bootstrap": {
        transform: "react-bootstrap/lib/{{member}}",
      },
    }),
  ],
});
```

Supported template placeholders and helpers:
- `{{member}}`, `{{matches.[N]}}`, `{{memberMatches.[N]}}`
- `lowerCase`, `upperCase`, `camelCase`, `kebabCase`

## Testing

```bash
pnpm --filter @swc-next/plugin-transform-imports test
```
