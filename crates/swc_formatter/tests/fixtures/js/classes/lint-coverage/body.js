function make() {
    // eslint-disable-next-line no-restricted-syntax
    class Foo extends Bar {
        constructor(a,b){ super(a,b) }
        run() { return this.a+this.b }
    }
    return Foo
}
