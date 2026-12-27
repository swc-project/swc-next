//! Prettier stores the first pass in Jest. Keep the few exceptions to
//! idempotence separate so the upstream fixtures stay untouched.

use std::{collections::BTreeMap, sync::LazyLock};

use serde::Deserialize;

use crate::formatter::{PRETTIER_COMPATIBILITY_VERSION, PRETTIER_FIXTURE_REVISION};

#[derive(Deserialize)]
struct References {
    version: String,
    revision: String,
    outputs: BTreeMap<String, Option<String>>,
}

static REFERENCES: LazyLock<References> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../snapshots/prettier-stable.json"))
        .expect("invalid stable Prettier snapshots")
});

pub fn validate(errors: &mut Vec<String>) {
    if REFERENCES.version != PRETTIER_COMPATIBILITY_VERSION
        || REFERENCES.revision != PRETTIER_FIXTURE_REVISION
    {
        errors.push(
            "refresh Prettier references with node tasks/testsuite/scripts/prettier-stable.mjs"
                .into(),
        );
    }
}

/// The full Jest key includes the options and snapshot number. A missing
/// entry uses the first pass. An explicit null means Prettier never settled.
pub fn output(key: &str, first: String) -> Option<String> {
    REFERENCES.outputs.get(key).cloned().unwrap_or(Some(first))
}
