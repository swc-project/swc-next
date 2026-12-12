namespace N {
  export const enum E {
    X = 1,
  }
}
import A = N.E;
const enum F {
  Y = A.X + 1,
}
export const x = F.Y;
