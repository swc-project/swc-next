class Base{constructor(){this.h=1}}export class Derived extends Base{constructor(){super(),this.i=2}}export const child={__proto__:new Derived};
