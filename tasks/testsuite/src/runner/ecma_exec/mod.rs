//! Run each fixture once and compare every pipeline with the same native export.

mod pipeline;

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    panic::catch_unwind,
    time::Duration,
};

use js_exec::{ExportBaseline, ExportError};

pub use pipeline::Stage;

use crate::cases::ecma_exec::Case;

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
}

impl StageReport {
    pub fn failed_checks(&self) -> usize {
        self.failures.values().map(Vec::len).sum()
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
                Err(_) => Some("compiler panicked".into()),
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
