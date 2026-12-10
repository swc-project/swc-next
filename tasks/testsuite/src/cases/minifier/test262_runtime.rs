use swc_next_ecma_minifier::{CompressOptions, MangleOptions, MinifierOptions};

use crate::cases::{Case, MinifierRuntimeCase, RuntimeMode, test262::Test262Case};

impl MinifierRuntimeCase for Test262Case {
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

    fn runtime_mode(&self) -> Option<RuntimeMode> {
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
        Some(RuntimeMode::Test262)
    }

    fn runtime_prelude(&self) -> Option<String> {
        self.runtime_prelude()
    }

    fn expected_runtime_error(&self) -> Option<&str> {
        self.expected_runtime_error()
    }

    fn is_async(&self) -> bool {
        self.is_async()
    }
}
