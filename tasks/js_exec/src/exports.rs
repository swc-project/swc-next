use std::{borrow::Cow, io, path::Path, sync::LazyLock, time::Duration};

use serde::{Deserialize, Serialize};

use crate::worker::{Session, WorkerPool};

static POOL: LazyLock<WorkerPool> = LazyLock::new(|| WorkerPool::new(include_str!("exports.cjs")));
const WORKSPACE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
    entry: &'a str,
    source: &'a str,
    timeout_ms: u64,
    baseline: bool,
    workspace: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Response {
    Ok,
    Difference { message: String },
    Error { message: String },
    Environment { message: String },
}

/// Only failures attributable to the program belong in a conformance report.
#[derive(Debug, Clone)]
pub enum ExportError {
    /// An invalid export, a runtime failure, or a difference in observed values.
    Program(String),
    /// A worker or helper could not be loaded, or a baseline could not be replayed.
    Environment(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Program(message) | Self::Environment(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ExportError {}

/// The observable export of a trusted, self-contained JavaScript fixture.
///
/// The worker retains a copy of the original value in V8. Only source and
/// diagnostics cross the process boundary. Each evaluation gets its own realm.
/// A baseline holds a worker from the bounded pool until dropped.
pub struct ExportBaseline<'a> {
    entry: Cow<'a, str>,
    original: &'a str,
    timeout: Duration,
    session: Option<Session<'static>>,
}

impl<'a> ExportBaseline<'a> {
    /// Run an ESM default export or CommonJS module export. The fixture may
    /// export plain data directly or a native Promise that fulfills with it.
    pub fn new(entry: &'a Path, original: &'a str, timeout: Duration) -> Result<Self, ExportError> {
        if !matches!(
            entry.extension().and_then(|ext| ext.to_str()),
            Some("mjs" | "cjs")
        ) {
            return Err(ExportError::Program(
                "expected an .mjs or .cjs entry".into(),
            ));
        }
        let mut baseline = Self {
            entry: entry.to_string_lossy(),
            original,
            timeout,
            session: None,
        };
        baseline.start()?;
        Ok(baseline)
    }

    /// Compare a generated program with the original, including the Promise
    /// boundary, array holes, signed zero and NaN. A failed evaluation that
    /// invalidates a worker only requires replaying this fixture.
    pub fn compare(&mut self, source: &str) -> Result<(), ExportError> {
        if self.session.is_none() {
            self.start().map_err(|error| {
                ExportError::Environment(format!("replaying original: {error}"))
            })?;
        }
        self.evaluate(source, false)
    }

    fn start(&mut self) -> Result<(), ExportError> {
        self.session = Some(
            POOL.acquire()
                .map_err(|e| ExportError::Environment(format!("starting Node.js: {e}")))?,
        );
        self.evaluate(self.original, true)
    }

    fn evaluate(&mut self, source: &str, baseline: bool) -> Result<(), ExportError> {
        let request = Request {
            entry: &self.entry,
            source,
            timeout_ms: self.timeout.as_millis().clamp(1, i32::MAX as u128) as u64,
            baseline,
            workspace: (!baseline).then_some(WORKSPACE),
        };
        let session = self
            .session
            .as_mut()
            .expect("worker acquired before evaluation");
        match session.request(&request, self.timeout) {
            Ok(Response::Ok) => Ok(()),
            Ok(Response::Difference { message }) => Err(ExportError::Program(message)),
            Ok(Response::Environment { message }) => Err(ExportError::Environment(message)),
            Ok(Response::Error { message }) => {
                session.discard();
                self.session = None;
                Err(ExportError::Program(message))
            }
            Err(error) => {
                self.session = None;
                if error.kind() == io::ErrorKind::TimedOut {
                    Err(ExportError::Program("execution timed out".into()))
                } else {
                    Err(ExportError::Environment(format!("Node.js worker: {error}")))
                }
            }
        }
    }
}
