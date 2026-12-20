function setup(dep) {
    function h(x) {
        dep(x);
    }
    listen(function () {
        const opts = [1];
        const cb = h;
        cb(...opts);
    });
}
