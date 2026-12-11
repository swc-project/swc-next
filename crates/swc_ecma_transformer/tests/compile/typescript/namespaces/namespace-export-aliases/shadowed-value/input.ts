declare namespace N {
  const a: number;
  export { a as x };
}
namespace N {
  export function f() {
    const x = 7;
    return x;
  }
}
