import { c as _c } from "react/compiler-runtime";
export default function useResponse<R>(value: R): R;
export default function useResponse<R, T>(value: R, map: (value: R) => T): T;
export default function useResponse<R, T>(value: R, map?: (value: R) => T): R | T {
    "use memo";
    const $ = _c(3);
    let t0;
    if ($[0] !== map || $[1] !== value) {
        t0 = map ? map(value) : value;
        $[0] = map;
        $[1] = value;
        $[2] = t0;
    } else {
        t0 = $[2];
    }
    return t0;
}
