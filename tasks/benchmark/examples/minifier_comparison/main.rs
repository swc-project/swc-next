//! Minifies scripts with the SWC Next minifier and the `swc_ecma_minifier`
//! crate, and writes both outputs and a JSON report.
//!
//! ```sh
//! cargo run --release -p benchmark --example minifier_comparison -- <out-dir> <input>...
//! ```
//!
//! Each input is a `.js` file or a directory that is searched for `.js`
//! files. Outputs go to `<out-dir>/next/<n>.js` and `<out-dir>/swc/<n>.js`,
//! where `<n>` is the input's index in `<out-dir>/report.json`. The report
//! records the minify time of each minifier and an error when the output does
//! not parse again or reads a global name that the input does not read, which
//! usually means that the minifier removed a declaration that is still used.
//! It also records whether the SWC Next output changes when it is minified
//! again without mangling, which its fixture tests do not allow. Inputs are
//! parsed as scripts and keep comments, so both minifiers see
//! `/* #__PURE__ */` annotations. Both use their default options.

use std::{
    env, fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Instant,
};

mod next;
mod swc;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

struct Outcome {
    /// Minify time in seconds, without parsing and printing.
    time: f64,
    /// The output, or the error that stopped minification.
    result: Result<String, String>,
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(out_dir) = args.next().map(PathBuf::from) else {
        eprintln!("usage: minifier_comparison <out-dir> <input>...");
        return ExitCode::FAILURE;
    };
    let mut inputs = Vec::new();
    for arg in args {
        collect(&PathBuf::from(arg), &mut inputs);
    }
    inputs.sort();
    for name in ["next", "swc"] {
        fs::create_dir_all(out_dir.join(name)).unwrap();
    }

    let threads = env::var("THREADS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&threads: &usize| threads > 0)
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |n| n.get()));
    let next_index = AtomicUsize::new(0);
    let records = Mutex::new(vec![String::new(); inputs.len()]);
    thread::scope(|scope| {
        for _ in 0..threads {
            thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(scope, || {
                    loop {
                        let index = next_index.fetch_add(1, Ordering::Relaxed);
                        let Some(input) = inputs.get(index) else {
                            break;
                        };
                        let record = run(index, input, &out_dir);
                        records.lock().unwrap()[index] = record;
                    }
                })
                .unwrap();
        }
    });

    let records = records.into_inner().unwrap();
    let report = format!("[\n{}\n]\n", records.join(",\n"));
    fs::write(out_dir.join("report.json"), report).unwrap();
    ExitCode::SUCCESS
}

fn collect(path: &Path, inputs: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            collect(&entry.unwrap().path(), inputs);
        }
    } else if path.extension().is_some_and(|extension| extension == "js") {
        inputs.push(path.to_owned());
    }
}

fn run(index: usize, input: &Path, out_dir: &Path) -> String {
    let source = fs::read_to_string(input).unwrap();
    let input_globals = next::globals(&source).unwrap_or_default();
    let mut fields = vec![
        format!("\"index\":{index}"),
        format!("\"input\":{}", json_string(&input.to_string_lossy())),
        format!("\"size\":{}", source.len()),
    ];
    for (name, minify) in [
        ("next", next::minify as fn(&str) -> Outcome),
        ("swc", swc::minify),
    ] {
        let start = Instant::now();
        let outcome = catch_unwind(AssertUnwindSafe(|| minify(&source))).unwrap_or_else(|panic| {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            Outcome {
                time: start.elapsed().as_secs_f64(),
                result: Err(format!("panic: {message}")),
            }
        });
        let error = match outcome.result {
            Ok(code) => {
                let error = match next::globals(&code) {
                    Ok(globals) => {
                        let added: Vec<_> = globals.difference(&input_globals).cloned().collect();
                        (!added.is_empty())
                            .then(|| format!("output: new globals {}", added.join(", ")))
                    }
                    Err(error) => Some(format!("output: {error}")),
                };
                if name == "next" && !next::is_stable(&code) {
                    fields.push("\"unstable\":true".to_owned());
                }
                fs::write(out_dir.join(name).join(format!("{index}.js")), code).unwrap();
                error
            }
            Err(error) => Some(error),
        };
        fields.push(format!(
            "\"{name}\":{{\"time\":{},\"error\":{}}}",
            outcome.time,
            error.map_or_else(|| "null".to_owned(), |error| json_string(&error)),
        ));
    }
    format!("{{{}}}", fields.join(","))
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}
