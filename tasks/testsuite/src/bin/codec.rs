use std::{fs, process::ExitCode};

use clap::Parser;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use testsuite::{
    cases::{Case, test262::Test262Case, typescript::TypeScriptParserCase},
    runner::{Runner, codec::CodecRunner},
    suite::{TestResult, to_snapshot},
    util::{crate_root, read_optional},
};

#[derive(Parser)]
#[command(about = "Run Rust -> JS -> Rust AST codec round-trip conformance suites")]
struct Args {
    /// Exit with a non-zero status when any snapshot changes.
    #[arg(long)]
    check: bool,

    /// Update snapshots without failing on changes (overrides `--check`).
    #[arg(long)]
    update: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    rayon::ThreadPoolBuilder::new()
        .stack_size(32 * 1024 * 1024)
        .build_global()
        .unwrap();

    let check = args.check && !args.update;
    let results = [
        run_suite::<Test262Case>(check),
        run_suite::<TypeScriptParserCase>(check),
    ];
    CodecRunner::shutdown();

    let panicked = results.iter().any(|(p, _)| *p);
    let changed = results.iter().any(|(_, c)| *c);
    if panicked {
        eprintln!("Codec conformance run contained one or more panics");
        ExitCode::FAILURE
    } else if check && changed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run_suite<C: Case>(check: bool) -> (bool, bool) {
    let cases = C::read();
    let results = cases
        .par_iter()
        .filter(|case| CodecRunner::should_run(*case))
        .map(CodecRunner::run)
        .collect::<Vec<_>>();
    let panicked = results
        .iter()
        .any(|result| matches!(result, TestResult::Panic { .. }));
    let runner_name = <CodecRunner as Runner<C>>::NAME;
    let snapshot = to_snapshot(runner_name, C::NAME, &results);
    let snapshot_path = crate_root()
        .join("snapshots")
        .join(format!("{runner_name}_{}.snap", C::NAME));
    let previous = read_optional(&snapshot_path).unwrap();
    let changed = previous.as_deref() != Some(snapshot.as_str());
    fs::write(&snapshot_path, &snapshot).unwrap();
    println!("Updated {}", snapshot_path.display());
    if check && changed {
        eprintln!("Snapshot changed: {}", snapshot_path.display());
    }
    (panicked, changed)
}
