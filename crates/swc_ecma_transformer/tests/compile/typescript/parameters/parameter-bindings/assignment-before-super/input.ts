class B {}
class C extends B {
  constructor(public x: number) {
    x = 2;
    super();
  }
}
