# AGENTS.md

## Semantic JS API Design

- Keep public semantic API fields and types orthogonal: each property should model one independent dimension rather than overlapping with derived flags or folding separate axes into one enum or wrapper type (for example, `Reference` separates target declaration `space`, type-only context `isType`, and runtime access `isRead`/`isWrite`).
- Keep JS `Scope` lookups (`bindings`, `getBinding`, `getOwnBinding`) lexical-only and derived lazily from `declarations` rather than serializing Rust's auxiliary lookup tables (`ts_scope_containers`, `ts_enum_members`, `ts_namespace_members`, `internal_names`, `symbol_links`, `hoisting_variables`). Full Rust resolution—including merged TypeScript `enum`/`namespace` blocks—is exposed through `Semantic.bindingOf` and `Semantic.referenceOf`.
