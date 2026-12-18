class B {}
class C extends B {
  constructor(public x: number) {
    super();
    class Inner extends B {
      constructor() {
        super();
      }
    }
  }
}
