export function createScheduler(queue) {
  let didScheduleMicrotask = false
  const taskHeap = []
  function pingPrefetchScheduler() {
    if (didScheduleMicrotask) return
    didScheduleMicrotask = true
    queueMicrotask(processQueueInMicrotask)
  }
  function processQueueInMicrotask() {
    didScheduleMicrotask = false
    let task = taskHeap.pop()
    while (task !== undefined) {
      task.run()
      task = taskHeap.pop()
    }
    if (taskHeap.length) pingPrefetchScheduler()
  }
  return queue.length
}
export function functions(e) { function a() { return b() + b() } function b() { return a() + a() } return e }
export function expressions(e) { var a = function () { return b() + b() }, b = function () { return a() + a() }; return e }
export function used(e) { function a() { return b() + b() } function b() { return a() + a() } return [a, a] }
export function classes(e) { class A { m() { return new B } } class B { m() { return new A } } return e }
export function blocked(e) { class A { static { e() } m() { return b() + b() } } function b() { return new A } function c() { return b() + b() } return e }
export function bridged(e) { function a() { return t.b() + t.b() } function b() { return a() + a() } const t = { b }; return e }
export function inlined(e) { const k = 1; function a() { return t.b() + t.b() } function b() { return a() + a() } const t = { b, k }; return e }
export function nested(e) { const plugin = { register, setup() { function a() { return t.b() + t.b() } const t = { b: a }; return 1 } }; function register(x) { e(x) } return plugin }
export function method(e) { function run() { function retry(n) { if (n > 0) job.retry(n - 1) } const job = { retry }; return e } return { run } }
export function assigned(e) { function a() { return b() + b() } function b() { return a() + a() } var t; t = { b }; return e }
export function flagged(e) { const D = false; function x0() { x2(); x5() } function x2() { if (D) { x5() } } class x4 { m() { x0(); x5() } } const x5 = () => { x0(); if (D) { x2() } new x4().m() }; x2(); return [x2] }
export function arrow(e) { function f1(d) { return t0.m2(d) + t0.m2(d) } const f2 = d => f1(d); const t0 = { m2: f2 }; return e }
export function debug(e) { const DEBUG = false; if (DEBUG) e(run); function run() { return table.run() + table.retry() } const table = { run, retry: run }; return 0 }
export function early(e) { [f]; const f = () => g(); function g() { return f() + f() } return e }
export function cases(e) { switch (e.x) { case 1: const f = () => g(); function g() { return f() + f() } break; case 2: const t = { f } } return 1 }
export function inner(e) { function a() { function i() { return b() } return i() + i() } function b() { return a() + a() } return e }
export function registry(e) { class Job { next() { return new t.Job() } } const t = { Job }; return e }
export function expression(e) { const Job = class { next() { return new t.Job() } }; const t = { Job, fallback: Job }; return e }
export function record(e) { const defaults = { priority: 1 }; function retry() { return job.retry() + job.retry() } const job = { retry, fallback: retry, priority: defaults.priority }; return e }
export function guarded(e) { const DEBUG = false; function retry() { return job.retry() + job.retry() } const job = { retry, fallback: retry, debug: DEBUG && e() }; return e }
export function pending(e) { const DEBUG = false; const Job = class { static trace = DEBUG && e(); next() { return new Job() } }; class A { a() { return new B(Job) } } class B { b() { return new A() } } return 1 }
export function skipped(e) { const DEBUG = false; class A { static debug = DEBUG && e(); a() { return new B() } } class B { b() { return new A() } } return 1 }
export function stale(log) { let debug = false; const prod = true; if (!prod) log(enable); function enable() { debug = true; return [disable, Job] } function disable() { return enable } function ping() { return process } class Job { static trace = debug && log(); run() { if (debug) log(ping); return process } } function process() { return ping } return 1 }
export function field(e) { function retry() { return Job } class Job { static run = retry } return e }
export function arrowField(e) { const retry = () => new Job(); class Job { static retry = retry } return e }
export function earlyField(e) { class Job { static retry = retry } const retry = () => new Job(); return e }
