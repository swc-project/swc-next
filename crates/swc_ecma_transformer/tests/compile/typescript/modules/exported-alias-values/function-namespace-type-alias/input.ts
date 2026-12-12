declare function C(): void;
namespace C {
  export interface x {}
}
const A = 1;
export namespace N {
  import A = C.x;
  export const v = A;
}
