# SWC transformer v1

- Match SWC's core behavior and defaults for the options in scope. Keep upstream function, type, and field names where they have direct counterparts. Add `/// SWC:` links pinned to the upstream commit and source line.
- Intentional behavioral, option, or default divergences from legacy SWC's transformer must be justified by **modernity**. Whenever introducing or changing an intentional divergence, record or update the corresponding ADR in [docs/swc-divergences.md](docs/swc-divergences.md)
- Adapt the code to SWC Next's AST handles, builders, and resolver. Reuse the existing helper injection and hygiene infrastructure.
- Port upstream visitors with `Visit` or `VisitMut`. Use a visitor for a single hook and `TraverseMut` for a pass composed of multiple hooks.
- Set `const VISIT_TS_TYPES: bool = false;` on every `Visit`, `VisitMut`, `Traverse`, or `TraverseMut` implementation that does not inspect pure TypeScript type subtrees, rather than leaving the default `true` or manually overriding `visit_ts_type`. This avoids dead TypeScript traversal codegen and skips type subtrees at runtime.
- Follow existing Rust option groups and defaults. Expose only the requested options and keep serialization out of this crate.
- Wire passes into `Transformer::transform` in SWC's pipeline order. Module passes run after compatibility lowering, so their generated syntax must respect the target.
- Use the existing SWC compile conformance suite. Add focused regression coverage only for behavior the suite misses.
- Pay attention to the code style in [AGENTS.MD](../../AGENTS.md).
- Don't use long full qualified names.
