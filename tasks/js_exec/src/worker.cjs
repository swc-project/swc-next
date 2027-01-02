const readline = require("node:readline");

// Work around a V8 bug in Node.js 24 where `super(...spread)` in a derived
// constructor skips evaluating/iterating the spread argument when the base
// class has an implicit default constructor and the isolate-wide
// `ArrayIteratorLookupChain` protector is still intact. In persistent workers,
// any earlier `vm.Context` touching `Array.prototype[Symbol.iterator]` flips
// this protector for all subsequent contexts, making test262 results depend on
// execution order. Invalidating it once in the host realm keeps all contexts
// spec-compliant and deterministic without altering any `vm.Context` intrinsics.
Array.prototype[Symbol.iterator] = Array.prototype[Symbol.iterator];

function writeResponse(res) {
    return new Promise((resolve) => {
        if (!process.stdout.write(JSON.stringify(res) + "\n")) {
            process.stdout.once("drain", resolve);
        } else {
            resolve();
        }
    });
}

(async () => {
    const rl = readline.createInterface({
        input: process.stdin,
        crlfDelay: Infinity,
    });
    for await (const line of rl) {
        if (!line) continue;
        const req = JSON.parse(line);
        const res = await handleRequest(req);
        await writeResponse(res);
    }
    process.exit(0);
})();
