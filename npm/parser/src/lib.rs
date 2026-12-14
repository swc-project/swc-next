//! Internal native/Wasm parser bindings, wrapped by the public JavaScript API.
//!
//! These low-level APIs and binary protocols do not follow semantic versioning
//! and may change in any release. Use a matching JavaScript wrapper and decoder.

use swc_next_malloc as _;

pub mod parser;
