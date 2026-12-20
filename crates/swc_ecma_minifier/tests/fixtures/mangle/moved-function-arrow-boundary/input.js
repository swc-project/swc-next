g(function () {
    var a = get();
    const h = () => log(a);
    function run() {
        log(a);
        h();
    }
    g(x => {
        run();
        log(x);
    });
});
