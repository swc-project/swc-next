use std::{
    io::{BufReader, BufWriter, Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Condvar, Mutex, OnceLock},
    thread,
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Severity, ffi::ast};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};

use crate::{
    cases::Case,
    runner::{Runner, ast_compare},
    suite::TestResult,
    util::crate_root,
};

const MAX_WORKERS: usize = 8;

pub struct CodecRunner;

impl CodecRunner {
    pub fn shutdown() {
        if let Some(pool) = WORKER_POOL.get() {
            pool.shutdown();
        }
    }
}

impl<C: Case> Runner<C> for CodecRunner {
    const NAME: &'static str = "codec";

    fn should_run(case: &C) -> bool {
        !case.expects_error()
    }

    fn run(case: &C) -> TestResult {
        let path = case.relative_path().to_path_buf();
        match catch_unwind(AssertUnwindSafe(|| run_case(case))) {
            Ok(Ok(true)) => TestResult::Passed {
                path,
                negative: false,
            },
            Ok(Ok(false)) => TestResult::Skipped { path },
            Ok(Err(error)) => {
                let error = if path.file_name().and_then(|name| name.to_str()) == Some(case.name())
                    || case.name().is_empty()
                {
                    error
                } else {
                    format!("{}: {error}", case.name())
                };
                TestResult::Failed {
                    path,
                    error,
                    negative: false,
                }
            }
            Err(_) => TestResult::Panic {
                path,
                negative: false,
            },
        }
    }
}

fn run_case<C: Case>(case: &C) -> Result<bool, String> {
    let source = case.code();
    let options = ParserOptions {
        source_type: case.source_type(),
        lang: case.lang(),
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let allocator = Allocator::new();
    let parsed = Parser::init(&allocator, source, options, NoTokenParserConfig).parse();
    if parsed
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
    {
        return Ok(false);
    }

    let original = parsed.ast;
    let source_utf16_len = source.encode_utf16().count();
    let mut incoming = vec![0; ast::buffer_size(&original, &[])];
    ast::serialize_into(&original, &[], &mut incoming, source_utf16_len);

    let encoded = worker_pool().roundtrip(&incoming, source.as_bytes())?;

    // SAFETY: `codec-worker.mjs` uses the matching `@swc-next/protocol` encoder
    // against the exact `source` bytes and UTF-16 length sent above.
    let restored = unsafe {
        ast::deserialize_owned_with_source(&encoded, source, source_utf16_len, &allocator)
    }
    .map_err(|err| err.to_string())?;
    ast_compare::compare(&original, &restored, true)?;
    Ok(true)
}

static WORKER_POOL: OnceLock<WorkerPool> = OnceLock::new();

fn worker_pool() -> &'static WorkerPool {
    WORKER_POOL.get_or_init(WorkerPool::new)
}

struct WorkerPool {
    state: Mutex<PoolState>,
    available: Condvar,
}

struct PoolState {
    idle: Vec<CodecWorker>,
    in_use: usize,
    max_workers: usize,
}

impl WorkerPool {
    fn new() -> Self {
        let max_workers = thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(4)
            .clamp(1, MAX_WORKERS);
        Self {
            state: Mutex::new(PoolState {
                idle: Vec::with_capacity(max_workers),
                in_use: 0,
                max_workers,
            }),
            available: Condvar::new(),
        }
    }

    fn roundtrip(&self, incoming: &[u8], source: &[u8]) -> Result<Vec<u8>, String> {
        let mut worker = self.acquire()?;
        let result = worker.roundtrip(incoming, source);
        match result {
            Ok(response) => {
                self.release(Some(worker));
                response
            }
            Err(io_error) => {
                // Force-kill broken workers before Drop::wait so a stuck child
                // cannot hang shutdown or poison subsequent cases.
                let _ = worker.child.kill();
                drop(worker);
                self.release(None);
                Err(io_error)
            }
        }
    }

    fn acquire(&self) -> Result<CodecWorker, String> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(worker) = state.idle.pop() {
                state.in_use += 1;
                return Ok(worker);
            }
            if state.in_use < state.max_workers {
                state.in_use += 1;
                drop(state);
                match CodecWorker::spawn() {
                    Ok(worker) => return Ok(worker),
                    Err(err) => {
                        self.release(None);
                        return Err(err);
                    }
                }
            }
            state = self
                .available
                .wait(state)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    fn release(&self, worker: Option<CodecWorker>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.in_use -= 1;
        if let Some(worker) = worker {
            state.idle.push(worker);
        }
        self.available.notify_one();
    }

    fn shutdown(&self) {
        let workers = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut state.idle)
        };
        drop(workers);
    }
}

struct CodecWorker {
    child: Child,
    stdin: Option<BufWriter<ChildStdin>>,
    stdout: BufReader<ChildStdout>,
}

impl CodecWorker {
    fn spawn() -> Result<Self, String> {
        let script = crate_root().join("scripts/codec-worker.mjs");
        // Deep expression fixtures need more stack than Node's default.
        let mut child = Command::new("node")
            .arg("--stack-size=16384")
            .arg(&script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|err| format!("failed to spawn {}: {err}", script.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "missing stdin on codec worker".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "missing stdout on codec worker".to_owned())?;
        Ok(Self {
            child,
            stdin: Some(BufWriter::new(stdin)),
            stdout: BufReader::new(stdout),
        })
    }

    /// Returns `Err` on transport failure (worker should be discarded) and
    /// `Ok(Err(msg))` when the JS codec reported an error cleanly.
    fn roundtrip(
        &mut self,
        incoming: &[u8],
        source: &[u8],
    ) -> Result<Result<Vec<u8>, String>, String> {
        let buf_len =
            u32::try_from(incoming.len()).map_err(|_| "AST buffer exceeds u32".to_owned())?;
        let source_len =
            u32::try_from(source.len()).map_err(|_| "source exceeds u32".to_owned())?;

        let stdin = self.stdin.as_mut().expect("codec worker stdin closed");
        let mut header = [0u8; 8];
        header[..4].copy_from_slice(&buf_len.to_le_bytes());
        header[4..].copy_from_slice(&source_len.to_le_bytes());
        stdin
            .write_all(&header)
            .and_then(|()| stdin.write_all(incoming))
            .and_then(|()| stdin.write_all(source))
            .and_then(|()| stdin.flush())
            .map_err(|err| format!("codec worker write failed: {err}"))?;

        let mut resp_header = [0u8; 5];
        self.stdout
            .read_exact(&mut resp_header)
            .map_err(|err| format!("codec worker read failed: {err}"))?;
        let status = resp_header[0];
        let payload_len = u32::from_le_bytes([
            resp_header[1],
            resp_header[2],
            resp_header[3],
            resp_header[4],
        ]) as usize;
        let mut payload = vec![0u8; payload_len];
        self.stdout
            .read_exact(&mut payload)
            .map_err(|err| format!("codec worker payload read failed: {err}"))?;

        match status {
            0 => Ok(Ok(payload)),
            1 => Ok(Err(String::from_utf8_lossy(&payload).into_owned())),
            other => Err(format!("codec worker returned invalid status {other}")),
        }
    }
}

impl Drop for CodecWorker {
    fn drop(&mut self) {
        // Closing stdin causes the worker loop to exit cleanly on EOF.
        self.stdin.take();
        let _ = self.child.wait();
    }
}
