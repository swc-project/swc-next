use std::path::{Path, PathBuf};

use swc_core::ecma::transforms::base::assumptions::Assumptions;
use swc_next::js::{JsTransformApiOptions, transformer::JsAssumptions};
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::MinifierOptions;

use crate::util::crate_root;

pub mod babel;
pub mod babel_parser;
pub mod minifier;
pub mod swc_transform;
pub mod test262;
pub mod typescript;

pub trait Case: Sized + Sync {
    const NAME: &'static str;

    fn read() -> Vec<Self>;
    fn path(&self) -> &Path;
    fn name(&self) -> &str;
    fn code(&self) -> &str;
    fn source_type(&self) -> SourceType;
    fn expected_source_type(&self) -> Option<SourceType> {
        None
    }
    fn lang(&self) -> Lang;
    fn expects_error(&self) -> bool;
    /// Whether a case expected to succeed also asserts that semantic analysis
    /// produces no early-error diagnostics.
    fn asserts_semantic_success(&self) -> bool {
        true
    }

    fn relative_path(&self) -> &Path {
        self.path().strip_prefix(crate_root()).unwrap()
    }
}

/// Fixture adapters provide the configuration consumed by the shared transform pipeline.
pub trait TransformCase: Case {
    fn options(&self) -> JsTransformApiOptions;

    /// Identifies the input unit when a fixture contains multiple virtual files.
    fn virtual_file_name(&self) -> Option<&str> {
        None
    }

    fn options_label(&self) -> Option<&str> {
        None
    }

    fn supports_options(&self) -> bool {
        true
    }

    /// An absent oracle requests JavaScript output validation and transform idempotence.
    fn expected_output(&self) -> Option<&str> {
        None
    }
}

/// Fixture adapters for the minifier snapshot runner.
pub trait MinifierSnapshotCase: Case {
    fn minifier_options(&self) -> MinifierOptions;

    /// Output of the reference minifier. An absent oracle skips the case.
    fn expected_output(&self) -> Option<&str>;
}

/// How a minifier execution differential test is executed and checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecMode {
    /// Compare stdout between the original source and the minified output.
    Stdout { require_non_empty: bool },
    /// Compare stdout across the original source and two minification passes.
    RepeatStdout,
    /// Execute a Test262 case (with harness preludes) and compare the outcome
    /// between the original source and the minified output.
    Test262,
}

/// Fixture adapters for the minifier execution differential runner.
pub trait MinifierExecCase: Case {
    fn minifier_options(&self) -> MinifierOptions;

    /// Returns `None` if this case is not eligible for execution testing.
    fn exec_mode(&self) -> Option<ExecMode>;

    /// Optional JavaScript prelude injected before executing the case.
    fn exec_prelude(&self) -> Option<String> {
        None
    }

    /// For negative runtime tests (e.g. Test262 `phase: runtime`), the
    /// expected error constructor name such as `"TypeError"`.
    fn expected_runtime_error(&self) -> Option<&str> {
        None
    }

    /// Whether the case uses the Test262 `async` flag (`$DONE`).
    fn is_async(&self) -> bool {
        false
    }
}

pub fn fixtures() -> PathBuf {
    crate_root().join("fixtures")
}

pub(super) fn assumptions(options: Assumptions) -> JsAssumptions {
    JsAssumptions {
        constant_super: Some(options.constant_super),
        ignore_function_length: Some(options.ignore_function_length),
        no_document_all: Some(options.no_document_all),
        object_rest_no_symbols: Some(options.object_rest_no_symbols),
        private_fields_as_properties: Some(options.private_fields_as_properties),
        pure_getters: Some(options.pure_getters),
        set_public_class_fields: Some(options.set_public_class_fields),
        set_spread_properties: Some(options.set_spread_properties),
    }
}
