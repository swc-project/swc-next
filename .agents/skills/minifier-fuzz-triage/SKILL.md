---
name: minifier-fuzz-triage
description: Run the minifier differential fuzzer (`tasks/minifier_fuzz`) and triage its findings. Recheck each new case, reject false positives, find the root cause, rewrite the case as realistic code, and rank the bugs that are worth an issue. Use only when a human explicitly asks to run or triage the minifier fuzzer.
---

# Minifier Fuzz Triage

The fuzzer decides mechanically that the minifier changed the behavior of a
program. This skill decides whether that change is a bug that users can meet,
and how important it is. Never accept a claim, yours or another agent's, that
the tool did not verify: every valid verdict needs a `check` result.

Read [the fuzzer README](../../../tasks/minifier_fuzz/README.md), the Issues
section of the root `AGENTS.md`, and `crates/swc_ecma_minifier/AGENTS.md`.

## 1. Run

Skip this step when the human gives a findings directory.

```sh
cargo build -p minifier_fuzz --profile conformance
target/conformance/minifier_fuzz run --duration <seconds> --out target/minifier-fuzz
```

Default to 600 seconds. Set `--jobs` below the CPU count when the machine is
busy. A run without a `new case:` line has nothing to triage; report the final
statistics line and stop.

## 2. Collect

A case is a directory `<out>/<bucket>/<shape>/` with `finding.json` and no
`triage.json`. Triage one case per bucket first, the one with the most `hits`
in `finding.json`. Triage the other cases of a bucket only when the first
case is not valid, because the cases of one bucket usually share a cause.

When there are many buckets, give each bucket to its own subagent with this
skill and the case path, and collect their `triage.json` files.

## 3. Triage one case

Read `input.js`, `options.json`, `output.js`, and `finding.json`.

1. **Recheck.** Run `check <case>/input.js`. Stop with verdict `fixed` when
   the result is `pass`, because the minifier changed since the run.
2. **Validity.** Find the smallest change between `input.js` and `output.js`
   that explains the difference in `finding.json`. Then reject the case
   (verdict `invalid`) when the difference comes from a documented assumption
   or from the oracle, for example:
   - The program changes built-in objects or prototypes while
     `pristineGlobals` is on.
   - The program observes `fn.length` with `keepFargs` off, or a function or
     class name with `keepFnNames` or `keepClassNames` off.
   - The output depends on error message text, source text, stack depth, or
     other values that the oracle should hide.
   The option documentation is in `crates/swc_ecma_minifier/src/options.rs`.
   For an oracle problem, also describe the fuzzer change that prevents it.
   Use verdict `engine` when the output is equivalent by the specification
   and V8 runs it differently. Output that V8 rejects is still a defect,
   because users run it in V8, even when the specification allows it.
3. **Root cause.** `active_options` in `finding.json` lists the options that
   the failure needs. Read the compression modules that implement them
   (`crates/swc_ecma_minifier/src/compress/`, `mangle*.rs`) and name the
   transformation and the condition that it misses. Do not change the
   minifier in this skill.
4. **Realistic rewrite.** Write `realistic.js` in the case directory: the
   smallest program that a person, a bundler, or a transpiler would plausibly
   produce and that shows the same defect. Keep `options.json`, or reduce it
   only when the defect does not need an option. Run
   `check <case>/realistic.js --options <case>/options.json`. Keep the
   rewrite only when the result is `fail` with the same `kind`. Try a few rewrites before you give up; a
   construct that only the generator writes, such as a getter that reads a
   global counter, is not by itself a reason to call the case contrived.
5. **Duplicates.** Search open and closed issues for the construct and the
   options:
   `gh issue list -R swc-project/swc-next-issues --state all --search "<terms>"`.
   Also compare with the other buckets of this run. Use verdict `duplicate`
   for a known defect.
6. **Value.** Use verdict `contrived` when no realistic rewrite reproduces
   the defect, as the Issues section of `AGENTS.md` describes. Otherwise use
   verdict `valid`, and choose `Priority` and `Effort` with the rules in that
   section.

Write `triage.json` in the case directory:

```json
{
  "verdict": "valid | invalid | engine | fixed | duplicate | contrived",
  "reason": "one or two sentences",
  "root_cause": "transformation and missed condition, or null",
  "realistic": "realistic.js or null",
  "priority": "Urgent | High | Medium | Low | null",
  "effort": "High | Medium | Low | null",
  "duplicate_of": "issue URL or null"
}
```

## 4. Report

Report one row for each bucket: bucket, verdict, priority, and a one-line
reason. For each `valid` case, show the realistic input, the options, the
expected and actual output, and the root cause.

File an issue only when the human asks for it, with `$add-issue` when it is
available. Follow the Issues section of `AGENTS.md`: file in
`swc-project/swc-next-issues`, set `Priority` and `Effort` as issue fields,
and add the `ECMA Minifier` label. Use the realistic input as the
reproduction and the case's `options.json` as the configuration.

After an issue exists, or for a bucket the human does not want to track,
append the bucket name to `<out>/known.txt` with the issue URL or the reason
as a `#` comment, so that later runs skip it.

When a fix lands, the human can copy `input.js` and `options.json` of the
case into `crates/swc_ecma_minifier/tests/fixtures/<area>/<name>/` and
generate `output.js` with `UPDATE=1`.
