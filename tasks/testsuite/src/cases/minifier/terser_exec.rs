use std::{fs, path::Path, sync::OnceLock};

use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::MinifierOptions;

use super::{MinifierFixture, minifier_fixtures};
use crate::cases::{Case, MinifierCase, MinifierRuntimeCase, RuntimeMode};

const TERSER_MINIFIER_DIRS: &[&str] = &["terser/compress"];

/// Shared prelude for Terser executable fixtures (`terser_exec_base.js`).
fn terser_exec_base() -> &'static str {
    static BASE: OnceLock<String> = OnceLock::new();
    BASE.get_or_init(|| {
        fs::read_to_string(minifier_fixtures().join("terser_exec_base.js")).unwrap_or_default()
    })
}

/// Terser compress fixtures, as ported to SWC's minifier test suite.
#[derive(Debug)]
pub struct TerserMinifierCase(MinifierFixture);

impl Case for TerserMinifierCase {
    const NAME: &'static str = "terser";

    fn read() -> Vec<Self> {
        MinifierFixture::read_all(TERSER_MINIFIER_DIRS, "output.terser.js")
            .unwrap()
            .into_iter()
            .map(Self)
            .collect()
    }

    fn path(&self) -> &Path {
        &self.0.path
    }

    fn name(&self) -> &str {
        &self.0.name
    }

    fn code(&self) -> &str {
        &self.0.input
    }

    fn source_type(&self) -> SourceType {
        self.0.source_type
    }

    fn lang(&self) -> Lang {
        Lang::Js
    }

    fn expects_error(&self) -> bool {
        false
    }
}

impl MinifierCase for TerserMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.0.options.clone()
    }

    fn expected_output(&self) -> Option<&str> {
        self.0.expected.as_deref()
    }
}

impl MinifierRuntimeCase for TerserMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.0.runtime_options.clone()
    }

    fn runtime_mode(&self) -> Option<RuntimeMode> {
        if self.0.skip_runtime {
            return None;
        }
        if self.0.has_expected_stdout {
            Some(RuntimeMode::Stdout {
                require_non_empty: false,
            })
        } else if self.0.input.contains("console.") {
            Some(RuntimeMode::Stdout {
                require_non_empty: true,
            })
        } else {
            None
        }
    }

    fn runtime_prelude(&self) -> Option<String> {
        Some(terser_exec_base().to_owned())
    }
}
