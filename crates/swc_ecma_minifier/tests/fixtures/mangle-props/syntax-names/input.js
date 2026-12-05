class Base { constructor() { this.local = 1; } }
export class Derived extends Base { constructor() { super(); this.other = 2; } }
export const child = { __proto__: new Derived() };
