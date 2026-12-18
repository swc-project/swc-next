class B {}
class C extends B {
  constructor(public x: number) {
    {
      super();
      let x = 99;
    }
  }
}
