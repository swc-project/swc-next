//! Node.js (V8) execution engine for differential testing of JavaScript output.
//!
//! [`eval_js`] runs a script or module in a fresh `vm.Context` hosted by a
//! bounded pool of persistent Node.js workers with time and memory limits. The
//! context defines a `console` whose methods record each call as one
//! deterministic line, so callers can compare the output of two programs.
//! [`ExportBaseline`] compares module exports directly in V8.

mod exports;
mod worker;

use std::{io, path::Path, sync::LazyLock, time::Duration};

use serde::{Deserialize, Serialize};

pub use exports::{ExportBaseline, ExportError};
use worker::WorkerPool;

/// Result of one [`eval_js`] call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecOutcome {
    /// The program completed. Holds the console output, one line per call.
    Ok(String),
    /// The program threw. `error_type` is the constructor name of the thrown
    /// object when it has one, and `stdout` holds the console output before
    /// the exception.
    Exception {
        error_type: Option<String>,
        message: String,
        stdout: String,
    },
    /// The program did not finish within the timeout.
    Timeout,
    /// The bootstrap or the prelude failed before the program ran.
    PreludeError(String),
}

/// Script that defines `console` and `$262` before a program runs.
///
/// The script reads the host callbacks `__swc_next_emit(line)`,
/// `__swc_next_detach(buffer)`, and `__swc_next_gc()` from the global object
/// and deletes them.
pub const BOOTSTRAP_JS: &str = r#"
(function (emit) {
    const call = Function.prototype.call;
    const objToString = Object.prototype.toString;
    const symToString = Symbol.prototype.toString;
    const numToString = Number.prototype.toString;
    const bigIntToString = BigInt.prototype.toString;
    const isArray = Array.isArray;
    const objectIs = Object.is;
    const objectKeys = Object.keys;
    const arrayJoin = Array.prototype.join;

    function formatValue(value, depth, seen) {
        if (value === undefined) return "undefined";
        if (value === null) return "null";
        const type = typeof value;
        if (type === "string") return depth === 0 ? value : JSON.stringify(value);
        if (type === "boolean") return value ? "true" : "false";
        if (type === "number") return objectIs(value, -0) ? "-0" : call.call(numToString, value);
        if (type === "bigint") return call.call(bigIntToString, value) + "n";
        if (type === "symbol") return call.call(symToString, value);
        if (type === "function") return "[Function]";
        if (value === globalThis) return "[Global]";
        if (depth > 4) return "[Object]";
        if (!seen) seen = new Set();
        if (seen.has(value)) return "[Circular]";
        seen.add(value);
        try {
            if (isArray(value)) {
                const parts = [];
                for (let i = 0; i < value.length; i++) {
                    parts[i] = i in value ? formatValue(value[i], depth + 1, seen) : "<empty>";
                }
                return "[" + call.call(arrayJoin, parts, ", ") + "]";
            }
            const tag = call.call(objToString, value);
            if (tag === "[object RegExp]" || tag === "[object Date]" || tag === "[object Error]") {
                return String(value);
            }
            const keys = objectKeys(value);
            const parts = [];
            for (let i = 0; i < keys.length; i++) {
                const k = keys[i];
                parts[i] = k + ": " + formatValue(value[k], depth + 1, seen);
            }
            return "{" + call.call(arrayJoin, parts, ", ") + "}";
        } catch (_) {
            return "[Unprintable]";
        } finally {
            seen.delete(value);
        }
    }

    function log() {
        const parts = [];
        for (let i = 0; i < arguments.length; i++) {
            parts[i] = formatValue(arguments[i], 0, null);
        }
        emit(call.call(arrayJoin, parts, " "));
    }

    globalThis.global = globalThis;
    globalThis.console = {
        log,
        info: log,
        warn: log,
        error: log,
        debug: log,
    };
    globalThis.print = log;
    globalThis.$262 = {
        global: globalThis,
        evalScript(code) {
            return (0, eval)(code);
        },
        detachArrayBuffer: __swc_next_detach,
        gc: __swc_next_gc,
    };
})(__swc_next_emit);
delete globalThis.__swc_next_emit;
delete globalThis.__swc_next_detach;
delete globalThis.__swc_next_gc;
"#;

const WORKER_JS: &str = r#"
const fs = require("fs");
const path = require("path");
const { pathToFileURL } = require("url");
const vm = require("vm");

process.on("unhandledRejection", () => {});

const bootstrapScript = new vm.Script(process.env.SWC_NEXT_BOOTSTRAP, {
    filename: "<bootstrap>",
});
const drainScript = new vm.Script("", { filename: "<drain>" });
const preludeCache = new Map();
const MAX_OUTPUT = 1 << 20;

function getPreludeScript(prelude) {
    let script = preludeCache.get(prelude);
    if (!script) {
        if (preludeCache.size >= 128) {
            preludeCache.clear();
        }
        script = new vm.Script(prelude, { filename: "<prelude>" });
        preludeCache.set(prelude, script);
    }
    return script;
}

function extractErrorType(err) {
    if (err && (typeof err === "object" || typeof err === "function")) {
        try {
            const ctor = err.constructor;
            if (ctor && typeof ctor.name === "string" && ctor.name.length > 0) {
                return ctor.name;
            }
        } catch (_) {}
        try {
            if (typeof err.name === "string" && err.name.length > 0) {
                return err.name;
            }
        } catch (_) {}
    }
    return null;
}

function errorMessage(err) {
    if (typeof err === "string") return err.toWellFormed();
    if (err && typeof err === "object") {
        try {
            if (typeof err.message === "string") return err.message.toWellFormed();
        } catch (_) {}
    }
    try {
        return String(err).toWellFormed();
    } catch (_) {
        return "[Unprintable error]";
    }
}

function canonicalizePath(filePath) {
    try {
        return fs.realpathSync(filePath);
    } catch (_) {
        return path.resolve(filePath);
    }
}

function resolveModule(base, specifier) {
    const baseDir = path.dirname(base);
    const candidate = path.resolve(baseDir, specifier);
    let resolved;
    if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
        resolved = candidate;
    } else if (
        !path.extname(candidate) &&
        fs.existsSync(candidate + ".js") &&
        fs.statSync(candidate + ".js").isFile()
    ) {
        resolved = candidate + ".js";
    } else {
        throw new Error("Cannot resolve module '" + specifier + "' from '" + base + "'");
    }
    return canonicalizePath(resolved);
}

function formatStdout(lines) {
    return lines.length === 0 ? "" : lines.map((line) => line.toWellFormed()).join("\n") + "\n";
}

async function handleRequest(req) {
    const { entry, prelude, source, isModule, timeoutMs } = req;
    let outputSize = 0;
    let outputOverflow = false;
    const lines = [];
    const ctx = vm.createContext(
        {
            __swc_next_emit(line) {
                const text = String(line);
                outputSize += text.length + 1;
                if (outputSize <= MAX_OUTPUT) {
                    lines.push(text);
                } else {
                    outputOverflow = true;
                }
            },
            __swc_next_detach(ab) {
                if (ab && typeof ab.transfer === "function") {
                    ab.transfer();
                }
            },
            __swc_next_gc() {
                if (typeof globalThis.gc === "function") {
                    globalThis.gc();
                }
            },
        },
        { microtaskMode: "afterEvaluate" }
    );

    try {
        bootstrapScript.runInContext(ctx, { timeout: timeoutMs });
    } catch (err) {
        return { kind: "prelude_error", message: errorMessage(err) };
    }

    if (prelude) {
        try {
            getPreludeScript(prelude).runInContext(ctx, { timeout: timeoutMs });
        } catch (err) {
            return { kind: "prelude_error", message: errorMessage(err) };
        }
    }

    outputSize = 0;
    outputOverflow = false;
    lines.length = 0;

    try {
        const entryId = canonicalizePath(entry);
        const moduleCache = new Map();
        const pendingImports = new Set();
        let hadDynamicImport = false;

        const createModule = (code, identifier) =>
            new vm.SourceTextModule(code, {
                context: ctx,
                identifier,
                initializeImportMeta(meta) {
                    meta.url = pathToFileURL(identifier).href;
                },
                importModuleDynamically,
            });

        const linker = (specifier, referencingModule) => {
            const resolved = resolveModule(referencingModule.identifier, specifier);
            let mod = moduleCache.get(resolved);
            if (!mod) {
                const code = fs.readFileSync(resolved, "utf8");
                mod = createModule(code, resolved);
                moduleCache.set(resolved, mod);
            }
            return mod;
        };

        function importModuleDynamically(specifier, referrer) {
            hadDynamicImport = true;
            const promise = (async () => {
                const base = (referrer && referrer.identifier) || entryId;
                const resolved = resolveModule(base, specifier);
                let mod = moduleCache.get(resolved);
                if (!mod) {
                    const code = fs.readFileSync(resolved, "utf8");
                    mod = createModule(code, resolved);
                    moduleCache.set(resolved, mod);
                }
                if (mod.status === "unlinked") {
                    await mod.link(linker);
                }
                if (mod.status === "linked") {
                    await mod.evaluate({ timeout: timeoutMs });
                }
                return mod;
            })();
            pendingImports.add(promise);
            promise.finally(() => pendingImports.delete(promise));
            return promise;
        }

        if (isModule) {
            const mod = createModule(source, entryId);
            moduleCache.set(entryId, mod);
            await mod.link(linker);
            await mod.evaluate({ timeout: timeoutMs });
        } else {
            const script = new vm.Script(source, {
                filename: entryId,
                importModuleDynamically,
            });
            script.runInContext(ctx, { timeout: timeoutMs });
        }

        if (hadDynamicImport) {
            const deadline = Date.now() + timeoutMs;
            while (true) {
                if (pendingImports.size > 0) {
                    const remaining = deadline - Date.now();
                    if (remaining <= 0) {
                        return { kind: "timeout" };
                    }
                    let timer;
                    const timedOut = await Promise.race([
                        Promise.allSettled([...pendingImports]).then(() => false),
                        new Promise((resolve) => {
                            timer = setTimeout(() => resolve(true), remaining);
                        }),
                    ]);
                    clearTimeout(timer);
                    if (timedOut) {
                        return { kind: "timeout" };
                    }
                }
                const remaining = deadline - Date.now();
                if (remaining <= 0) {
                    return { kind: "timeout" };
                }
                await new Promise((resolve) => setImmediate(resolve));
                drainScript.runInContext(ctx, { timeout: Math.max(1, deadline - Date.now()) });
                if (pendingImports.size === 0) break;
            }
        }

        if (outputOverflow) {
            return {
                kind: "exception",
                errorType: null,
                message: "console output exceeded limit",
                stdout: formatStdout(lines),
            };
        }

        return { kind: "ok", stdout: formatStdout(lines) };
    } catch (err) {
        if (err && typeof err === "object" && err.code === "ERR_SCRIPT_EXECUTION_TIMEOUT") {
            return { kind: "timeout" };
        }
        return {
            kind: "exception",
            errorType: extractErrorType(err),
            message: errorMessage(err),
            stdout: formatStdout(lines),
        };
    }
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkerRequest<'a> {
    entry: &'a str,
    prelude: Option<&'a str>,
    source: &'a str,
    is_module: bool,
    timeout_ms: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum WorkerResponse {
    Ok {
        stdout: String,
    },
    Exception {
        #[serde(rename = "errorType")]
        error_type: Option<String>,
        message: String,
        stdout: String,
    },
    Timeout,
    PreludeError {
        message: String,
    },
}

/// Runs `source` after the console bootstrap and the optional `prelude`.
///
/// `entry_path` names the script or module, and module imports resolve
/// relative to it. Pending microtasks run before the call returns.
pub fn eval_js(
    entry_path: &Path,
    prelude: Option<&str>,
    source: &str,
    is_module: bool,
    timeout: Duration,
) -> ExecOutcome {
    let entry_name = entry_path.to_string_lossy();
    let request = WorkerRequest {
        entry: &entry_name,
        prelude: prelude.filter(|p| !p.is_empty()),
        source,
        is_module,
        timeout_ms: timeout.as_millis().clamp(1, u64::MAX as u128) as u64,
    };

    static POOL: LazyLock<WorkerPool> = LazyLock::new(|| WorkerPool::new(WORKER_JS));
    let mut worker = match POOL.acquire() {
        Ok(worker) => worker,
        Err(err) => {
            return ExecOutcome::PreludeError(format!("failed to spawn Node.js worker: {err}"));
        }
    };

    match worker.request(&request, timeout) {
        Ok(WorkerResponse::Ok { stdout }) => ExecOutcome::Ok(stdout),
        Ok(WorkerResponse::Exception {
            error_type,
            message,
            stdout,
        }) => ExecOutcome::Exception {
            error_type,
            message,
            stdout,
        },
        Ok(WorkerResponse::Timeout) => {
            worker.discard();
            ExecOutcome::Timeout
        }
        Ok(WorkerResponse::PreludeError { message }) => {
            worker.discard();
            ExecOutcome::PreludeError(message)
        }
        Err(error) if error.kind() == io::ErrorKind::TimedOut => ExecOutcome::Timeout,
        Err(_) => ExecOutcome::Exception {
            error_type: None,
            message: "out of memory: Node.js worker exited unexpectedly".into(),
            stdout: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(2);

    #[test]
    fn console() {
        let entry = Path::new("case.js");
        let run = |source| eval_js(entry, None, source, false, TIMEOUT);

        let result = run("console.log(-0, 1n)");
        assert_eq!(result, ExecOutcome::Ok("-0 1n\n".into()));

        let result = run("throw new TypeError()");
        assert!(
            matches!(result, ExecOutcome::Exception { error_type: Some(name), .. } if name == "TypeError")
        );

        let result = eval_js(entry, Some("throw 0"), "", false, TIMEOUT);
        assert!(matches!(result, ExecOutcome::PreludeError(_)));

        let result = eval_js(entry, None, "console.log(await 1)", true, TIMEOUT);
        assert_eq!(result, ExecOutcome::Ok("1\n".into()));
    }

    fn module(source: &str) -> ExportBaseline<'_> {
        ExportBaseline::new(Path::new("case.mjs"), source, TIMEOUT).unwrap()
    }

    #[test]
    fn observations() {
        let mut original = module("export default [[NaN, -0, , undefined, 2n, Infinity]]");

        let result = original.compare("export default [[0/0, -0, , void 0, 2n, 1/0]]");
        assert!(result.is_ok());

        let source = "Object.defineProperty(Array.prototype, 'then', { get() { throw 0 } })";
        let result = original.compare(&format!(
            "{source}\nexport default [[NaN, -0, , undefined, 2n, Infinity]]"
        ));
        assert!(result.is_ok());

        let result = original.compare("export default [[NaN, 0, , undefined, 2n, Infinity]]");
        assert!(result.is_err());

        let result = original.compare("export default [[NaN, -0, undefined, , 2n, Infinity]]");
        assert!(result.is_err());

        let result = original.compare("export default [[NaN, -0, , undefined, 2, Infinity]]");
        assert!(result.is_err());
    }

    #[test]
    fn values() {
        let mut original = module("export default undefined");

        let result = original.compare("export default void 0");
        assert!(result.is_ok());

        let result = original.compare("export default null");
        let message = result.unwrap_err().to_string();
        assert!(message.contains("expected undefined"));
        assert!(message.contains("actual null"));

        let result = original.compare("export default Promise.resolve(undefined)");
        assert!(result.unwrap_err().to_string().contains("actual Promise"));

        let result = original.compare("export const named = undefined");
        assert!(result.is_err());
    }

    #[test]
    fn objects() {
        let mut original = module("export default { values: [{ n: 2n }], extra: undefined }");

        let result = original.compare("export default { extra: void 0, values: [{ n: 1n + 1n }] }");
        assert!(result.is_ok());

        let result = original.compare("export default { values: [{ n: 2n }] }");
        assert!(result.is_err());

        let result = original.compare("export default { values: [{ n: 2 }], extra: undefined }");
        assert!(result.is_err());
    }

    #[test]
    fn common_js_values() {
        let path = Path::new("case.cjs");
        let source = "module.exports = Promise.resolve({ n: 7 })";
        let mut original = ExportBaseline::new(path, source, TIMEOUT).unwrap();

        let result = original.compare("module.exports = (async () => ({ n: await 7 }))()");
        assert!(result.is_ok());

        let result = original.compare("module.exports = { n: 7 }");
        assert!(result.is_err());
    }

    #[test]
    fn promises() {
        let mut original = module("export default Promise.resolve([7])");

        let result = original.compare("export default (async () => [await 7])()");
        assert!(result.is_ok());

        let result =
            original.compare("class Done extends Promise {}\nexport default Done.resolve([7])");
        assert!(result.is_ok());

        let result = original.compare("export default [7]");
        assert!(result.is_err());

        let result = original.compare("export default Promise.resolve([8])");
        assert!(result.is_err());

        let result = original.compare("export default Promise.reject(new Error())");
        assert!(result.is_err());

        let result = original.compare("Promise.reject(0);\nexport default Promise.resolve([7])");
        assert!(result.is_err());
    }

    #[test]
    fn common_js() {
        let path = Path::new("case.cjs");
        let source = "module.exports = Promise.resolve([this === exports, arguments.length])";
        let mut original = ExportBaseline::new(path, source, TIMEOUT).unwrap();

        let result = original.compare("module.exports = Promise.resolve([true, 5])");
        assert!(result.is_ok());

        let result = original.compare("exports = Promise.resolve([true, 5])");
        assert!(result.is_err());

        let source = "const h = require('@swc-next/helpers');";
        let result = original.compare(&format!(
            "{source}\nmodule.exports = Promise.resolve([h._type_of instanceof Function, 5])"
        ));
        assert!(result.is_ok());
    }

    #[test]
    fn realms() {
        let mut original = module("Array.prototype.x = 1;\nexport default [true]");

        let result = original.compare("export default [!(\"x\" in [])]");
        assert!(result.is_ok());

        let source = "import { _type_of } from '@swc-next/helpers';";
        let result = original.compare(&format!(
            "{source}\n_type_of.x = 1;\nexport default [_type_of instanceof Function]"
        ));
        assert!(result.is_ok());

        let result = original.compare(&format!("{source}\nexport default [!(\"x\" in _type_of)]"));
        assert!(result.is_ok());

        let result = original.compare("import 'node:fs';\nexport default [true]");
        assert!(matches!(result, Err(ExportError::Program(_))));

        let result =
            original.compare("import '@swc/helpers/_/_missing_helper';\nexport default [true]");
        assert!(matches!(result, Err(ExportError::Environment(_))));
    }

    #[test]
    fn invalid_exports() {
        let run = |source| ExportBaseline::new(Path::new("case.mjs"), source, TIMEOUT);

        let result = run("export const x = 1");
        assert!(result.is_err());

        let result = run("export default { then(resolve) { resolve([7]) } }");
        assert!(result.is_err());

        let result = run("export default [{ callback() {} }]");
        assert!(result.is_err());

        let result = run("export default { value: Promise.resolve(1) }");
        assert!(result.is_err());

        let result = run("export default new Map()");
        assert!(result.is_err());

        let result = run("export default new Proxy({}, {})");
        assert!(result.is_err());

        let result = run("export default { get value() { return 1 } }");
        assert!(result.is_err());

        let result = run("const a = [];\na.push(a);\nexport default a");
        assert!(result.is_err());

        let result = run("export default Object.defineProperty([], 0, { get() { return 1 } })");
        assert!(result.is_err());
    }

    #[test]
    fn timeouts() {
        let path = Path::new("case.mjs");
        let timeout = Duration::from_millis(100);
        let mut original = ExportBaseline::new(path, "export default []", timeout).unwrap();

        let result = original.compare("export default new Promise(() => {})");
        assert!(result.is_err());

        let result = original.compare("for (;;) {}");
        assert!(result.is_err());

        let result = original.compare("export default []");
        assert!(result.is_ok());
    }
}
