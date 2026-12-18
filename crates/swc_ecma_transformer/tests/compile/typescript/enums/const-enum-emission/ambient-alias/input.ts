declare namespace N {
  const enum E {
    X = 1,
  }
}
import A = N.E;
export const x = A.X;
