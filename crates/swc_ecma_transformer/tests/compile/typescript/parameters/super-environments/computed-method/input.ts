class B {}
class C extends B {
  constructor(public x: number) {
    class Inner {
      [(super(), "m")]() {}
    }
  }
}
