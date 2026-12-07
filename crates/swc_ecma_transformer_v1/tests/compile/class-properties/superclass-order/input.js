class C extends base() {
    [key()] = 1;
}
const K = class Inner extends base(() => Inner) {
    [key()] = 1;
};
