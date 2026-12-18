namespace N {
  export namespace M {
    export const x = 42;
  }
}
import Alias = N.M;
enum E {
  A = Alias.x,
  B,
}
