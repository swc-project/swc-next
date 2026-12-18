// Runs programs for the fuzzer. Each request is one JSON line on stdin:
// `{"source": string, "module": boolean, "timeout": milliseconds}`. Each
// response is one JSON line on stdout:
// - `{"status": "completed", "stdout": string}`
// - `{"status": "threw", "stdout": string, "error": string, "message": string}`
// - `{"status": "timeout"}`
// - `{"status": "rejected", "message": string}` when V8 rejects the source
// - `{"status": "unsupported", "message": string}` for imports
//
// Every program runs in a new context with only `console` added to the
// built-ins. Promise jobs run in the context's own microtask queue
// (`microtaskMode: "afterEvaluate"`), so the time limit also covers them and
// no job of one program runs after its response.
"use strict";

const vm = require("vm");
const readline = require("readline");

// Work around a V8 bug in Node.js 24 where `super(...spread)` skips evaluating
// the spread argument when the base class has an implicit default constructor
// and the isolate-wide `ArrayIteratorLookupChain` protector is intact.
Array.prototype[Symbol.iterator] = Array.prototype[Symbol.iterator];

// Formats values like a minimal `console.log`. Function and class names are
// not printed, because mangling changes them.
const FORMAT = String.raw`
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
  function format(value, depth, seen) {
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
    if (seen.has(value)) return "[Circular]";
    seen.add(value);
    try {
      if (isArray(value)) {
        const parts = [];
        for (let i = 0; i < value.length; i++) {
          parts[i] = i in value ? format(value[i], depth + 1, seen) : "<empty>";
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
        parts[i] = keys[i] + ": " + format(value[keys[i]], depth + 1, seen);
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
    for (let i = 0; i < arguments.length; i++) parts[i] = format(arguments[i], 0, new Set());
    emit(call.call(arrayJoin, parts, " "));
  }
  globalThis.console = { log, info: log, warn: log, error: log, debug: log };
})
`;

const formatScript = new vm.Script(FORMAT, { filename: "console.js" });

// Output larger than this is cut, so that a runaway loop cannot exhaust
// memory before the time limit.
const MAX_OUTPUT = 1 << 20;

function errorName(error) {
  try {
    if (error !== null && typeof error === "object") {
      const constructor = error.constructor;
      if (typeof constructor === "function" && typeof constructor.name === "string") {
        return constructor.name;
      }
    }
  } catch (_) {}
  return "";
}

function errorMessage(error) {
  try {
    return String(error && error.message).toWellFormed();
  } catch (_) {
    return "";
  }
}

function isTimeout(error) {
  return error !== null && typeof error === "object" && error.code === "ERR_SCRIPT_EXECUTION_TIMEOUT";
}

async function run({ source, module, timeout }) {
  let size = 0;
  const lines = [];
  const emit = (line) => {
    size += line.length + 1;
    if (size <= MAX_OUTPUT) lines.push(line);
  };
  const context = vm.createContext({}, { microtaskMode: "afterEvaluate" });
  formatScript.runInContext(context)(emit);
  const stdout = () => lines.map((line) => line.toWellFormed() + "\n").join("");
  const threw = (error) => {
    if (isTimeout(error)) return { status: "timeout" };
    return {
      status: "threw",
      stdout: stdout(),
      error: errorName(error),
      message: errorMessage(error),
    };
  };

  if (!module) {
    let script;
    try {
      script = new vm.Script(source, { filename: "input.js" });
    } catch (error) {
      return { status: "rejected", message: errorMessage(error) };
    }
    try {
      script.runInContext(context, { timeout });
    } catch (error) {
      return threw(error);
    }
    return { status: "completed", stdout: stdout() };
  }

  let program;
  try {
    program = new vm.SourceTextModule(source, { context, identifier: "input.mjs" });
  } catch (error) {
    return { status: "rejected", message: errorMessage(error) };
  }
  try {
    await program.link(() => {
      throw new Error("imports are not supported");
    });
  } catch (error) {
    return { status: "unsupported", message: errorMessage(error) };
  }
  // Top-level `await` jobs run in the context's queue during `evaluate`, and
  // a timeout in them rejects the evaluation. An evaluation that has not
  // settled one macrotask later never settles.
  let settled = null;
  try {
    program.evaluate({ timeout }).then(
      () => (settled = { ok: true }),
      (error) => (settled = { ok: false, error }),
    );
  } catch (error) {
    return threw(error);
  }
  await new Promise((resolve) => setImmediate(resolve));
  if (settled === null) {
    return { status: "threw", stdout: stdout(), error: "", message: "module did not settle" };
  }
  if (!settled.ok) return threw(settled.error);
  return { status: "completed", stdout: stdout() };
}

// Rejections that no program handles are not errors, as in a browser.
process.on("unhandledRejection", () => {});

const input = readline.createInterface({ input: process.stdin });
let queue = Promise.resolve();
input.on("line", (line) => {
  queue = queue.then(async () => {
    let response;
    try {
      response = await run(JSON.parse(line));
    } catch (error) {
      response = { status: "unsupported", message: "worker: " + errorMessage(error) };
    }
    process.stdout.write(JSON.stringify(response) + "\n");
  });
});
input.on("close", () => queue.then(() => process.exit(0)));
