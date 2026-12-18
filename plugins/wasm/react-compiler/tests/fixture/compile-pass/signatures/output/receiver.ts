import { c as _c } from "react/compiler-runtime";
import * as React from "react";
export function useClickHandler() {
    const $ = _c(1);
    const [, setCount] = React.useState(0);
    let t0;
    if ($[0] === Symbol.for("react.memo_cache_sentinel")) {
        t0 = function handleClick(this: HTMLElement) {
            setCount(_temp);
        };
        $[0] = t0;
    } else {
        t0 = $[0];
    }
    const handleClick = t0;
    return handleClick;
}
function _temp(count) {
    return count + 1;
}
