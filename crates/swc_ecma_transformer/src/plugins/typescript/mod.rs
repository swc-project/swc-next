//! `cargo run --example typescript`
//!
//! ```ts
#![doc = include_str!("../../../examples/typescript/input.ts")]
//! ```

mod analysis;
mod lower;
mod options;

pub(crate) use lower::TypeScript;
pub use options::{JsxImportOptions, TypeScriptOptions};
