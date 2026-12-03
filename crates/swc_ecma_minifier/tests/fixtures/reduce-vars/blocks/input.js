export function block() {
    {
        var a = "a";
    }
    return a;
}
export function kept() {
    var test = "test";
    if (test === "test") {
        var meat = "beef";
        if (meat === "pork") console.log("unreachable");
        else var pork = "bad";
    }
    return pork;
}
export function hoistedCall() {
    {
        log();
        var b = "b";
        function log() {
            console.log(b);
        }
    }
}
export function labeled() {
    label: {
        if (Math.random()) break label;
        var c = "c";
    }
    return c;
}
