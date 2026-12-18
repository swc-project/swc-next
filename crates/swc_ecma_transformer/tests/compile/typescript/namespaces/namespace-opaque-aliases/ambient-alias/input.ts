import * as remote from "pkg";
declare namespace N {
  import value = remote.value;
  export { value as x };
}
namespace N {
  export function f() {
    return x;
  }
}
