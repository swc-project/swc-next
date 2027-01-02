use std::{path::PathBuf, process::ExitCode, time::Duration};

use clap::Parser;
use js_exec::ExportError;
use rayon::prelude::*;
use testsuite::{
    cases::ecma_exec::{discover, pinned_root},
    runner::ecma_exec::{Options, Stage, run_case, update_snapshots},
    util::check_node_version,
};

/// Compare native JavaScript exports against SWC Next output.
#[derive(Parser)]
struct Args {
    /// Trusted local checkout overriding the pinned ecma-exec-conformance fixture.
    corpus: Option<PathBuf>,
    /// Select cases by path, topic, feature or source URL substring.
    #[arg(long, default_value = "")]
    filter: String,
    /// Comma-separated stages (default: all). Use transform for v1 or transform-v2 for v2.
    #[arg(long, value_enum, value_delimiter = ',')]
    stage: Vec<Stage>,
    /// Transform target (ES edition or browserslist query). Repeat to compare targets.
    #[arg(long)]
    target: Vec<String>,
    /// Execution time per program, in milliseconds.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=2147483647))]
    timeout_ms: Option<u32>,
    /// Include emitted JavaScript with failures.
    #[arg(long)]
    show_output: bool,
    /// Refresh all execution snapshots using the complete pinned matrix.
    #[arg(long, conflicts_with_all = ["corpus", "filter", "stage", "target", "timeout_ms", "show_output"])]
    update: bool,
}

fn run(args: Args) -> Result<ExitCode, String> {
    if args.update {
        check_node_version()?;
        return Ok(if update_snapshots()? {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    let mut options = Options::default();
    if !args.stage.is_empty() {
        options.stages.retain(|stage| args.stage.contains(stage));
    }
    if !args.target.is_empty() {
        if !options.stages.iter().any(Stage::is_transform) {
            return Err("--target requires transform or transform-v2".into());
        }
        options.targets = args.target;
    }
    if let Some(ms) = args.timeout_ms {
        options.timeout = Duration::from_millis(ms.into());
    }
    options.show_output = args.show_output;
    let corpus = discover(&args.corpus.unwrap_or_else(pinned_root), &args.filter)?;
    let reports: Vec<_> = corpus
        .cases
        .par_iter()
        .map(|case| run_case(case, &options))
        .collect();

    let mut invalid = 0;
    let mut executions = 0;
    let mut checks = 0;
    let mut failed = 0;
    let mut failed_cases = 0;
    for (case, report) in corpus.cases.iter().zip(reports) {
        let header = || eprintln!("FAIL {} ({})", case.name, case.metadata.sources[0]);
        let report = match report {
            Ok(report) => report,
            Err(ExportError::Environment(reason)) => {
                return Err(format!("{} [runner] {reason}", case.name));
            }
            Err(ExportError::Program(reason)) => {
                invalid += 1;
                header();
                eprintln!("  [original] {reason}");
                continue;
            }
        };
        executions += report.executions;
        checks += report
            .stages
            .values()
            .map(|stage| stage.checks)
            .sum::<usize>();
        let count = report
            .stages
            .values()
            .map(|stage| stage.failed_checks())
            .sum::<usize>();
        if count == 0 {
            continue;
        }
        failed_cases += 1;
        failed += count;
        header();
        for (reason, labels) in report.stages.values().flat_map(|stage| &stage.failures) {
            eprintln!("  [{}] {reason}", labels.join(", "));
        }
    }
    println!(
        "{} cases, {invalid} invalid originals, {failed_cases} failing cases, {failed}/{checks} checks failed, {executions} distinct outputs executed, {} deferred",
        corpus.cases.len(),
        corpus.deferred
    );
    Ok(if invalid + failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    let args = Args::parse();
    rayon::ThreadPoolBuilder::new()
        .stack_size(32 * 1024 * 1024)
        .build_global()
        .unwrap();
    match run(args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
