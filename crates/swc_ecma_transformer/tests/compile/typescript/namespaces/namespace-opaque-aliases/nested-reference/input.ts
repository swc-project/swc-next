import * as remote from "pkg";
namespace N {
  export import value = remote.value;
  export namespace M {
    export const result = value;
  }
}
