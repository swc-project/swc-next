namespace N {
  export const enum E {
    X = 1,
  }
}
import A = N.E;
import B = A;
export const x = B.X;
