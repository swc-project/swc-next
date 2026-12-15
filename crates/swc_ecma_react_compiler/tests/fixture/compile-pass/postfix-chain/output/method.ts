import { c as _c } from "react/compiler-runtime";
export function useValue(list: any) {
    "use memo";
    const $ = _c(2);
    let t0;
    if ($[0] !== list?.profile) {
        t0 = list?.profile.getName();
        $[0] = list?.profile;
        $[1] = t0;
    } else {
        t0 = $[1];
    }
    return t0;
}
