import { c as _c } from "react/compiler-runtime";
import type Lib = require("shared-runtime");
export function Card(t0: Lib.Props) {
    const $ = _c(2);
    const { value } = t0;
    let t1;
    if ($[0] !== value) {
        t1 = <article>{value}</article>;
        $[0] = value;
        $[1] = t1;
    } else {
        t1 = $[1];
    }
    return t1;
}
