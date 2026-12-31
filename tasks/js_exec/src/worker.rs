use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Condvar, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use serde::{Serialize, de::DeserializeOwned};

/// Maximum number of concurrent Node.js workers in the shared pool.
const MAX_WORKERS: usize = 8;

/// Recycle each worker process periodically to bound V8 heap/context memory
/// across long conformance and fuzzing runs.
const MAX_EVALS_PER_WORKER: usize = 2000;

/// Extra grace period on the host side beyond V8's internal script timeout so
/// V8 can report synchronous timeouts cleanly without killing the worker.
const HOST_TIMEOUT_GRACE: Duration = Duration::from_millis(500);

struct NodeWorker {
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<io::Result<String>>,
    evals: usize,
}

impl NodeWorker {
    fn spawn(script: &str) -> io::Result<Self> {
        let mut child = Command::new("node")
            .arg("--experimental-vm-modules")
            .arg("--expose-gc")
            .arg("--no-warnings")
            .arg("--max-old-space-size=512")
            .arg("-e")
            .arg(script)
            .env("SWC_NEXT_BOOTSTRAP", super::BOOTSTRAP_JS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err));
                        break;
                    }
                }
            }
        });

        Ok(Self {
            child,
            stdin,
            responses: rx,
            evals: 0,
        })
    }

    fn request<R: DeserializeOwned>(
        &mut self,
        request: &impl Serialize,
        timeout: Duration,
    ) -> io::Result<R> {
        let mut payload = serde_json::to_vec(request)?;
        payload.push(b'\n');
        self.stdin.write_all(&payload)?;
        self.stdin.flush()?;
        self.evals += 1;

        match self.responses.recv_timeout(timeout + HOST_TIMEOUT_GRACE) {
            Ok(line) => Ok(serde_json::from_str(&line?)?),
            Err(RecvTimeoutError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
            Err(RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("Node.js worker exited unexpectedly"))
            }
        }
    }
}

impl Drop for NodeWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct WorkerPoolState {
    idle: Vec<NodeWorker>,
    in_use: usize,
}

pub(super) struct WorkerPool {
    script: String,
    state: Mutex<WorkerPoolState>,
    available: Condvar,
    limit: usize,
}

impl WorkerPool {
    pub(super) fn new(script: &str) -> Self {
        let cores = thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2);
        let limit = cores.clamp(1, MAX_WORKERS);
        Self {
            script: format!("{script}\n{}", include_str!("worker.cjs")),
            state: Mutex::new(WorkerPoolState {
                idle: Vec::with_capacity(limit),
                in_use: 0,
            }),
            available: Condvar::new(),
            limit,
        }
    }

    pub(super) fn acquire(&self) -> io::Result<Session<'_>> {
        let worker = self.take_worker()?;
        Ok(Session {
            pool: self,
            worker: Some(worker),
        })
    }

    fn take_worker(&self) -> io::Result<NodeWorker> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(worker) = state.idle.pop() {
                state.in_use += 1;
                return Ok(worker);
            }
            if state.in_use < self.limit {
                state.in_use += 1;
                drop(state);
                match NodeWorker::spawn(&self.script) {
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

    fn release(&self, worker: Option<NodeWorker>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.in_use -= 1;
        if let Some(worker) = worker {
            state.idle.push(worker);
        }
        self.available.notify_one();
    }
}

/// Keeps a sequence of related requests on one process. A lost response
/// invalidates the connection, including any state retained by the worker.
pub(super) struct Session<'a> {
    pool: &'a WorkerPool,
    worker: Option<NodeWorker>,
}

impl Session<'_> {
    pub(super) fn request<R: DeserializeOwned>(
        &mut self,
        request: &impl Serialize,
        timeout: Duration,
    ) -> io::Result<R> {
        let worker = self.worker.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let result = worker.request(request, timeout);
        if result.is_err() {
            self.discard();
        }
        result
    }

    pub(super) fn discard(&mut self) {
        self.worker = None;
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let worker = self
            .worker
            .take()
            .filter(|worker| worker.evals < MAX_EVALS_PER_WORKER);
        self.pool.release(worker);
    }
}
