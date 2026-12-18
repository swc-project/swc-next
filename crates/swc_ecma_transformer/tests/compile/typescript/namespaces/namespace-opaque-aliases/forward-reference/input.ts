import * as remote from "pkg";
namespace N {
  export function f() {
    return value;
  }
  export import value = remote.value;
}
