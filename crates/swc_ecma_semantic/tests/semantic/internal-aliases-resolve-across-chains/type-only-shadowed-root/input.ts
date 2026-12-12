namespace B { export const v = 1; }
namespace Outer {
  namespace N { export interface T {} }
  import B = N.T;
  import A = B;
  export const x = A;
}
