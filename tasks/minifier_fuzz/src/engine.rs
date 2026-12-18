//! Runs programs in Node.js (V8).
//!
//! Each thread keeps one long-lived Node.js process (`worker.cjs`) and sends
//! it one program at a time, so the cost of starting Node.js is paid only
//! once. The worker runs each program in a new context with its own time
//! limit. A watchdog here kills a worker that does not answer in time, and
//! the next run starts a new one.

use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use swc_next_ecma_ast::SourceType;

const WORKER_JS: &str = include_str!("worker.cjs");

/// Extra time for the watchdog on top of the time limit of a program.
const WATCHDOG_MARGIN: Duration = Duration::from_secs(10);
/// Runs before a worker is replaced, to bound its memory. V8 collects the
/// discarded contexts late, so a worker grows by about 0.13 MB per run until it
/// is replaced; 1000 runs keep it near 200 MB.
const RUNS_PER_WORKER: u32 = 1000;

/// Result of one run.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed {
        stdout: String,
    },
    Threw {
        stdout: String,
        /// The constructor name of the thrown value, or empty for a
        /// primitive.
        error: String,
        message: String,
    },
    Timeout,
    /// V8 rejects the source with an early error.
    Rejected {
        message: String,
    },
    /// The program imports a module, or the worker failed.
    Unsupported {
        message: String,
    },
}

#[derive(Serialize)]
struct Request<'a> {
    source: &'a str,
    module: bool,
    timeout: u64,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Response {
    Completed {
        stdout: String,
    },
    Threw {
        stdout: String,
        error: String,
        message: String,
    },
    Timeout,
    Rejected {
        message: String,
    },
    Unsupported {
        message: String,
    },
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<String>,
    runs: u32,
}

impl Worker {
    fn spawn() -> Result<Self> {
        let mut child = Command::new("node")
            .arg("--experimental-vm-modules")
            .arg("--no-warnings")
            .arg("-e")
            .arg(WORKER_JS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("start node; Node.js must be on PATH")?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, responses) = channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            responses,
            runs: 0,
        })
    }

    /// Runs one program. Returns `None` when the worker does not answer in
    /// time, and an error when it is broken.
    fn run(&mut self, request: &Request<'_>, timeout: Duration) -> Result<Option<Outcome>> {
        self.runs += 1;
        let mut line = serde_json::to_string(request)?;
        line.push('\n');
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.flush()?;
        let response = match self.responses.recv_timeout(timeout + WATCHDOG_MARGIN) {
            Ok(response) => response,
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            Err(RecvTimeoutError::Disconnected) => bail!("the worker exited"),
        };
        Ok(Some(match serde_json::from_str(&response)? {
            Response::Completed { stdout } => Outcome::Completed { stdout },
            Response::Threw {
                stdout,
                error,
                message,
            } => Outcome::Threw {
                stdout,
                error,
                message,
            },
            Response::Timeout => Outcome::Timeout,
            Response::Rejected { message } => Outcome::Rejected { message },
            Response::Unsupported { message } => Outcome::Unsupported { message },
        }))
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

thread_local! {
    static WORKER: RefCell<Option<Worker>> = const { RefCell::new(None) };
}

/// Runs `source` in this thread's worker with a time limit.
///
/// Returns an error only when Node.js cannot start.
pub fn run(source: &str, source_type: SourceType, timeout: Duration) -> Result<Outcome> {
    let request = Request {
        source,
        module: source_type == SourceType::Module,
        timeout: timeout.as_millis() as u64,
    };
    WORKER.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|worker| worker.runs >= RUNS_PER_WORKER)
        {
            *slot = None;
        }
        let worker = match slot.as_mut() {
            Some(worker) => worker,
            None => slot.insert(Worker::spawn()?),
        };
        match worker.run(&request, timeout) {
            Ok(Some(outcome)) => Ok(outcome),
            // The worker is still busy, so replace it.
            Ok(None) => {
                *slot = None;
                Ok(Outcome::Timeout)
            }
            Err(error) => {
                *slot = None;
                Ok(Outcome::Unsupported {
                    message: format!("worker: {error:#}"),
                })
            }
        }
    })
}

/// Checks that Node.js can run programs.
pub fn ensure_available() -> Result<()> {
    match run("", SourceType::Script, Duration::from_secs(5))? {
        Outcome::Completed { .. } => Ok(()),
        outcome => bail!("the Node.js worker does not work: {outcome:?}"),
    }
}
