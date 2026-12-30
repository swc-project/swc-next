//! Shared fixture checks for external Prettier plugins.
use std::{fs, path::Path};

use crate::util::workspace_root;

pub(super) fn read_document(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text.replace("\r\n", "\n"))
}

pub(super) fn fixture_revision(
    root: &Path,
    package: &str,
    version: &str,
) -> Result<String, String> {
    let path = root.join("package.json");
    let manifest: serde_json::Value = serde_json::from_str(&read_document(&path)?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if manifest["name"] != package || manifest["version"] != version {
        return Err(format!(
            "expected {package} {version} in {}",
            path.display()
        ));
    }
    let path = workspace_root()
        .map_err(|e| e.to_string())?
        .join("scripts/fixture-revisions.txt");
    let pins = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    pins.lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != package {
                return None;
            }
            fields.nth(1)
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("missing {package} revision in {}", path.display()))
}
