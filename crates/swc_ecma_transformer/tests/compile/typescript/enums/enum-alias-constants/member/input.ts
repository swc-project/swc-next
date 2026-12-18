namespace N {
  export const x = 42;
}
import X = N.x;
enum E {
  A = X,
  B,
}
