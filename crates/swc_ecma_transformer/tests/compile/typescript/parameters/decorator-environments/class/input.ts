class B {}
class C extends B {
  constructor(public x: number) {
    @dec(super())
    class Inner {}
  }
}
