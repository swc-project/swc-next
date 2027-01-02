// Keep live default exports on marked modules. A default-only import of a
// CommonJS value never needs to enumerate its properties.
export function _module_default(value) {
  return value && value.__esModule ? value : { default: value };
}
