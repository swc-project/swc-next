namespace N {
  export const x = 42;
}
import X = N.x;
const y = X;
enum E {
  A = y,
  B,
}
