use std::{
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde::de::DeserializeOwned;

/// Exchanges one JSON line per request with a pinned Prettier guest.
pub(super) struct PrettierWorker {
    child: Child,
    input: Option<BufWriter<ChildStdin>>,
    output: BufReader<ChildStdout>,
}

impl PrettierWorker {
    pub(super) fn start(script: &Path) -> Result<Self, String> {
        let mut child = Command::new("node")
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("start {}: {e}", script.display()))?;
        let input = BufWriter::new(child.stdin.take().expect("piped stdin"));
        let output = BufReader::new(child.stdout.take().expect("piped stdout"));
        Ok(Self {
            child,
            input: Some(input),
            output,
        })
    }

    pub(super) fn request<T: DeserializeOwned>(&mut self, request: &[u8]) -> Result<T, String> {
        let stdin = self.input.as_mut().expect("worker is running");
        stdin
            .write_all(request)
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("send Prettier request: {e}"))?;
        let mut line = String::new();
        if self
            .output
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("Prettier guest closed stdout before responding".into());
        }
        serde_json::from_str(&line).map_err(|e| format!("decode Prettier response: {e}"))
    }

    pub(super) fn finish(mut self) -> Result<(), String> {
        drop(self.input.take());
        let mut tail = String::new();
        if self
            .output
            .read_line(&mut tail)
            .map_err(|e| e.to_string())?
            != 0
        {
            return Err("unexpected extra response from Prettier guest".into());
        }
        let status = self.child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Prettier guest exited with {status}"))
        }
    }
}

impl Drop for PrettierWorker {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
