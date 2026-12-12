class B {}
class C extends B {
  constructor(public x: number) {
    class Inner {
      method(@dec(super()) ...args: number[]) {}
    }
  }
}
