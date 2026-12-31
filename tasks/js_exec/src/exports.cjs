const fs = require("node:fs");
const path = require("node:path");
const { inspect, isDeepStrictEqual, types } = require("node:util");
const vm = require("node:vm");

const sources = new Map();

class HelperError extends Error {}

function readHelper(file) {
    if (!sources.has(file)) {
        try {
            sources.set(file, fs.readFileSync(file, "utf8"));
        } catch (error) {
            throw new HelperError("Cannot load SWC helper. " + error.message);
        }
    }
    return sources.get(file);
}

// Cache text only. Linked modules and their intrinsics belong to one realm.
function helperLinker(context, workspace) {
    const modules = new Map();
    return function link(specifier, parent) {
        let file;
        const helper = /^@swc\/helpers\/_\/(_\w+)$/.exec(specifier);
        if (workspace && helper) {
            const dir = process.env.SWC_HELPERS_DIR ||
                path.join(workspace, "tasks/testsuite/fixtures/swc/packages/helpers/esm");
            file = path.resolve(dir, helper[1] + ".js");
        } else if (workspace && specifier === "@swc-next/helpers") {
            file = path.join(workspace, "packages/helpers/esm/index.js");
        } else if (parent && modules.get(parent.identifier) === parent && /^\.\/_\w+\.js$/.test(specifier)) {
            file = path.join(path.dirname(parent.identifier), specifier);
        } else {
            throw new Error("Unsupported import " + specifier);
        }
        if (!modules.has(file)) {
            modules.set(file, new vm.SourceTextModule(readHelper(file), { context, identifier: file }));
        }
        return modules.get(file);
    };
}

// Generated require calls use literal helper specifiers. Link their ESM
// sources before entering the synchronous CommonJS wrapper.
async function commonJsRequire(context, link, source, timeout) {
    const namespaces = vm.runInContext("Object.create(null)", context);
    const imports = /\brequire\(\s*["'](@swc-next\/helpers|@swc\/helpers\/_\/_\w+)["']\s*\)/g;
    for (const [, specifier] of source.matchAll(imports)) {
        if (Object.hasOwn(namespaces, specifier)) continue;
        const runtime = link(specifier);
        if (runtime.status === "unlinked") await runtime.link(link);
        await runtime.evaluate({ timeout });
        namespaces[specifier] = runtime.namespace;
    }
    return vm.compileFunction(
        "return function require(name) {\n" +
            "  if (modules[name]) return modules[name];\n" +
            "  throw new Error('Unsupported require ' + name);\n" +
            "}",
        ["modules"],
        { parsingContext: context },
    )(namespaces);
}

async function evaluate({ entry, source, workspace, timeoutMs }) {
    const context = vm.createContext();
    const objectPrototype = vm.runInContext("Object.prototype", context);
    const link = helperLinker(context, workspace);
    const filename = path.resolve(entry);
    let value;
    if (entry.endsWith(".mjs")) {
        const mod = new vm.SourceTextModule(source, { context, identifier: filename });
        await mod.link(link);
        await mod.evaluate({ timeout: timeoutMs });
        if (!Object.hasOwn(mod.namespace, "default")) throw new Error("Missing default export");
        value = mod.namespace.default;
    } else {
        const mod = vm.runInContext("({ exports: {} })", context);
        const load = await commonJsRequire(context, link, workspace ? source : "", timeoutMs);
        const run = vm.compileFunction(
            source,
            ["exports", "require", "module", "__filename", "__dirname"],
            { parsingContext: context, filename },
        );
        run.call(mod.exports, mod.exports, load, mod, filename, path.dirname(filename));
        value = mod.exports;
    }

    // An async function returning the raw export would silently unwrap it.
    const promise = types.isPromise(value);
    if (promise) value = await value;
    return { promise, value, objectPrototype };
}

function propertyPath(at, key) {
    if (typeof key === "number") return at + "[" + key + "]";
    return /^[A-Za-z_$][\w$]*$/.test(key) ? at + "." + key : at + "[" + inspect(key) + "]";
}

// Detach plain data without invoking guest getters, iterators or toJSON.
function snapshot(value, objectPrototype) {
    const active = new Set();
    let remaining = 65536;
    function copy(item, at) {
        if (item === null || ["undefined", "boolean", "number", "bigint", "string"].includes(typeof item)) {
            return item;
        }
        if (typeof item !== "object" || types.isProxy(item)) throw new Error(at + " is not plain data");
        const array = Array.isArray(item);
        const proto = Object.getPrototypeOf(item);
        if (!array && proto !== objectPrototype && proto !== null) {
            throw new Error(at + " is not a plain object");
        }
        if (active.has(item)) throw new Error(at + " is cyclic");
        const keys = Reflect.ownKeys(item);
        remaining -= array ? item.length : keys.length;
        if (remaining < 0 || active.size >= 64) throw new Error("Export exceeds observation limits");
        active.add(item);
        const result = array ? new Array(item.length) : {};
        for (const key of keys) {
            if (array && key === "length") continue;
            if (typeof key !== "string") throw new Error(at + " has a symbol key");
            if (array && (String(key >>> 0) !== key || Number(key) >= item.length)) {
                throw new Error(at + " has a non-index property");
            }
            const descriptor = Object.getOwnPropertyDescriptor(item, key);
            const next = propertyPath(at, array ? Number(key) : key);
            if (!Object.hasOwn(descriptor, "value")) throw new Error(next + " is an accessor");
            // Define own data properties even for keys such as "__proto__".
            Object.defineProperty(result, key, { value: copy(descriptor.value, next), enumerable: true });
        }
        active.delete(item);
        return result;
    }
    return copy(value, "$");
}

function formatExport({ promise, data }) {
    const value = inspect(data, {
        compact: true,
        breakLength: Infinity,
        customInspect: false,
        depth: null,
        maxArrayLength: null,
        maxStringLength: null,
    });
    return promise ? `Promise { ${value} }` : value;
}

let baseline;
let unhandled;
process.on("unhandledRejection", (reason) => {
    unhandled = { reason };
});

function diagnostic(error) {
    try {
        return String(error).toWellFormed().slice(0, 1024);
    } catch {
        return "Unprintable exception";
    }
}

async function handleRequest(req) {
    let timer;
    unhandled = undefined;
    try {
        const deadline = new Promise((_, reject) => {
            timer = setTimeout(() => reject(new Error("Execution timed out")), req.timeoutMs);
        });
        const { promise, value, objectPrototype } = await Promise.race([evaluate(req), deadline]);
        // Include jobs queued by the last continuation and report detached rejections.
        await new Promise(setImmediate);
        if (unhandled) throw new Error("Unhandled rejection: " + diagnostic(unhandled.reason));

        const actual = { promise, data: snapshot(value, objectPrototype) };
        if (req.baseline) {
            baseline = actual;
            return { kind: "ok" };
        }
        if (isDeepStrictEqual(baseline, actual)) return { kind: "ok" };
        return {
            kind: "difference",
            message: `expected ${formatExport(baseline)}, actual ${formatExport(actual)}`,
        };
    } catch (error) {
        const kind = error instanceof HelperError ? "environment" : "error";
        return { kind, message: diagnostic(error) };
    } finally {
        clearTimeout(timer);
    }
}
