export class Counter {
  #value = 0;
  static step = 1;
  #increment() {
    this.#value += Counter.step;
  }
  next() {
    this.#increment();
    return this.#value;
  }
}
