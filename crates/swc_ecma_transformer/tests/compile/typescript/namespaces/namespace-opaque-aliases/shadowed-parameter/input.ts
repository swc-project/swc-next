import * as remote from "pkg";
namespace N {
  export import value = remote.value;
  export function f(value: number) {
    return value;
  }
}
