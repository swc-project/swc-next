import type { JsPlugin } from "@swc-next/core";

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties/transform/src/lib.rs#L21>
 */
export interface Options {
  /**
   * Regular expression patterns (as strings) matching JSX attribute names to remove.
   * Defaults to `["^data-test"]`.
   */
  properties?: readonly string[];
}

const DEFAULT_PROPERTIES = ["^data-test"] as const;

/**
 * SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties/transform/src/lib.rs#L26>
 * WASM plugin entry: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties/src/lib.rs#L8>
 */
export function reactRemoveProperties(options: Options = {}): JsPlugin {
  const rawProperties =
    options.properties && options.properties.length > 0
      ? options.properties
      : DEFAULT_PROPERTIES;

  const properties = rawProperties.map((pattern) => new RegExp(pattern));

  // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties/transform/src/lib.rs#L48>
  const shouldRemoveProperty = (name: string): boolean =>
    properties.some((pattern) => pattern.test(name));

  return {
    name: "@swc-next/plugin-react-remove-properties",
    stage: "afterParse",
    visitor: {
      // SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties/transform/src/lib.rs#L56>
      JSXOpeningElement(node) {
        const { attributes } = node;
        let filtered: typeof attributes | undefined;
        for (let i = 0; i < attributes.length; i++) {
          const attr = attributes[i];
          const remove =
            attr.type === "JSXAttribute" &&
            attr.name.type === "JSXIdentifier" &&
            shouldRemoveProperty(attr.name.name);
          if (remove) {
            filtered ??= attributes.slice(0, i);
          } else if (filtered !== undefined) {
            filtered.push(attr);
          }
        }
        if (filtered !== undefined) {
          node.attributes = filtered;
        }
      },
    },
  };
}

export default reactRemoveProperties;
