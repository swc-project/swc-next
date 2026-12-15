//! JSON and JSONC source formatting.

pub use swc_next_formatter_json::{
    Error, FormatOptions, FormatRangeError, JsonDocumentProducer, SourceKind, SyntaxOptions,
    format, format_range,
};

pub use crate::FormatEdit;
