use swc_next_ecma_minifier::{CompressOptions, MangleOptions, MinifierOptions};

use crate::cases::{Case, ExecMode, MinifierExecCase, test262::Test262Case};

impl MinifierExecCase for Test262Case {
    fn minifier_options(&self) -> MinifierOptions {
        MinifierOptions {
            compress: Some(CompressOptions {
                keep_class_names: true,
                keep_fn_names: true,
                ..CompressOptions::default()
            }),
            mangle: Some(MangleOptions {
                keep_class_names: true,
                keep_fn_names: true,
                ..MangleOptions::default()
            }),
        }
    }

    fn exec_mode(&self) -> Option<ExecMode> {
        if !self.is_runtime_eligible() {
            return None;
        }
        // `Function.prototype.toString()` tests assert exact comments and
        // whitespace from the original source, which minification intentionally
        // removes.
        let path = self.path().to_string_lossy().replace('\\', "/");
        if path.contains("built-ins/Function/prototype/toString/") {
            return None;
        }
        Some(ExecMode::Test262)
    }

    fn exec_prelude(&self) -> Option<String> {
        self.runtime_prelude()
    }

    fn expected_runtime_error(&self) -> Option<&str> {
        self.expected_runtime_error()
    }

    fn is_async(&self) -> bool {
        self.is_async()
    }
}
