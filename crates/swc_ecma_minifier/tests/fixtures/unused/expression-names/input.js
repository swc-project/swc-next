export const a = function named() {};
export const b = function recursive(n) {
  return n ? recursive(n - 1) : 0;
};
export const c = class Named {};
export const d = class Self {
  static create() {
    return new Self();
  }
};
