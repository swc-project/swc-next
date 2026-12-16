//! Node.js (V8) execution engine for differential testing of JavaScript output.
//!
//! [`eval_js`] runs a script or module in a fresh `vm.Context` hosted by a
//! bounded pool of persistent Node.js workers with time and memory limits. The
//! context defines a `console` whose methods record each call as one
//! deterministic line, so callers can compare the output of two programs.

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Condvar, Mutex, OnceLock,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

/// Maximum number of concurrent Node.js workers in the shared pool.
const MAX_WORKERS: usize = 8;

/// Recycle each worker process periodically to bound V8 heap/context memory
/// across long conformance and fuzzing runs.
const MAX_EVALS_PER_WORKER: usize = 2000;

/// Extra grace period on the host side beyond V8's internal script timeout so
/// V8 can report synchronous timeouts cleanly without killing the worker.
const HOST_TIMEOUT_GRACE: Duration = Duration::from_millis(500);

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
const readline = require("readline");
const { pathToFileURL } = require("url");
const vm = require("vm");

// Work around a V8 bug in Node.js 24 where `super(...spread)` in a derived
// constructor skips evaluating/iterating the spread argument when the base
// class has an implicit default constructor and the isolate-wide
// `ArrayIteratorLookupChain` protector is still intact. In persistent workers,
// any earlier `vm.Context` touching `Array.prototype[Symbol.iterator]` flips
// this protector for all subsequent contexts, making test262 results depend on
// execution order. Invalidating it once in the host realm keeps all contexts
// spec-compliant and deterministic without altering any `vm.Context` intrinsics.
Array.prototype[Symbol.iterator] = Array.prototype[Symbol.iterator];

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

function writeResponse(res) {
    return new Promise((resolve) => {
        if (!process.stdout.write(JSON.stringify(res) + "\n")) {
            process.stdout.once("drain", resolve);
        } else {
            resolve();
        }
    });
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

struct NodeWorker {
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<std::io::Result<String>>,
    evals: usize,
}

impl NodeWorker {
    fn spawn() -> std::io::Result<Self> {
        let mut child = Command::new("node")
            .arg("--experimental-vm-modules")
            .arg("--expose-gc")
            .arg("--no-warnings")
            .arg("--max-old-space-size=512")
            .arg("-e")
            .arg(WORKER_JS)
            .env("SWC_NEXT_BOOTSTRAP", BOOTSTRAP_JS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err));
                        break;
                    }
                }
            }
        });

        Ok(Self {
            child,
            stdin,
            responses: rx,
            evals: 0,
        })
    }

    fn eval(&mut self, request: &WorkerRequest<'_>, timeout: Duration) -> Result<ExecOutcome, ()> {
        let mut payload = serde_json::to_string(request).map_err(|_| ())?;
        payload.push('\n');
        self.stdin.write_all(payload.as_bytes()).map_err(|_| ())?;
        self.stdin.flush().map_err(|_| ())?;
        self.evals += 1;

        match self.responses.recv_timeout(timeout + HOST_TIMEOUT_GRACE) {
            Ok(Ok(line)) => {
                let response: WorkerResponse = serde_json::from_str(&line).map_err(|_| ())?;
                Ok(match response {
                    WorkerResponse::Ok { stdout } => ExecOutcome::Ok(stdout),
                    WorkerResponse::Exception {
                        error_type,
                        message,
                        stdout,
                    } => ExecOutcome::Exception {
                        error_type,
                        message,
                        stdout,
                    },
                    WorkerResponse::Timeout => ExecOutcome::Timeout,
                    WorkerResponse::PreludeError { message } => ExecOutcome::PreludeError(message),
                })
            }
            Err(RecvTimeoutError::Timeout) => Ok(ExecOutcome::Timeout),
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Err(()),
        }
    }
}

impl Drop for NodeWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct WorkerPoolState {
    idle: Vec<NodeWorker>,
    in_use: usize,
}

struct WorkerPool {
    state: Mutex<WorkerPoolState>,
    available: Condvar,
    limit: usize,
}

impl WorkerPool {
    fn new() -> Self {
        let cores = thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2);
        let limit = cores.clamp(1, MAX_WORKERS);
        Self {
            state: Mutex::new(WorkerPoolState {
                idle: Vec::with_capacity(limit),
                in_use: 0,
            }),
            available: Condvar::new(),
            limit,
        }
    }

    fn acquire(&self) -> Result<NodeWorker, std::io::Error> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(worker) = state.idle.pop() {
                state.in_use += 1;
                return Ok(worker);
            }
            if state.in_use < self.limit {
                state.in_use += 1;
                drop(state);
                match NodeWorker::spawn() {
                    Ok(worker) => return Ok(worker),
                    Err(err) => {
                        self.release(None);
                        return Err(err);
                    }
                }
            }
            state = self
                .available
                .wait(state)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    fn release(&self, worker: Option<NodeWorker>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.in_use -= 1;
        if let Some(worker) = worker {
            state.idle.push(worker);
        }
        self.available.notify_one();
    }
}

fn worker_pool() -> &'static WorkerPool {
    static POOL: OnceLock<WorkerPool> = OnceLock::new();
    POOL.get_or_init(WorkerPool::new)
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

    let pool = worker_pool();
    let mut worker = match pool.acquire() {
        Ok(worker) => worker,
        Err(err) => {
            return ExecOutcome::PreludeError(format!("failed to spawn Node.js worker: {err}"));
        }
    };

    let result = worker.eval(&request, timeout);
    let should_recycle = match &result {
        Err(()) => true,
        Ok(ExecOutcome::Timeout | ExecOutcome::PreludeError(_)) => true,
        Ok(_) => worker.evals >= MAX_EVALS_PER_WORKER,
    };
    pool.release((!should_recycle).then_some(worker));

    match result {
        Ok(outcome) => outcome,
        Err(()) => ExecOutcome::Exception {
            error_type: None,
            message: "out of memory: Node.js worker exited unexpectedly".into(),
            stdout: String::new(),
        },
    }
}
