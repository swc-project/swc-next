import * as remote from "pkg";
namespace N {
  export import value = remote.value;
  export function f() {
    return value;
  }
}
