class D extends B {
  constructor() {
    class X extends (function () {
      return <div />;
    })() {}
    super();
  }
}
