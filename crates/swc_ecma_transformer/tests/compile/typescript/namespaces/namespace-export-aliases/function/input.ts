declare namespace N {
  function f(): number;
  export { f as g };
}
namespace N {
  export function f() {
    return 42;
  }
  export namespace M {
    export function h() {
      return g;
    }
  }
}
