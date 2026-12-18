namespace N {
  export const x: number = 42;
}
import X = N.x;
enum E {
  A = X,
}
