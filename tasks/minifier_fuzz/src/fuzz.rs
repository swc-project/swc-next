//! The fuzzing loop: check programs, then minimize, reduce, and store each
//! finding.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use serde_json::{Value, json};
use swc_next_ecma_ast::SourceType;

use crate::{
    config::{Explicit, configs_for_program},
    engine,
    generate::generate,
    oracle::{Finding, Skip, Subject},
    reduce::{minimize_config, reduce},
    rng::Rng,
    store::{Recorded, Store, bucket_name, error_signature},
};

/// Where the programs come from.
pub enum Source {
    /// Generated programs, starting at a seed.
    Generator { seed: u64 },
    /// JavaScript files (`.js` scripts and `.mjs` modules).
    Corpus(Vec<PathBuf>),
}

pub struct Limits {
    /// Maximum number of programs.
    pub count: Option<u64>,
    pub duration: Option<Duration>,
}

#[derive(Default)]
struct Stats {
    programs: AtomicU64,
    invalid: AtomicU64,
    unsuitable: AtomicU64,
    checked: AtomicU64,
    findings: AtomicU64,
    new_cases: AtomicU64,
}

/// Shared state of the workers.
struct Context<'a> {
    store: &'a Store,
    stats: Stats,
}

/// Runs the loop on `jobs` threads and prints progress to stderr.
pub fn run(source: Source, limits: Limits, jobs: usize, store: &Store) -> Result<()> {
    engine::ensure_available()?;
    let context = Context {
        store,
        stats: Stats::default(),
    };
    let stats = &context.stats;
    let next = AtomicU64::new(0);
    let total = match &source {
        Source::Generator { .. } => limits.count,
        Source::Corpus(files) => Some(
            limits
                .count
                .map_or(files.len() as u64, |count| count.min(files.len() as u64)),
        ),
    };
    let deadline = limits.duration.map(|duration| Instant::now() + duration);
    let done = Mutex::new(0usize);
    let start = Instant::now();

    thread::scope(|scope| {
        for _ in 0..jobs {
            thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    loop {
                        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if total.is_some_and(|total| index >= total) {
                            break;
                        }
                        let (program, source_type, origin, seed) = match &source {
                            Source::Generator { seed } => {
                                let seed = seed.wrapping_add(index);
                                let program = generate(seed);
                                (
                                    program.code,
                                    program.source_type,
                                    format!("seed {seed}"),
                                    seed,
                                )
                            }
                            Source::Corpus(files) => {
                                let path = &files[index as usize];
                                let Ok(code) = fs::read_to_string(path) else {
                                    continue;
                                };
                                (
                                    code,
                                    corpus_source_type(path),
                                    path.display().to_string(),
                                    index,
                                )
                            }
                        };
                        check_program(&program, source_type, &origin, seed, &context);
                    }
                    *done.lock().unwrap() += 1;
                })
                .expect("spawn worker");
        }

        // Progress report.
        let mut last = Instant::now();
        while *done.lock().unwrap() < jobs {
            thread::sleep(Duration::from_millis(200));
            if last.elapsed() >= Duration::from_secs(10) {
                last = Instant::now();
                print_stats(stats, start);
            }
        }
    });
    print_stats(stats, start);
    Ok(())
}

fn print_stats(stats: &Stats, start: Instant) {
    let programs = stats.programs.load(Ordering::Relaxed);
    let seconds = start.elapsed().as_secs_f64().max(0.001);
    eprintln!(
        "[{:>6.0}s] programs {programs} ({:.0}/s), invalid {}, unsuitable {}, checked {}, \
         findings {}, new cases {}",
        seconds,
        programs as f64 / seconds,
        stats.invalid.load(Ordering::Relaxed),
        stats.unsuitable.load(Ordering::Relaxed),
        stats.checked.load(Ordering::Relaxed),
        stats.findings.load(Ordering::Relaxed),
        stats.new_cases.load(Ordering::Relaxed),
    );
}

/// `.mjs` files are modules. A `.js` file is a module when the
/// `options.json` next to it says so.
pub fn corpus_source_type(path: &Path) -> SourceType {
    if path.extension().is_some_and(|extension| extension == "mjs") {
        return SourceType::Module;
    }
    let options = path.with_file_name("options.json");
    let module = fs::read_to_string(options)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|options| options["source_type"] == json!("module"));
    if module {
        SourceType::Module
    } else {
        SourceType::Script
    }
}

fn check_program(
    program: &str,
    source_type: SourceType,
    origin: &str,
    seed: u64,
    context: &Context<'_>,
) {
    let stats = &context.stats;
    stats.programs.fetch_add(1, Ordering::Relaxed);
    let subject = match Subject::new(program, source_type) {
        Ok(subject) => subject,
        Err(Skip::InvalidInput(_)) => {
            stats.invalid.fetch_add(1, Ordering::Relaxed);
            return;
        }
        Err(_) => {
            stats.unsuitable.fetch_add(1, Ordering::Relaxed);
            return;
        }
    };
    stats.checked.fetch_add(1, Ordering::Relaxed);

    let mut rng = Rng::new(seed ^ 0x5eed_c0f1);
    for config in configs_for_program(&mut rng) {
        match subject.check(&config) {
            Ok(None) => {}
            Ok(Some(finding)) => {
                stats.findings.fetch_add(1, Ordering::Relaxed);
                if let Some(path) = handle_finding(&subject, &config, finding, origin, context) {
                    stats.new_cases.fetch_add(1, Ordering::Relaxed);
                    eprintln!("new case: {}", path.display());
                }
                // One finding per program; other configurations usually
                // report the same defect.
                return;
            }
            Err(_) => return,
        }
    }
}

/// Whether `found` is the same defect as `expected` for reduction purposes.
fn same_defect(expected: &Finding, found: &Finding) -> bool {
    match (expected, found) {
        (Finding::Panic { message: a }, Finding::Panic { message: b }) => {
            a.rsplit(" at ").next() == b.rsplit(" at ").next()
        }
        (Finding::InvalidOutput { error: a, .. }, Finding::InvalidOutput { error: b, .. }) => {
            error_signature(a) == error_signature(b)
        }
        _ => expected.kind() == found.kind(),
    }
}

fn check(source: &str, source_type: SourceType, config: &Value) -> Option<Finding> {
    Subject::new(source, source_type)
        .ok()?
        .check(config)
        .ok()
        .flatten()
}

/// Minimizes the configuration, reduces the program, and stores the case.
/// Returns the case directory for a new case.
fn handle_finding(
    subject: &Subject<'_>,
    config: &Value,
    finding: Finding,
    origin: &str,
    context: &Context<'_>,
) -> Option<PathBuf> {
    let store = context.store;
    let source_type = subject.source_type;
    // The bucket of a panic or invalid output does not depend on the options,
    // so a full bucket needs no minimization.
    let early = matches!(
        finding,
        Finding::Panic { .. } | Finding::InvalidOutput { .. }
    );
    if early
        && store
            .skip_bucket(&bucket_name(&finding, source_type, &[]))
            .is_some()
    {
        return None;
    }
    let minimal = minimize_config(config, |candidate| {
        subject
            .check(candidate)
            .ok()
            .flatten()
            .is_some_and(|found| same_defect(&finding, &found))
    });
    let active = Explicit::from_config(&minimal).active();
    let bucket = bucket_name(&finding, source_type, &active);
    if !early && store.skip_bucket(&bucket).is_some() {
        return None;
    }

    let reduced = reduce(subject.source, source_type, |candidate| {
        let Ok(subject) = Subject::new(candidate, source_type) else {
            return false;
        };
        subject
            .check(&minimal)
            .ok()
            .flatten()
            .is_some_and(|found| same_defect(&finding, &found))
    });
    let final_finding = Subject::new(&reduced, source_type)
        .ok()?
        .check(&minimal)
        .ok()
        .flatten()?;
    match store.record(
        &bucket,
        active,
        source_type,
        &minimal,
        &reduced,
        subject.source,
        origin.to_owned(),
        final_finding,
    ) {
        Ok(Recorded::New(path)) => Some(path),
        Ok(_) => None,
        Err(error) => {
            eprintln!("failed to store a case in {bucket}: {error:#}");
            None
        }
    }
}

/// Result of checking one file with each configuration.
pub fn check_file(
    source: &str,
    source_type: SourceType,
    configs: &[Value],
) -> Result<Vec<(Value, Value)>> {
    let subject = match Subject::new(source, source_type) {
        Ok(subject) => subject,
        Err(skip) => anyhow::bail!("cannot check the input: {}", skip.reason()),
    };
    let mut results = Vec::new();
    for config in configs {
        let result = match subject.check(config) {
            Ok(None) => json!({ "result": "pass" }),
            Ok(Some(finding)) => json!({ "result": "fail", "finding": finding }),
            Err(skip) => json!({ "result": "skip", "reason": skip.reason() }),
        };
        results.push((config.clone(), result));
    }
    Ok(results)
}

/// Reduces a file that fails with `config`, keeping the kind of failure.
pub fn reduce_file(source: &str, source_type: SourceType, config: &Value) -> Result<String> {
    let Some(finding) = check(source, source_type, config) else {
        anyhow::bail!("the input does not fail with this configuration");
    };
    Ok(reduce(source, source_type, |candidate| {
        let Ok(subject) = Subject::new(candidate, source_type) else {
            return false;
        };
        subject
            .check(config)
            .ok()
            .flatten()
            .is_some_and(|found| same_defect(&finding, &found))
    }))
}
