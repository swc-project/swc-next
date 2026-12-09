# swc_ecma_minifier

## Documentation

- **Crate root (`src/lib.rs`)**: Keep the crate-level doc concise with a high-level summary, a short before/after `js` example, and links to the public API and option types.
- **Options (`src/options.rs`)**: Document each option in 1–2 concise sentences stating what it does, its default, and essential caveats. Avoid long prose walls or internal implementation details.
- **Optimization modules (`src/compress/*.rs`, `src/mangle*.rs`)**: Give each module a concise `//!` summary and a `js` before/after code block illustrating the optimization it performs.
