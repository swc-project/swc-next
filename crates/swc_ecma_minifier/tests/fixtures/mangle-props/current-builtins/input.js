export const last = [10, 20].at(-1);
export const sorted = [3, 1, 2].toSorted();
export const options = { with: { type: "json" }, local: 1 };
export class Element { connectedCallback() {} static get observedAttributes() { return []; } }
export const format = (n) => new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 }).format(n);
export const collator = new Intl.Collator("en", { sensitivity: "base" });
export const firstErrors = (promises) => Promise.any(promises).catch((error) => error.errors);
export class Field { static formAssociated = true; static disabledFeatures = []; formResetCallback() {} formDisabledCallback(disabled) {} formAssociatedCallback(form) {} formStateRestoreCallback(state, mode) {} }
export const base64 = (bytes) => bytes.toBase64({ alphabet: "base64url", omitPadding: true });
export const decoded = (text) => Uint8Array.fromBase64(text, { lastChunkHandling: "loose" });
export const sections = (module, name) => module.customSections(name);
