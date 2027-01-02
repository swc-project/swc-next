use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    process::Command,
};

pub fn crate_root() -> PathBuf {
    workspace_root().unwrap().join("tasks/testsuite")
}

pub fn workspace_root() -> io::Result<PathBuf> {
    let path = env::current_dir()?;
    for parent in path.ancestors() {
        if parent.join("Cargo.lock").is_file() {
            return Ok(parent.to_path_buf());
        }
    }
    Err(ErrorKind::NotFound.into())
}

pub fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

const EXPECTED_NODE_VERSION: &str = include_str!("../../../.node-version");

pub fn check_node_version() -> Result<(), String> {
    let expected = format!("v{}", EXPECTED_NODE_VERSION.trim());
    let output = Command::new("node")
        .arg("--version")
        .output()
        .map_err(|err| format!("Failed to run `node --version`: {err}"))?;
    if !output.status.success() {
        return Err(format!("`node --version` exited with {}", output.status));
    }
    let actual = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if actual != expected {
        return Err(format!(
            "Conformance requires Node.js {expected} (pinned in .node-version), found {actual}"
        ));
    }
    Ok(())
}
