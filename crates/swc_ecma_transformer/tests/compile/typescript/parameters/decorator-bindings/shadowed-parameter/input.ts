class B {}
class C extends B {
  constructor(public x: number) {
    {
      let x = 99;
      @dec(super())
      class Inner {}
    }
  }
}
