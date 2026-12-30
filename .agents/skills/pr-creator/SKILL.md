---
name: pr-creator
description: Use when asked to create a pull request for this repository. Follow its branch safety rules, title convention, pull request template, reference policy, and concise English writing style. Create draft PRs by default after a dry run and explicit human approval.
---

# Pull request creator

## Steps

1. Confirm the current branch with `git branch --show-current`.
   If it is the default branch, create and switch to a new branch before doing anything else.
   Use a descriptive branch name, preferably `feat-<topic>` or `fix-<topic>`.

2. Review local changes with `git status --short`.
   Do not revert unrelated user changes.
   Before creating the PR, ensure the intended changes are committed and never commit directly on the default branch.

3. If `.github/PULL_REQUEST_TEMPLATE.md` exists, read it and follow its structure.

4. Draft the PR title in the repository's standard format. If the repository uses Conventional Commits, common patterns include:
   - `feat(core): add ...`
   - `fix(types): ...`
   - `docs: ...`
   - `refactor(types): ...`
   - `chore(deps): ...`
   - `release: v1.2.0`
   If the PR introduces a breaking change, add `!` before the colon, for example `feat(core)!: ...` or `feat!: ...`.

5. Write the PR body in concise, clear English following `Writing the PR description` below.

6. Fill `Related Links` according to the reference policy below, or omit the section when no references are needed.

7. Perform a mandatory **dry run** before pushing or creating the PR:
   - Refresh the base branch's remote-tracking ref and compute the merge-base commit with `git merge-base <base-ref> HEAD`.
   - Print the exact title, target repository, base branch, merge-base SHA, head branch and SHA, draft status (`draft` by default), and full Markdown description in the conversation.
   - If the PR is considered a breaking change, explicitly identify it as such and ask the human to confirm that assessment as part of the preview approval.
   - Wait for explicit human approval of this preview (the initial request to create a PR does not count). Do not push or create any PR during the dry run.
   - Repeat the dry run and obtain approval again if any of these fields or the breaking-change assessment change.

8. After approval, re-check the branch name (never push the default branch), push the head branch, write the approved Markdown body to a temporary file, and run `gh pr create` (`--draft` by default unless ready-for-review was explicitly requested and approved) with explicit `--repo`, `--base`, `--head`, `--title`, and `--body-file` flags.

## Writing the PR description

Write for a human reviewer scanning the PR before reading the diff. Both humans and agents can read the diff directly — explain the problem and show the observable behavior change rather than narrating the code.

- **`Motivation`**: 1–3 short sentences stating the concrete user-facing problem, compatibility constraint, or maintenance goal. Lead with the observable symptom before mentioning the high-level root cause.
- **`Changes`**: Prefer illustrating the behavior change with a minimal, self-contained example (typically <= 10 lines) showing the input and before/after output, diagnostic, or public API usage (include only the options needed to reproduce the behavior). Do not restate what is already obvious from the diff.
  - Add brief notes below the example only for high-signal context the example and diff do not show — such as breaking changes, migration notes, non-obvious trade-offs/limitations, or verification results CI does not convey (for example, benchmark numbers or conformance pass-count deltas).
  - If the change is hard to illustrate with a concrete example (such as an internal refactor, performance optimization, CI/tooling update, or docs/config change), fall back to 2–5 short bullets summarizing the high-level changes, design decisions, or impact.
- **Leave out diff clutter**:
  - Do not list file paths, internal struct/function/field names, or AST node inventories unless they are part of the public API or a non-obvious architectural boundary.
  - Do not enumerate added test files or test cases.
  - Do not list routine CI commands (`cargo fmt`, `cargo clippy`, `cargo test`).
  - Do not add extra sections (`Summary`, `Test plan`, `Validation`, etc.) unless the repository template requires them.

Example:

````markdown
## Motivation

With `isolatedModules`, re-exporting a value that is also shadowed by a local type alias was mistakenly stripped as type-only because import/export elision did not distinguish value and type bindings.

## Changes

```ts
// Input (isolatedModules: true)
export { Foo } from "./foo";
type Foo = number;
```

```js
// Before: export stripped (empty output)
// After:  export { Foo } from "./foo";
```

Conformance: `ts_elision` passes `142/150` -> `143/150`.
````

## Reference policy

- Format `Related Links` as a Markdown bullet list. For GitHub issues and PRs, prefer plain refs (`- #123` or `- Close #123` for the current repository; `- owner/repo#123` for another repository) over full URLs or code spans; other resources (such as specifications, design docs, commits, tags, or release notes) may use Markdown links or URLs when needed.
- Cite only existing, directly supporting refs from these official sources (not forks, mirrors, or unrelated repositories in the same organization):
  - SWC: repositories owned by `swc-project`.
  - Upstream and downstream: official project repositories for Rspack, Next.js, Node.js, and Deno.
  - Standards, references, and JS engines: official project repositories for Test262, Babel, ESTree, and TC39 proposals, plus official V8, JavaScriptCore, and SpiderMonkey implementation repositories.
- Apply these source restrictions across the entire PR body (`Motivation`, `Changes`, and `Related Links`).
- Repositories outside the allowed list cannot serve as evidence for a change. Any change originating from an external source must first be discussed and approved in an `swc-project` issue (with an independent reproduction or specification basis), and the PR must reference that `swc-project` issue instead. If no such issue exists yet, ask the user to open one for discussion and wait for its ref before creating the PR; never create the issue automatically.

## Constraints

- Do not modify code while following this skill.
