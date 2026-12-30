//! Format JSON or JSONC. Use [`SourceKind::from_path`] when a filename can
//! select manifest or stringify rules.
//!
//! ```
//! use swc_next_formatter::json::{self, SourceKind};
//!
//! let source = r#"{"items":[1,2,]}"#;
//! let output = json::format(source, SourceKind::Json, Default::default())?;
//! assert_eq!(output, "{ \"items\": [1, 2] }\n");
//! # Ok::<(), json::Error>(())
//! ```

pub use swc_next_formatter_json::{
    Error, FormatOptions, FormatRangeError, JsonDocumentProducer, SourceKind, SyntaxOptions,
    format, format_range,
};

pub use crate::FormatEdit;
