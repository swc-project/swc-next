//! Internal AST storage and binary transfer APIs.
//!
//! These APIs and their formats do not follow semantic versioning and may change
//! in any release. Producers and consumers must use matching SWC Next versions.

pub mod ast;
#[cfg(feature = "internal_raw_ast")]
#[doc(hidden)]
pub mod raw;
