use std::path::Path;

use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::MinifierOptions;

use super::MinifierFixture;
use crate::cases::{Case, MinifierCase, MinifierRuntimeCase, RuntimeMode};

const SWC_MINIFIER_DIRS: &[&str] = &["fixture", "pass-1", "pass-default"];

/// SWC minifier fixtures. The reference output is SWC's `output.js`.
#[derive(Debug)]
pub struct SwcMinifierCase(MinifierFixture);

impl Case for SwcMinifierCase {
    const NAME: &'static str = "swc";

    fn read() -> Vec<Self> {
        MinifierFixture::read_all(SWC_MINIFIER_DIRS, "output.js")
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

impl MinifierCase for SwcMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.0.options.clone()
    }

    fn expected_output(&self) -> Option<&str> {
        self.0.expected.as_deref()
    }
}

impl MinifierRuntimeCase for SwcMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.0.runtime_options.clone()
    }

    fn runtime_mode(&self) -> Option<RuntimeMode> {
        if self.0.skip_runtime {
            return None;
        }
        if self.0.has_repeat_stdout {
            Some(RuntimeMode::RepeatStdout)
        } else if self.0.has_expected_stdout {
            Some(RuntimeMode::Stdout {
                require_non_empty: false,
            })
        } else {
            None
        }
    }
}
