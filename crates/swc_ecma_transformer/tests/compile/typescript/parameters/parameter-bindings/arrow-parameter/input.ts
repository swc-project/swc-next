class B {}
class C extends B {
  constructor(public x: number) {
    ((x: number) => {
      super();
    })(99);
  }
}
