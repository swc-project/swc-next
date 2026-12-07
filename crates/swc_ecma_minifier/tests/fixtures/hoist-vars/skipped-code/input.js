export function skipped(p, x) {
    if (false) {
        var unused = !x;
        const copy = unused;
    } else {
        log(p);
    }
    return x;
}
