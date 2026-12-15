# `@swc-next/plugin-react-remove-properties`

SWC Next JS plugin that strips matching JSX attributes before JSX lowering.

Ported from [`@swc/plugin-react-remove-properties`](https://github.com/swc-project/plugins/tree/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties).

## Usage

```js
import { transformSync } from "@swc-next/core";
import reactRemoveProperties from "@swc-next/plugin-react-remove-properties";

const { code } = transformSync('<div id="app" data-testid="hero" />', {
  filename: "App.tsx",
  plugins: [reactRemoveProperties()],
});
```

Pass custom regex patterns (as strings) via `properties`:

```js
reactRemoveProperties({
  properties: ["^data-test", "^data-cy$"],
});
```

## Testing

```bash
pnpm --filter @swc-next/plugin-react-remove-properties test
```
