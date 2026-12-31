# Native Parser Performance Optimization Log

> Baseline commit: `687038913` (`refactor(ast): redesign Ast::walk API and restore schema traversal order (#2428)`)  
> Environment: macOS arm64 (Apple M3 Pro, 128 B cache lines, 192 KiB L1i), `rustc 1.100.0`  
> Goal: Maximize native parser walltime performance on `typescript.js` (`Lang::Js`, 8.2 MiB) and `cal.com.tsx` (`Lang::Tsx`, 1.06 MiB) without significant binary size growth (`libswc_next_parser_bridge.dylib`).

---

## 1. Final Summary

### Core Targets (Paired Back-to-Back, Idle Clock)

| Metric | Baseline (`687038913`) | Final (Wave 19) | Delta |
|---|---:|---:|---:|
| `typescript.js` (`Lang::Js`) | `11.655 ms` | `9.882 ms` – `9.909 ms` | **`-15.0%` ~ `-15.7%`** |
| `cal.com.tsx` (`Lang::Tsx`) | `1.5671 ms` | `1.2616 ms` | **`-19.5%` ~ `-21.0%`** |
| `libswc_next_parser_bridge.dylib` (total) | `1,263,024 B` | `1,263,120 B` | **`+96 B` (`+0.008%`)** |
| `__TEXT` segment | `1,179,648 B` | `1,179,648 B` | **`0 B` (`0.00%`)** |
| `__text` section | — | `1,028,424 B` | Compact (`parse_expr_continue` saved ~19.5 KiB) |

### Full 11-File Paired Benchmark Matrix (Baseline vs Final)

| Fixture | Baseline | Final (Wave 19) | Delta |
|---|---:|---:|---:|
| `angular` | `466.11 µs` | `359.64 µs` | **`-22.84%`** |
| `cal.com.tsx` | `1.6200 ms` | `1.2992 ms` | **`-19.80%`** (idle `-19.5%` ~ `-21.0%`) |
| `mootools` | `288.64 µs` | `233.00 µs` | **`-19.28%`** |
| `typescript` | `12.793 ms` | `10.529 ms` | **`-17.70%`** (idle `-15.0%` ~ `-15.7%`) |
| `underscore` | `53.605 µs` | `45.562 µs` | **`-15.00%`** |
| `backbone` | `61.969 µs` | `53.166 µs` | **`-14.21%`** |
| `yui` | `270.35 µs` | `232.40 µs` | **`-14.04%`** |
| `three` | `2.0022 ms` | `1.7270 ms` | **`-13.74%`** |
| `jquery` | `380.11 µs` | `343.94 µs` | **`-9.52%`** |
| `hono-types` | `144.26 µs` | `131.61 µs` | **`-8.77%`** |
| `jquery.mobile` | `657.55 µs` | `611.25 µs` | **`-7.04%`** |

### Measurement Protocol

- macOS background daemons (notably `appstoreagent` periodically spiking to ~90% CPU) shift absolute walltimes by 5%–7% between distant runs.
- Every experiment was verified **back-to-back in the same shell invocation** against a prebuilt `HEAD` baseline binary and the previous best binary, using interleaved runs (`A-B-C-A-C`) whenever deltas were close.
- Binary size was measured on `cargo build --release -p swc_next_parser_bridge` via `ls -la target/release/libswc_next_parser_bridge.dylib` and `size -m`.

---

## 2. Wave-by-Wave Progression (Accepted Milestones)

| Wave | `typescript.js` vs Baseline | `cal.com.tsx` vs Baseline | `.dylib` Size | Key Changes |
|---|---:|---:|---:|---|
| Baseline (`687038913`) | `0.0%` | `0.0%` | `1,263,024 B` | Initial state |
| EXP3B | `-9.1%` | `-12.1%` | `1,279,600 B` (+1.31%) | Register-returned `Option<Token>`, unified `FAST_TABLE`, 8-block NEON `IdentifierBlocks`, member/call/param/JSX/import fast paths |
| Wave 8 | `-9.3%` | `-14.9%` | `1,279,616 B` (+1.31%) | `TokenTag` low-byte `PartialEq`, `#[repr(C)]` hot-field layout, JSX element/closing/braced fast paths, outlined `parse_call_expression_fallback`, inlined `reload` in `scan_reloaded` |
| Wave 9A | `-9.9%` | `-15.3%` | `1,279,616 B` (+1.31%) | Split `try_next_token_at::<true>` / `<false>`, TAGE-peeled `parse_statement_inner` + outlined `parse_statement_other` |
| Wave 10 | `-12.4%` | `-17.7%` | `1,296,128 B` (+2.62%) | `KEYWORD_TABLE_JS` (JS-only keyword table), contextual plain-ident call args, fused `import { ... } from "...";`, `{t("...")}` JSX braced call |
| Wave 11B | `-12.3%` – `-13.0%` | `-17.8%` | `1,279,616 B` (+1.31%) | `Identifier`-first `parse_expression_head`, string & 1–9 digit call args, `FAST_OPERATOR`-first + `?.` + 1-digit integer fast path |
| Wave 12A | `-12.8%` – `-13.1%` | `-18.0%` | `1,279,616 B` (+1.31%) | `MultiIndexVec::push` pointer-snapshot aliasing fix, line-start `FAST_IDENT`-first, frequency-ordered `parse_statement_inner` |
| Wave 15 | `-13.4%` | `-19.9%` | `1,279,632 B` (+1.31%) | Tight-punct `try_fast_punct_at`, blank-line 16 B indentation loop, `parse_jsx_children_fast`, `try_scan_member_arg` + `true`/`false`/`null`/`this.` call args, EOF `reload_eof` split |
| Wave 16 | `-13.5%` | `-19.8%` | `1,296,144 B` (+2.62%) | Single-word 64-bit keyword hash (`bit 63` for `len > 8`), `try_fast_punct_byte` in `parse_plain_identifier_or_member_chain`, `byte <= b' '` guard |
| Wave 17A | `-14.3%` | `-20.0%` | `1,296,144 B` (+2.62%) | Restored leaf `try_next_token` (inlined `check_long_keyword`), tail-called EOF reload, `try_next_token_non_op`, `if (...) {` / `else {` direct block dispatch |
| Wave 18B | `-14.5%` | `-19.4%` | `1,263,120 B` (**+0.008%**) | Outlined `parse_expr_continue` (-19.5 KiB `.text`!), `ascii_clean` fast path in `scan_in_blocks` (100% leaf `scan_reloaded`), 4-digit `number.rs` |
| Wave 19 | **`-15.0%` – `-15.7%`** | **`-19.5%` – `-21.0%`** | `1,263,120 B` (**+0.008%**) | Single-load SIMD `skip_single_line_block_comment` & `block_comment_end`, inline `/* Enum */` fast path in `parse_numeric_literal` and `try_scan_decimal_int_arg` |

---

## 3. Successful Optimizations (Kept)

### A. Allocator & AST Storage Layout
1. **`MultiIndexVec::push` cold growth & pointer snapshot** (`crates/swc_allocator/src/vec/multi_index_vec.rs`)
   - Extracted `#[cold] #[inline(never)] fn grow_one` and marked `grow_to` `#[cold] #[inline(never)]`, eliminating ~300 duplicated `checked_add(1).expect(...)` panic blocks.
   - Loaded `self.len`, stored `self.len = len + 1`, and snapshotted all field pointers into locals **before** writing through raw pointers. Previously LLVM assumed raw pointer writes could alias `self` and emitted 5 serialized loads (4 separate pointer loads + a redundant `self.len` reload) on every one of the 1.2M AST node creations; after the fix it emits two `ldp` instructions and zero `len` reload (`-0.63%` TS, `-0.33%` CAL, `-5.5 KiB` `.text`).
2. **Hot-field `#[repr(C)]` layout & `add_extra_data_slice` cleanup** (`crates/swc_ecma_ast/src/native/mod.rs`)
   - Placed `nodes` and `extra_data` first in `Ast` (`#[repr(C)]`) so hot fields sit in the first cache line.
   - Simplified `add_extra_data_slice` to a single capacity check + `copy_nonoverlapping` + `set_len` with a shared `#[cold] #[inline(never)] reserve_extra_data_cold`.

### B. Token Representation & Dispatch
3. **Dense `u8` `TokenTag::id()` & low-byte `PartialEq`/`Hash`** (`crates/swc_ecma_parser/src/token.rs`)
   - Every `TokenTag` discriminant stores a unique dense ID (`1..=159`) in its low byte. Implementing `PartialEq` and `Hash` over `self.id()` eliminates thousands of 32-bit `mov` + `movk` flag-constant materializations across `parser.rs`.
   - Added `pub(crate) mod tag_id` dense `u8` constants for compact jump-table switches.

### C. Lexer Core & SIMD Identifier Scanner
4. **Register-returned `try_next_token` (`Option<Token>`) & unified `FAST_TABLE`** (`crates/swc_ecma_parser/src/lexer.rs`)
   - Changed `try_next_token` to return `Option<Token>` (`NonZeroU128` in `x0, x1`) instead of writing through `&mut Token`, eliminating store-to-load stalls.
   - Replaced separate punctuation/class tables with a single `FAST_TABLE: [u32; 256]` (single load distinguishes single-char punct discriminants `>= 8` from `FAST_IDENT` and other classes).
   - Packed hot `Lexer` fields (`cursor`, `state`, `source`, `identifiers`, `keyword_table`) into the first 128 B cache line (`#[repr(C)]`).
   - Kept `try_next_token` as a **100% leaf function** (zero stack frame, tail-calling `try_identifier_token_reloaded` and `try_next_token_other`).
   - Split `try_next_token_at::<true>` (line-start, checks `FAST_IDENT` first, ~70% keywords) and `try_next_token_at::<false>` (mid-line, checks `FAST_PUNCT_MIN` first, ~85% non-keywords) so opposite-bias branches keep separate TAGE predictors.
   - Split `try_next_token_other` (`FAST_OPERATOR`-first + `?.`, `++`, `+=`) and outlined `try_next_token_non_op` (`FAST_DIGIT` 1-digit fast path, `FAST_DOT`, `FAST_SLASH`, `FAST_QUOTE`).
   - Accelerated `skip_line_feed_indentation` with 16-byte `ldp` space-skipping and kept blank lines (`\n\n`) inside the 16-byte loop.
5. **8-block (512 B + 64 B) NEON `IdentifierBlocks` with leaf reloads** (`crates/swc_ecma_parser/src/lexer/scan_ident/blocks.rs`)
   - Expanded lookup window from 2 blocks (128 B) to 8 blocks (512 B) + 1 lookahead block (64 B).
   - Computed `ascii_clean` / `tail_clean` via AArch64 NEON `veorq_u8` + tree-reduced 4-chunk `vminq_s8` (avoiding loop-carried dependency chains) and `vtstq_u8`.
   - Added `ascii_clean` fast path in `scan_in_blocks` and tail-called `#[cold] scan_reloaded_eof` / `scan_end_reloaded_eof`, turning both `scan_reloaded` and `scan_end_reloaded` into zero-spill leaf functions.
6. **Single-word 64-bit keyword hash + JS-only `KEYWORD_TABLE_JS`** (`crates/swc_ecma_parser/src/lexer.rs`, `blocks.rs`, `x86.rs`, `stateless.rs`, `scan_ident.rs`)
   - Added `KEYWORD_TABLE_JS` omitting 28 strictly TS-only contextual keywords (`type`, `symbol`, `is`, `module`, `constructor`, `string`, `object`, `number`, `any`, `undefined`, etc.) when parsing pure JS without token collection (`!lang.is_typescript() && !config.tokens()`). On `typescript.js`, this turns 12,125 occurrences directly into `TokenTag::Identifier` (`-2.5%` on TS alone!).
   - Packed `KeywordSlot::key` into a single 64-bit word (`bytes[0..min(len, 8)]` with bit 63 set iff `len > 8`, using the sign bit of `8 - len` since ASCII identifier bytes always have bit 7 == 0) with a 3-instruction ARM64 multiplier `0xd3e3_9123_0000_7cb1`. On the 99.5% common path, `keyword_at` performs **1 source load + 1 table load** instead of 2+2 and drops all 11 `high_mask` instructions.
7. **Single-load SIMD block comment scanning & inline `/* Enum */` fast path** (`crates/swc_ecma_parser/src/lexer.rs`, `parser.rs`)
   - Replaced overlapping double-load `u8x16` scan in `block_comment_end` with a single-load `u8x16` scan (`*` / `\n` / `\r` / `0xE2`) for single-line comments and `memchr(b'/')` once a line break is seen.
   - Added `skip_single_line_block_comment` + `record_inline_block_comment` (preserving exact `CommentMode::Flat` spans and `attached_to` offsets; skipping in `CommentMode::Annotations`).
   - Wired into `parse_numeric_literal` (handling 18,939 `265 /* Identifier */:` / `)` / `,` / `;` comments without 6 nested lexer calls) and `try_scan_decimal_int_arg` (handling 10,032 `foo(234 /* BinaryExpression */, ...)` call arguments inside `parse_call_expression_fast`), yielding `-1.9%` on `typescript.js`.
8. **1–4 digit decimal integer fast path** (`crates/swc_ecma_parser/src/number.rs`)
   - Unrolled `digit_pair` fast paths for 1–4 digit decimal integers and outlined `parse_number_literal_slow`.

### D. Parser Layout, Dispatch & Grammar Fast Paths
9. **Hot `Parser` `#[repr(C)]` layout, TAGE statement dispatch & outlined `parse_expr_continue`** (`crates/swc_ecma_parser/src/parser.rs`)
   - Packed `current_token`, `source`, 1-byte flags, `ast`, and `lexer` into the first cache lines.
   - Peeled the top 6 statement tags (`Identifier`, `Return`, `Const`, `If`, `Function`, `Let`) in `parse_statement_inner` into TAGE conditional branches and outlined the remaining jump table into `#[inline(never)] parse_statement_other` (preventing LLVM from re-merging them into `br`, cutting `parse_statement_inner` from `6.17% -> 4.55%`).
   - Restored `Identifier`-first + `is_numeric_literal()` bit-test in `parse_expression_head` (fixing a 4-deep binary search tree LLVM emitted for a flat `u8` match).
   - **Outlined `parse_expr_continue`** from `parse_expr_from_left_with_prec`, keeping the 2-instruction `tag.precedence() < minimum` fast exit inline while sharing one out-of-line postfix+Pratt infix loop across all ~70 `parse_expr` call sites. This cut **~19.5 KiB** of `.text`, bringing `libswc_next_parser_bridge.dylib` back to **`+96 B` (+0.008%)** of baseline while improving L1i locality.
   - Added direct `if (...) {` and `else {` / `else if` block dispatch in `parse_if_statement` without duplicating `parse_expr`.
10. **Tight-punctuation fast advance (`try_fast_punct_at` / `try_fast_punct_byte`)** (`crates/swc_ecma_parser/src/lexer.rs`, `parser.rs`)
    - Reused already-loaded next byte in `parse_plain_identifier_or_member_chain` and checked `FAST_TABLE[b] >= FAST_PUNCT_MIN` directly in `parse_call_expression_fast`, `parse_fused_member_chain_inline`, `parse_numeric_literal`, `parse_string_literal_unchecked`, `parse_boolean_literal`, `parse_null_literal`, and `parse_computed_member_expression`, eliminating >150,000 `try_next_token` calls on `typescript.js`.
11. **Member chain, call expression & formal parameter fast paths** (`crates/swc_ecma_parser/src/parser.rs`)
    - `parse_plain_identifier_or_member_chain` + `parse_this_or_member_chain` fusing contiguous `.prop` chains and trailing `(...)` calls.
    - `parse_call_expression_fast` (`MaybeUninit<[NodeId; 8]>`, outlined `parse_call_expression_fallback` eliminating FP/error spills) supporting plain & contextual identifiers, `true`/`false`/`null`, `this.prop` / `a.b.c` via outlined `try_scan_member_arg`, simple strings via outlined `try_scan_simple_string_arg`, and 1–9 digit decimal integers (with optional inline `/* ... */` comment) via outlined `try_scan_decimal_int_arg`.
    - `try_parse_simple_formal_parameters` for `()` and `(a, b, c)` parameter lists (96.4% hit rate on `typescript.js`).
12. **JSX & ESM import fast paths (major `cal.com.tsx` wins)** (`crates/swc_ecma_parser/src/parser.rs`, `lexer.rs`)
    - `try_parse_jsx_element_fast`, `parse_jsx_opening_attributes_and_close_fast` (inline whitespace + SIMD `find_jsx_quote`), `parse_jsx_closing_element_fast`.
    - `try_parse_simple_jsx_braced_expr` handling `{ident}`, `{a.b}`, `{true/false/null}`, and `{t("key")}` calls.
    - `parse_jsx_children_fast` scanning `<` / `{` directly via SIMD `find_jsx_text_end` without `scan_jsx_text` `Token` round-trips (cut `parse_jsx_children` from `3.95% -> 2.54%` on `cal.com.tsx`).
    - `parse_named_imports_fast` fused end-to-end with `from "...";` in `parse_import_declaration_from`.

---

## 4. Failed / Reverted Experiments (Do Not Repeat)

| # | Experiment | Observed Delta | Root Cause / Lesson |
|---:|---|---|---|
| 1 | **Wave 6A: Splitting `try_next_token` into `_sp` / `_nl` variants** | TS `+0.46%` slower | Apple M3 Pro TAGE already uses caller path history; splitting bloated L1i and added tail-call indirection. |
| 2 | **Wave 6B: `if (...) {` + `const x = ` fast paths inside `parse_variable_declarator` (duplicating `parse_expr`)** | TS regressed (`+0.23 ms` in `if`/`var_decl`) | Duplicating `#[inline(always)] parse_expr` into extra fast-path functions bloats hot `.text` and splits TAGE predictors. |
| 3 | **Wave 6C: Branchless `keyword_type_of_words` (`select_unpredictable`)** | CAL `-3.13%`, **TS `+3.63%` slower** | Removing the keyword-vs-ident branch strips critical correlation bits from Apple M3's TAGE BHR, hurting downstream parser branch prediction on `typescript.js`. |
| 4 | **Wave 6B: Serial `vminq_s8` loop in NEON `reload`** | `reload` `3.10% -> 4.02%` | 64-cycle loop-carried dependency chain; fixed by 4-chunk tree reduction `vminq_s8(vminq_s8(x0, x1), vminq_s8(x2, x3))`. |
| 5 | **Wave 5/6: `#[inline(never)] fn reload` called from `scan_reloaded`** | TS `+0.51%` slower | Extra call + register save/restore on every 512 B window reload; fixed by inlining `reload_full` into `scan_reloaded` and tail-calling `scan_reloaded_eof`. |
| 6 | **Wave 7A: Inline `key: "str"` / `key: ident` inside `parse_cover_property`** | TS `+0.48%`, CAL `+1.05%` | Bloated `parse_object_cover` (already 6.6 KiB) and degraded L1i/branch prediction. |
| 7 | **Wave 8: Merging `try_next_token_at::<true>` and `<false>`** | TS `+1.4%` (`cbz` samples `560 -> 833`) | Line-start (~70% keywords) and mid-line (~85% non-keywords) have opposite biases and thrash each other when sharing one `cbz`. |
| 8 | **Wave 8: Inline `try_scan_member_call_arg` inside `parse_call_expression_fast`** | TS `+0.9%` slower | Bloated `parse_call_expression_fast`'s hot loop & register pressure. (Outlining it as `#[inline(never)] try_scan_member_arg` in Wave 15 succeeded!) |
| 9 | **Wave 11A: Outlining `#[inline(never)] parse_non_ident_expression_head`** | TS flat, **CAL `+3.65%` slower** | TSX/JSX code has a high ratio of non-identifier heads (`<JSX>`, `"str"`, `{obj}`, `(arrow)`), paying an extra call + shared TAGE predictor. |
| 10 | **Wave 12B: Isolated branchless `b' '` skip (`start += u32::from(byte == b' ')`) in `try_next_token`** | **TS `+4.87%`**, **CAL `+2.90%` slower** | Adds a dependent 4-cycle L1d reload on the ~60% non-space tokens AND deprives TAGE BHR of leading-space history (which strongly predicts operators/idents vs tight punct). |
| 11 | **Wave 13: Statement fusions duplicating `parse_expr` (`try_parse_simple_var_declaration`, `parse_ident_assign_statement`, `parse_return_statement_slow`)** | TS `+1.18%`, CAL `+1.33%`, `.text` `+8.4 KiB` | Even eliminating ~70k `try_next_token` calls lost due to duplicating `parse_expr` across 3 new hot functions and fragmenting L1i + TAGE. |
| 12 | **Wave 14A: Early no-keyword skip `(first_byte < b'a') \| (len.wrapping_sub(2) >= 10)` in `try_scan_cached`** | **TS `+2.5%`**, **CAL `+1.5%` slower** | A 35%-taken unpredictable branch (~5 cycles avg mispredict penalty) costs more than executing the 11-cycle branchless hash + L1d lookup out-of-order. |
| 13 | **Wave 16 (bug, fixed in 17A): `#[cold] #[inline(never)] check_long_keyword` called non-tail inside `try_next_token`** | **TS `+2.4%`**, **CAL `+1.8%` slower** | A single non-tail `bl` forced a 48 B stack frame + `stp/ldp x29, x30` on all 1.4M `try_next_token` calls. Inlining `check_long_keyword` immediately recovered `-2.4%`. |
| 14 | **Wave 18A: Byte-loop 1–9 digit `parse_number_literal` + bitwise `(delim == b')') \| (delim == b',')`** | TS flat, **CAL `+1.9%` slower** | Replacing unrolled `digit_pair` with a byte loop slowed 2–3 digit numbers; bitwise `\|` on `)` / `,` hurt CAL's `delim` predictor. |
| 15 | **Batch tokenization (`[Token; 64]` buffer)** | Microbenchmarked & rejected | Pure tight-loop lexing on `typescript.js` prefix was only 12% faster (`1.161 ms -> 1.020 ms`) before buffer-pop and rewind/JSX/template invalidation overhead. Lexer is branch-mispredict bound (~8.9 ns/tok), not call-overhead bound. |

---

## 5. Microarchitecture & Compiler Rules (Apple M3 Pro / AArch64)

1. **Preserve TAGE BHR signal in `try_next_token`**: Do not convert informative lexer branches (`byte == b' '`, `keyword_type_of_words`) into branchless selects, and keep opposite-bias predictors (`LINE_BREAK = true` vs `false`) physically separate.
2. **Keep hot lexer functions 100% leaf**: Always verify with `objdump -d` that `try_next_token`, `try_next_token_other`, `scan_reloaded`, and `scan_end_reloaded` have zero `sub sp` / `stp x29, x30` on the fast path. Cold fallbacks must be tail calls (`return self.cold_fn(...)`).
3. **Never duplicate `parse_expr` for fast paths**: Adding a new fast-path function that calls `parse_expr` inflates hot `.text` and splits TAGE predictors. Fast paths that **do** win are tight, self-contained loops that finish without calling `parse_expr` (`.prop`, `foo(a, b, "s", 123)`, `(a, b)`, `<Tag a="b" c={x}>`, `import { a } from "m";`, `num /* c */ ;`).
4. **Watch LLVM switch re-merging**: Writing `if x == A` above `match x` in the same function lets LLVM merge them into a balanced search tree (putting the hottest case at depth 3–4) or an indirect jump table (`br`). Outline the cold `match` into `#[inline(never)]` (as in `parse_statement_other` and `try_next_token_non_op`), or separate hot checks with a bitflag guard (`is_numeric_literal()`).
5. **Snapshot SoA pointers before raw writes**: In `MultiIndexVec::push`, writing through raw pointers before updating `self.len` or loading subsequent field pointers causes LLVM to assume aliasing and serialize loads.

---

## 6. Remaining Hotspots & Future Opportunities

Wave 18B/19 `samply` profile on `typescript.js` (~`9.88 ms`):
- `Lexer::try_next_token`: **24.0%** (down from 61.4% in baseline)
- `Parser::parse_call_expression_fast` + `try_scan_member_arg` + `parse_arguments`: **14.2%**
- `Parser::parse_expr_continue`: **5.3%**
- `Parser::parse_statement_inner`: **4.7%**
- `IdentifierBlocks::scan_reloaded`: **4.3%**
- `Lexer::try_next_token_other` + `try_next_token_non_op`: **6.5%**
- `Parser::parse_ident_member_chain`: **3.7%**
- `Parser::try_parse_simple_formal_parameters`: **2.6%**

Promising directions for future work to close the remaining ~4–5% gap to `-20%` on `typescript.js`:
1. **Tight-punct fast advance in `parse_object_cover`, `parse_array_cover`, `parse_parenthesized_cover_inner`, and `parse_block_statement_body`** (eliminating remaining `try_next_token` calls after `}`, `]`, `)`).
2. **Optimize `parse_expr_continue` (now a single 5.3% function)**: Fast-path the first iteration (skipping redundant `precedence < minimum` / `Call` checks when entered directly from an infix operator) and inspect `parse_binary_expression` / `parse_logical_expression` codegen inside it.
3. **Wire `parse_expr_cold` into truly cold grammar rules** (`parse_class_decorated` [15 KiB], `parse_export_declaration` [6.5 KiB], `parse_enum_declaration` [3.5 KiB], `parse_for_statement_rest`, `parse_decorators`) to shrink `.text` further below baseline if more code-size headroom is needed.
4. **Profile `scan_reloaded` (4.3% TS, 4.7% CAL)** with 16-block (1 KiB) windows or reduced NEON ops per 64 B (`cmtst` + `bic` vs `and` + `cmeq` + `bic`), carefully keeping `IdentifierBlocks` out of `Lexer`'s first cache line if enlarged.
5. **Revisit `const x = <simple_literal_or_ident>;` / `return <simple_literal_or_ident>;`** *without* calling `parse_expr` (only handling leaf expressions like `return x;`, `return true;`, `return false;`, `return 0;` in 10 lines with zero `parse_expr` duplication).
