//! Run each fixture once and compare every pipeline with the same native export.

mod pipeline;

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    panic::catch_unwind,
    path::PathBuf,
    time::Duration,
};

use js_exec::{ExportBaseline, ExportError};
use rayon::prelude::*;

pub use pipeline::Stage;

use crate::{
    cases::ecma_exec::{self, Case},
    suite::{TestResult, write_snapshot},
};

pub struct Options {
    pub stages: Vec<Stage>,
    pub targets: Vec<String>,
    pub timeout: Duration,
    pub show_output: bool,
}

impl Default for Options {
    fn default() -> Self {
        let mut targets = vec!["esnext".into()];
        targets.extend((2015..=2026).rev().map(|year| format!("es{year}")));
        Self {
            stages: Stage::ALL.to_vec(),
            targets,
            timeout: Duration::from_secs(2),
            show_output: false,
        }
    }
}

#[derive(Default)]
pub struct StageReport {
    pub checks: usize,
    pub failures: BTreeMap<String, Vec<String>>,
    panicked: bool,
}

impl StageReport {
    pub fn failed_checks(&self) -> usize {
        self.failures.values().map(Vec::len).sum()
    }

    fn result(&self, path: PathBuf) -> TestResult {
        if self.panicked {
            return TestResult::Panic {
                path,
                negative: false,
            };
        }
        if self.failures.is_empty() {
            return TestResult::Passed {
                path,
                negative: false,
            };
        }
        let error = self
            .failures
            .iter()
            .map(|(reason, labels)| {
                format!(
                    "[{}] {}",
                    labels.join(", "),
                    reason.replace(['\r', '\n'], "\\n")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        TestResult::Failed {
            path,
            error,
            negative: false,
        }
    }
}

pub struct Report {
    pub stages: BTreeMap<Stage, StageReport>,
    pub executions: usize,
}

pub fn run_case(case: &Case, options: &Options) -> Result<Report, ExportError> {
    let source = fs::read_to_string(&case.path)
        .map_err(|error| ExportError::Environment(error.to_string()))?;
    let mut baseline = ExportBaseline::new(&case.path, &source, options.timeout)?;
    let mut compare = |code: &String| {
        let mut error = match baseline.compare(code) {
            Ok(()) => return Ok(None),
            Err(ExportError::Program(message)) => message,
            Err(error) => return Err(error),
        };
        if options.show_output {
            error.push('\n');
            error.push_str(code);
        }
        Ok(Some(error))
    };

    // Distinct configurations, even across stages, often produce the same code.
    // Execute it once but keep every affected configuration in the report.
    let mut outputs = HashMap::new();
    let mut stages = BTreeMap::new();
    for &stage in &options.stages {
        let mut report = StageReport::default();
        for pipeline in pipeline::pipelines(stage, &options.targets, &case.metadata.variants) {
            report.checks += 1;
            let error = match catch_unwind(|| pipeline.emit(&case.name, &source)) {
                Ok(Ok(code)) => outputs
                    .entry(code)
                    .or_insert_with_key(&mut compare)
                    .clone()?,
                Ok(Err(reason)) => Some(reason),
                Err(_) => {
                    report.panicked = true;
                    Some("compiler panicked".into())
                }
            };
            if let Some(reason) = error {
                report
                    .failures
                    .entry(reason)
                    .or_default()
                    .push(pipeline.name());
            }
        }
        stages.insert(stage, report);
    }
    Ok(Report {
        stages,
        executions: outputs.len(),
    })
}

/// Only the complete pinned matrix can update snapshots. An invalid original
/// has no comparison baseline, so fail before replacing any of the four files.
pub fn update_snapshots() -> Result<bool, String> {
    let corpus = ecma_exec::discover(&ecma_exec::pinned_root(), "")?;
    let options = Options::default();
    let reports = corpus
        .cases
        .par_iter()
        .map(|case| {
            run_case(case, &options).map_err(|error| match error {
                ExportError::Program(message) => format!("{} [original] {message}", case.name),
                ExportError::Environment(message) => format!("{} [runner] {message}", case.name),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut panicked = false;
    for stage in Stage::ALL {
        let mut checks = 0;
        let mut failed = 0;
        let results = corpus
            .cases
            .iter()
            .zip(&reports)
            .map(|(case, report)| {
                let result = &report.stages[&stage];
                checks += result.checks;
                failed += result.failed_checks();
                result.result(PathBuf::from(&case.name))
            })
            .collect::<Vec<_>>();
        let name = stage.runner_name();
        println!(
            "{name} * {}: {failed}/{checks} checks failed",
            ecma_exec::NAME
        );
        panicked |= write_snapshot(name, ecma_exec::NAME, &results);
    }
    Ok(panicked)
}
