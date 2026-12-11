import invariant from"invariant";export function f(a,r){return invariant(a,"message"),invariant(a(),r),Math.floor(a),Math.floor(r()),a?1:r}
