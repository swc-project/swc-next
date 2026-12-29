# AGENTS.md

## Semantic JS API Design

- Keep public semantic API fields and types orthogonal: each property should model one independent dimension rather than overlapping with derived flags or folding separate axes into one enum or wrapper type (for example, `Reference` separates target declaration `space`, type-only context `isType`, and runtime access `isRead`/`isWrite`).
