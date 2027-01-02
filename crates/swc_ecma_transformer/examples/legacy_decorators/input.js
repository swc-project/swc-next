function readonly(target, key, descriptor) {
  descriptor.writable = false;
}

export class Counter {
  @readonly
  increment() {
    return this.count + 1;
  }
}
