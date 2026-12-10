use std::{
    cell::RefCell,
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use rquickjs::{
    ArrayBuffer, CatchResultExt, CaughtError, Context, Ctx, Error as JsError, Function, Module,
    Object, Result as JsResult, Runtime, Value,
    context::EvalOptions,
    loader::{ImportAttributes, Resolver, ScriptLoader},
    promise::PromiseState,
};
use swc_next_ecma_ast::SourceType;
use swc_next_ecma_minifier::MinifierOptions;

use crate::{
    cases::{MinifierRuntimeCase, RuntimeMode},
    runner::{Runner, minifier::minify},
    suite::TestResult,
};

const EXEC_TIMEOUT: Duration = Duration::from_secs(2);
const MEMORY_LIMIT: usize = 128 * 1024 * 1024;
const STACK_LIMIT: usize = 4 * 1024 * 1024;

pub struct MinifierRuntimeRunner;

impl<C: MinifierRuntimeCase> Runner<C> for MinifierRuntimeRunner {
    const NAME: &'static str = "minifier_runtime";

    fn should_run(case: &C) -> bool {
        case.runtime_mode().is_some()
    }

    fn run(case: &C) -> TestResult {
        let path = case.relative_path().to_path_buf();
        match catch_unwind(AssertUnwindSafe(|| run_case(case))) {
            Ok(None) => TestResult::Skipped { path },
            Ok(Some((negative, Ok(())))) => TestResult::Passed { path, negative },
            Ok(Some((negative, Err(error)))) => TestResult::Failed {
                path,
                error,
                negative,
            },
            Err(_) => TestResult::Panic {
                path,
                negative: false,
            },
        }
    }
}

fn run_case<C: MinifierRuntimeCase>(case: &C) -> Option<(bool, Result<(), String>)> {
    let mode = case.runtime_mode()?;
    let source_type = case.source_type();
    let options = case.minifier_options();
    let prelude = case.runtime_prelude();

    let first = minify(case.code(), source_type, options.clone()).ok()?;
    let is_module = first.module;
    let entry_path = case.path();

    match mode {
        RuntimeMode::Stdout { require_non_empty } => {
            let orig = eval_js(
                entry_path,
                prelude.as_deref(),
                case.code(),
                is_module,
                EXEC_TIMEOUT,
            );
            let ExecOutcome::Ok(orig_stdout) = orig else {
                return None;
            };
            if require_non_empty && orig_stdout.is_empty() {
                return None;
            }
            if orig_stdout.contains("function ") || orig_stdout.contains("function(") {
                return None;
            }

            let actual = eval_js(
                entry_path,
                prelude.as_deref(),
                &first.code,
                is_module,
                EXEC_TIMEOUT,
            );
            let result = match actual {
                ExecOutcome::Ok(stdout) if stdout == orig_stdout => Ok(()),
                ExecOutcome::Ok(stdout) => Err(format!(
                    "stdout differs: expected {:?}, got {:?}",
                    truncate(&orig_stdout),
                    truncate(&stdout),
                )),
                ExecOutcome::Exception { message, .. } => {
                    Err(format!("minified code threw: {}", truncate(&message)))
                }
                ExecOutcome::Timeout => Err("minified code timed out".into()),
                ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
            };
            Some((false, result))
        }
        RuntimeMode::RepeatStdout => {
            if is_module {
                return None;
            }
            let ExecOutcome::Ok(orig_stdout) = eval_js(
                entry_path,
                prelude.as_deref(),
                case.code(),
                false,
                EXEC_TIMEOUT,
            ) else {
                return None;
            };

            let result = check_repeated_script(
                entry_path,
                prelude.as_deref(),
                &first.code,
                options,
                |round, outcome| match outcome {
                    ExecOutcome::Ok(stdout) if stdout == orig_stdout => Ok(()),
                    ExecOutcome::Ok(stdout) => Err(format!(
                        "round {round} stdout differs: expected {:?}, got {:?}",
                        truncate(&orig_stdout),
                        truncate(&stdout),
                    )),
                    ExecOutcome::Exception { message, .. } => {
                        Err(format!("round {round} threw: {}", truncate(&message)))
                    }
                    ExecOutcome::Timeout => Err(format!("round {round} timed out")),
                    ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
                },
            );
            Some((false, result))
        }
        RuntimeMode::Test262 => {
            let orig = eval_js(
                entry_path,
                prelude.as_deref(),
                case.code(),
                is_module,
                EXEC_TIMEOUT,
            );
            if let Some(expected_err) = case.expected_runtime_error() {
                // Skip if the original test does not throw the expected error in QuickJS.
                match &orig {
                    ExecOutcome::Exception {
                        error_type: Some(actual_type),
                        ..
                    } if actual_type == expected_err => {}
                    _ => return None,
                }

                let actual = eval_js(
                    entry_path,
                    prelude.as_deref(),
                    &first.code,
                    is_module,
                    EXEC_TIMEOUT,
                );
                let result = match actual {
                    ExecOutcome::Exception {
                        error_type: Some(actual_type),
                        ..
                    } if actual_type == expected_err => Ok(()),
                    ExecOutcome::Exception {
                        error_type,
                        message,
                        ..
                    } => Err(format!(
                        "expected {expected_err}, got {} ({})",
                        error_type.as_deref().unwrap_or("unknown"),
                        truncate(&message),
                    )),
                    ExecOutcome::Ok(_) => Err(format!(
                        "expected {expected_err}, but minified code succeeded"
                    )),
                    ExecOutcome::Timeout => Err("minified code timed out".into()),
                    ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
                };
                return Some((true, result));
            }

            if case.is_async() {
                let ExecOutcome::Ok(stdout) = &orig else {
                    return None;
                };
                if !stdout.contains("Test262:AsyncTestComplete")
                    || stdout.contains("Test262:AsyncTestFailure")
                {
                    return None;
                }

                let actual = eval_js(
                    entry_path,
                    prelude.as_deref(),
                    &first.code,
                    is_module,
                    EXEC_TIMEOUT,
                );
                let result = match actual {
                    ExecOutcome::Ok(stdout)
                        if stdout.contains("Test262:AsyncTestComplete")
                            && !stdout.contains("Test262:AsyncTestFailure") =>
                    {
                        Ok(())
                    }
                    ExecOutcome::Ok(stdout) => {
                        Err(format!("async test failed: {}", truncate(&stdout)))
                    }
                    ExecOutcome::Exception { message, .. } => {
                        Err(format!("minified code threw: {}", truncate(&message)))
                    }
                    ExecOutcome::Timeout => Err("minified code timed out".into()),
                    ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
                };
                return Some((false, result));
            }

            if !matches!(orig, ExecOutcome::Ok(_)) {
                return None;
            }

            let actual = eval_js(
                entry_path,
                prelude.as_deref(),
                &first.code,
                is_module,
                EXEC_TIMEOUT,
            );
            let result = match actual {
                ExecOutcome::Ok(_) => Ok(()),
                ExecOutcome::Exception { message, .. } => {
                    Err(format!("minified code threw: {}", truncate(&message)))
                }
                ExecOutcome::Timeout => Err("minified code timed out".into()),
                ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
            };
            Some((false, result))
        }
    }
}

fn check_repeated_script(
    entry_path: &Path,
    prelude: Option<&str>,
    round1_code: &str,
    options: MinifierOptions,
    check: impl Fn(usize, ExecOutcome) -> Result<(), String>,
) -> Result<(), String> {
    let outcome1 = eval_js(entry_path, prelude, round1_code, false, EXEC_TIMEOUT);
    check(1, outcome1)?;

    let second = minify(round1_code, SourceType::Script, options)
        .map_err(|error| format!("round 2 minify failed: {error}"))?;
    let outcome2 = eval_js(entry_path, prelude, &second.code, false, EXEC_TIMEOUT);
    check(2, outcome2)?;
    Ok(())
}

fn truncate(s: &str) -> String {
    const LIMIT: usize = 200;
    let single_line = s.replace(['\r', '\n'], "\\n");
    if single_line.len() <= LIMIT {
        single_line
    } else {
        let mut end = LIMIT;
        while !single_line.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &single_line[..end])
    }
}

// ---------------------------------------------------------------------------
// QuickJS-NG execution engine (rquickjs)
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum ExecOutcome {
    Ok(String),
    Exception {
        error_type: Option<String>,
        message: String,
    },
    Timeout,
    PreludeError(String),
}

const BOOTSTRAP_JS: &str = r#"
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

struct FixtureResolver;

impl Resolver for FixtureResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> JsResult<String> {
        let base_dir = Path::new(base)
            .parent()
            .ok_or_else(|| JsError::new_resolving(base, name))?;
        let candidate = base_dir.join(name);
        let resolved = if candidate.is_file() {
            candidate
        } else if candidate.extension().is_none() && candidate.with_extension("js").is_file() {
            candidate.with_extension("js")
        } else {
            return Err(JsError::new_resolving(base, name));
        };
        let canonical = fs::canonicalize(&resolved).unwrap_or(resolved);
        Ok(canonical.to_string_lossy().into_owned())
    }
}

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    static STDOUT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn eval_js(
    entry_path: &Path,
    prelude: Option<&str>,
    source: &str,
    is_module: bool,
    timeout: Duration,
) -> ExecOutcome {
    RUNTIME.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let runtime = borrow.get_or_insert_with(|| {
            let rt = Runtime::new().expect("failed to create QuickJS runtime");
            rt.set_memory_limit(MEMORY_LIMIT);
            rt.set_max_stack_size(STACK_LIMIT);
            rt.set_loader(
                FixtureResolver,
                ScriptLoader::default().with_extension("mjs"),
            );
            rt
        });

        let timed_out = Arc::new(AtomicBool::new(false));
        let deadline = Instant::now() + timeout;
        let handler_flag = Arc::clone(&timed_out);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            if Instant::now() >= deadline {
                handler_flag.store(true, Ordering::Relaxed);
                true
            } else {
                false
            }
        })));

        let outcome = run_in_runtime(runtime, entry_path, prelude, source, is_module, &timed_out);

        runtime.set_interrupt_handler(None);
        runtime.run_gc();
        outcome
    })
}

fn run_in_runtime(
    runtime: &Runtime,
    entry_path: &Path,
    prelude: Option<&str>,
    source: &str,
    is_module: bool,
    timed_out: &AtomicBool,
) -> ExecOutcome {
    let Ok(context) = Context::full(runtime) else {
        return ExecOutcome::PreludeError("failed to create QuickJS context".into());
    };

    let entry_name = entry_path.to_string_lossy().into_owned();
    context.with(|ctx| {
        let globals = ctx.globals();
        let Ok(emit_fn) = Function::new(ctx.clone(), |line: String| {
            STDOUT.with(|buf| buf.borrow_mut().push(line));
        }) else {
            return ExecOutcome::PreludeError("failed to create emit callback".into());
        };
        let Ok(detach_fn) = Function::new(ctx.clone(), |mut ab: ArrayBuffer<'_>| {
            ab.detach();
        }) else {
            return ExecOutcome::PreludeError("failed to create detach callback".into());
        };
        let Ok(gc_fn) = Function::new(ctx.clone(), |ctx: Ctx<'_>| {
            ctx.run_gc();
        }) else {
            return ExecOutcome::PreludeError("failed to create gc callback".into());
        };
        if globals.set("__swc_next_emit", emit_fn).is_err()
            || globals.set("__swc_next_detach", detach_fn).is_err()
            || globals.set("__swc_next_gc", gc_fn).is_err()
        {
            return ExecOutcome::PreludeError("failed to bind host callbacks".into());
        }

        if let Err(err) = ctx.eval::<(), _>(BOOTSTRAP_JS).catch(&ctx) {
            return ExecOutcome::PreludeError(err.to_string());
        }

        if let Some(prelude) = prelude
            && !prelude.is_empty()
            && let Err(err) = ctx.eval::<(), _>(prelude).catch(&ctx)
        {
            return ExecOutcome::PreludeError(err.to_string());
        }

        STDOUT.with(|buf| buf.borrow_mut().clear());

        let exec_result = if is_module {
            run_module_code(&ctx, &entry_name, source, timed_out)
        } else {
            run_script_code(&ctx, &entry_name, source, timed_out)
        };

        let stdout = STDOUT.with(|buf| {
            let lines = buf.borrow();
            if lines.is_empty() {
                String::new()
            } else {
                let mut out = lines.join("\n");
                out.push('\n');
                out
            }
        });

        match exec_result {
            Ok(()) => ExecOutcome::Ok(stdout),
            Err(ExecErr::Timeout) => ExecOutcome::Timeout,
            Err(ExecErr::Exception {
                error_type,
                message,
            }) => ExecOutcome::Exception {
                error_type,
                message,
            },
        }
    })
}

enum ExecErr {
    Timeout,
    Exception {
        error_type: Option<String>,
        message: String,
    },
}

fn run_script_code<'js>(
    ctx: &Ctx<'js>,
    entry_name: &str,
    source: &str,
    timed_out: &AtomicBool,
) -> Result<(), ExecErr> {
    let mut options = EvalOptions::default();
    options.filename = Some(entry_name.to_owned());
    if let Err(err) = ctx
        .eval_with_options::<Value<'js>, _>(source, options)
        .catch(ctx)
    {
        return Err(classify_caught_error(ctx, err, timed_out));
    }
    if let Err(job_err) = ctx.drain_jobs() {
        if timed_out.load(Ordering::Relaxed) {
            return Err(ExecErr::Timeout);
        }
        return Err(match job_err.into_value(ctx) {
            Ok(val) => classify_value_error(val),
            Err(err) => classify_caught_error(ctx, CaughtError::from_error(ctx, err), timed_out),
        });
    }
    if timed_out.load(Ordering::Relaxed) {
        return Err(ExecErr::Timeout);
    }
    Ok(())
}

fn run_module_code<'js>(
    ctx: &Ctx<'js>,
    entry_name: &str,
    source: &str,
    timed_out: &AtomicBool,
) -> Result<(), ExecErr> {
    let promise = match Module::evaluate(ctx.clone(), entry_name, source).catch(ctx) {
        Ok(promise) => promise,
        Err(err) => return Err(classify_caught_error(ctx, err, timed_out)),
    };
    if let Err(job_err) = ctx.drain_jobs() {
        if timed_out.load(Ordering::Relaxed) {
            return Err(ExecErr::Timeout);
        }
        return Err(match job_err.into_value(ctx) {
            Ok(val) => classify_value_error(val),
            Err(err) => classify_caught_error(ctx, CaughtError::from_error(ctx, err), timed_out),
        });
    }
    if timed_out.load(Ordering::Relaxed) {
        return Err(ExecErr::Timeout);
    }
    if promise.state() == PromiseState::Rejected
        && let Some(Err(err)) = promise.result::<Value<'js>>()
    {
        return Err(classify_caught_error(
            ctx,
            CaughtError::from_error(ctx, err),
            timed_out,
        ));
    }
    Ok(())
}

fn classify_caught_error<'js>(
    _ctx: &Ctx<'js>,
    err: CaughtError<'js>,
    timed_out: &AtomicBool,
) -> ExecErr {
    if timed_out.load(Ordering::Relaxed) {
        return ExecErr::Timeout;
    }
    match err {
        CaughtError::Exception(exc) => {
            let message = exc.message().unwrap_or_else(|| exc.to_string());
            let error_type = extract_error_type(exc.as_object());
            ExecErr::Exception {
                error_type,
                message,
            }
        }
        CaughtError::Value(val) => classify_value_error(val),
        CaughtError::Error(err) => ExecErr::Exception {
            error_type: None,
            message: err.to_string(),
        },
    }
}

fn classify_value_error<'js>(val: Value<'js>) -> ExecErr {
    let error_type = val.as_object().and_then(extract_error_type);
    let message = val
        .as_string()
        .and_then(|s| s.to_string().ok())
        .or_else(|| {
            val.as_object()
                .and_then(|o| o.get::<_, String>("message").ok())
        })
        .unwrap_or_else(|| format!("{val:?}"));
    ExecErr::Exception {
        error_type,
        message,
    }
}

fn extract_error_type(obj: &Object<'_>) -> Option<String> {
    if let Ok(ctor) = obj.get::<_, Object<'_>>("constructor")
        && let Ok(name) = ctor.get::<_, String>("name")
        && !name.is_empty()
    {
        return Some(name);
    }
    obj.get::<_, String>("name").ok().filter(|s| !s.is_empty())
}
