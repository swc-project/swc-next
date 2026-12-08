export class A {
  #value = 1;
  #count;
  static #instances = 0;
  get #double() { return this.#value * 2; }
  #log(message) { return message + this.#value + this.#value; }
  has(other) { return #value in other; }
  inner() {
    return class extends Base {
      #value = 2;
      #own;
      read(outer) { return [outer.#count, this.#value, this.#own]; }
    };
  }
  run() { return [this.#double, this.#log("a"), A.#instances]; }
}
export class B { #value; read() { return this.#value; } }
