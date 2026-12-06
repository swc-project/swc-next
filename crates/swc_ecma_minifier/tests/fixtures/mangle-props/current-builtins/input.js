export const last = [10, 20].at(-1);
export const sorted = [3, 1, 2].toSorted();
export const options = { with: { type: "json" }, local: 1 };
export class Element { connectedCallback() {} static get observedAttributes() { return []; } }
export const format = (n) => new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 }).format(n);
export const collator = new Intl.Collator("en", { sensitivity: "base" });
