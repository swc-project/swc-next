//! Confirmation of a stored case in Node.js (V8).
//!
//! The fuzzer runs programs in QuickJS. A case is more valuable when the
//! original and the minified program also behave differently in the engine
//! that users run. The runner defines the same `console` as QuickJS runs, so
//! the output is comparable.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use js_exec::BOOTSTRAP_JS;
use serde::Serialize;
use swc_next_ecma_ast::SourceType;

use crate::oracle::{Behavior, error_name, hide_error_messages};

const TIMEOUT: Duration = Duration::from_secs(10);
const THREW_MARKER: &str = "\u{0}THREW ";

const RUNNER: &str = r#"
const fs = require("fs");
const vm = require("vm");
const { pathToFileURL } = require("url");
const [, , bootstrapPath, programPath, mode] = process.argv;
globalThis.__swc_next_emit = (line) => process.stdout.write(line + "\n");
globalThis.__swc_next_detach = () => {};
globalThis.__swc_next_gc = () => {};
vm.runInThisContext(fs.readFileSync(bootstrapPath, "utf8"));
function report(error) {
  // An empty name means a primitive or an object without a constructor name.
  const name =
    (error && typeof error === "object" && error.constructor && error.constructor.name) || "";
  // Writes to a pipe are synchronous on Linux, so no job runs after this.
  process.stdout.write("\0THREW " + name + "\n");
  process.exit(0);
}
process.on("uncaughtException", report);
// QuickJS ignores unhandled rejections.
process.on("unhandledRejection", () => {});
if (mode === "module") {
  import(pathToFileURL(programPath).href).catch(report);
} else {
  vm.runInThisContext(fs.readFileSync(programPath, "utf8"), { filename: programPath });
}
"#;

/// Runs programs in Node.js with the same `console` as QuickJS.
pub struct NodeRunner {
    work: PathBuf,
    runner: PathBuf,
    bootstrap: PathBuf,
    next_file: AtomicU64,
}

impl NodeRunner {
    /// Prepares the runner files in `work`. Returns `None` when Node.js is
    /// not available.
    pub fn new(work: &Path) -> Result<Option<Self>> {
        let available = Command::new("node")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !available {
            return Ok(None);
        }
        fs::create_dir_all(work)?;
        let runner = work.join("runner.cjs");
        let bootstrap = work.join("bootstrap.js");
        fs::write(&runner, RUNNER)?;
        fs::write(&bootstrap, BOOTSTRAP_JS)?;
        Ok(Some(Self {
            work: work.to_owned(),
            runner,
            bootstrap,
            next_file: AtomicU64::new(0),
        }))
    }

    pub fn run(&self, source: &str, source_type: SourceType) -> Result<Behavior> {
        let extension = if source_type == SourceType::Module {
            "mjs"
        } else {
            "js"
        };
        let index = self.next_file.fetch_add(1, Ordering::Relaxed);
        let program = self.work.join(format!("program-{index}.{extension}"));
        fs::write(&program, source)?;
        let result = run_node(&self.runner, &self.bootstrap, &program, source_type);
        let _ = fs::remove_file(&program);
        result
    }

    /// Whether `original` and `minified` behave differently in Node.js and
    /// `original` behaves as `expected` (its QuickJS behavior). A different
    /// original behavior means an engine difference, not a minifier defect.
    pub fn reproduces(
        &self,
        original: &str,
        minified: &str,
        source_type: SourceType,
        expected: &Behavior,
    ) -> bool {
        let Ok(node_original) = self.run(original, source_type) else {
            return false;
        };
        if &node_original != expected {
            return false;
        }
        self.run(minified, source_type)
            .is_ok_and(|node_minified| node_minified != node_original)
    }
}

impl Drop for NodeRunner {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.work);
    }
}

#[derive(Serialize)]
pub struct Confirmation {
    pub original: Behavior,
    pub minified: Behavior,
    /// The behaviors differ in Node.js too.
    pub reproduces: bool,
}

/// Runs `input.js` and `output.js` of the case in `directory` with Node.js
/// and writes `node.json`.
pub fn confirm(directory: &Path, source_type: SourceType) -> Result<Confirmation> {
    let runner = NodeRunner::new(&directory.join("node"))?.context("Node.js is not available")?;
    let run = |name: &str| -> Result<Behavior> {
        let source = fs::read_to_string(directory.join(name))
            .with_context(|| format!("read {name} in {}", directory.display()))?;
        runner.run(&source, source_type)
    };
    let original = run("input.js")?;
    let minified = run("output.js")?;
    let confirmation = Confirmation {
        reproduces: original != minified,
        original,
        minified,
    };
    fs::write(
        directory.join("node.json"),
        serde_json::to_string_pretty(&confirmation)? + "\n",
    )?;
    Ok(confirmation)
}

fn run_node(
    runner: &Path,
    bootstrap: &Path,
    program: &Path,
    source_type: SourceType,
) -> Result<Behavior> {
    let mode = if source_type == SourceType::Module {
        "module"
    } else {
        "script"
    };
    let mut child = Command::new("node")
        .arg(runner)
        .arg(bootstrap)
        .arg(program)
        .arg(mode)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("run node")?;
    // Read the output on another thread so that a full pipe cannot block
    // the child.
    let mut pipe = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = pipe.read_to_end(&mut buffer);
        buffer
    });
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Ok(Behavior::Timeout);
        }
        thread::sleep(Duration::from_millis(10));
    }
    let status = child.wait()?;
    let buffer = reader.join().unwrap_or_default();
    if !status.success() {
        bail!("node exited with {status}");
    }
    let stdout = String::from_utf8_lossy(&buffer).into_owned();
    Ok(match stdout.find(THREW_MARKER) {
        Some(index) => Behavior::Threw {
            stdout: hide_error_messages(&stdout[..index]),
            error: {
                let name = stdout[index + THREW_MARKER.len()..].trim_end();
                error_name((!name.is_empty()).then(|| name.to_owned()))
            },
        },
        None => Behavior::Completed {
            stdout: hide_error_messages(&stdout),
        },
    })
}
