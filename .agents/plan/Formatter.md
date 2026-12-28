# Formatter design

Document construction is decoupled from printing. A language formatter
describes legal line breaks, indentation scopes, and layout alternatives
in a document (Doc). The printer uses the line width and indentation
settings to choose a layout and produce text.

- [Formatter invariants] define the contract across languages.
- The [JavaScript and TypeScript] guide covers JS, JSX, TS, and TSX.
- The [Prettier plugin] guide covers the JavaScript host and binary transport.
- The [formatter README] lists supported languages and public entry points.

## Architecture

| Component                    | Responsibility                                                          |
| ---------------------------- | ----------------------------------------------------------------------- |
| [`swc_formatter`][api]       | Connect public entry points, language options, and built-in formatters. |
| Language formatters          | Interpret syntax and source boundaries to build Docs.                   |
| [`swc_formatter_host`][host] | Share session storage, print settings, and embedded services.           |
| [`swc_formatter_core`][core] | Define the Doc protocol and render it independently of language syntax. |

A `FormatSession` lets producers compose Docs before printing. Each
producer owns its parser, syntax options, and errors.

## Entry points

### Source and AST

A source entry point parses the input in the selected dialect. A producer
may consume parser events directly or work from a syntax tree. Where an
AST entry point exists, it shares document construction with the source
entry point. The caller must supply the source information and parse
settings that the language requires.

For example, [JavaScript] needs a program with comments and parentheses.
[Markdown] needs a document parsed in the matching Markdown or MDX dialect.

### Range formatting

The caller supplies the complete source and a half-open range of UTF-8
byte offsets. The language formatter expands the selection to complete
syntax, such as statements with their comments or top-level Markdown blocks.

A [range Doc] carries the replacement span and its line context. The prefix
determines the starting column. Subsequent lines inherit the original
indentation. Unchanged text needs no edit.

## Syntax formatting

### Grammar contexts

A parent passes the child's syntactic role to the rule that formats it.
The parent controls the operators, delimiters, separators, groups, and
indentation it introduces. It encodes required token separation and legal
breaks in the Doc. The printer needs no knowledge of the grammar.

### Comments and verbatim text

The language resolves [comment ownership] once from the original syntax
and input placement. For `prettier-ignore`, it derives the [ignore target]
from that owner, then determines the extent of the [protected content].
Layout uses these decisions when choosing output placement.

[GraphQL] reads comments in gaps between tokens. [Markup] handles comment
nodes alongside other children. [JavaScript] keeps a flat comment list and
uses a separate [cursor] for emission.

For `prettier-ignore`, copy the protected content verbatim.
The surrounding syntax still controls its own punctuation. A parent can
also preserve a gap or delimiter while formatting the child.

## Document model

### Storage and lifetimes

Source slices and AST handles borrow their backing storage. Generated text
lives in the session arena. Reuse source slices and previous lookups to
avoid overlapping scans and unnecessary allocations on hot paths.

The writer builds a flat instruction buffer. Immediate printing borrows
that buffer. Retaining a Doc freezes its instructions in the arena so they
can outlive the writer. Construction and printing use separate mutable state.

### Instructions and scopes

Groups and indentation use paired instructions. A fragment captures a
complete scope. Grouped and ungrouped views share its instructions and
retain the layout owner, named groups, required breaks, and line suffixes.
Each `Fill` entry uses relative bounds so it can be replayed from a
different position in the buffer.

### Layout candidates

The producer builds alternatives in one syntax pass. Candidates share
formatted children through immutable fragments. The printer can try each
layout without reparsing or walking the syntax tree again. See
[document construction] for the width constraint.

## Printing

The native printer applies width, indentation, and line endings. A fit
probe measures a candidate together with the remaining Doc. It may
disregard a break preferred by the source during measurement and honor
it during rendering. Required breaks still apply.

Probes use scratch state. Only the selected layout changes output,
indentation, or pending line suffixes. See [printing semantics] for
line and column rules.

## Embedded languages

The parent identifies an embedded region. The [dispatcher] selects a
guest formatter. A child context shares session storage and tracks
nesting depth. Applications can supply a dispatcher or use the
[built-in formatters].

- **Text.** The guest returns the body Doc. The parent supplies the
  surrounding syntax, such as Markdown fences or HTML tags.
- **Template.** The parent supplies literal segments. The guest returns
  a Doc with delimiters and one slot per interpolation, in source order.
  The parent fills the slots with expression Docs.

Importing a child Doc remaps named groups into the parent's scope.
An empty guest Doc is a successful result. `Fallback` selects the parent's
ordinary layout for that site. Execution errors propagate to the caller.
See [JavaScript templates] for an example.

## Verification

- **Fixtures** exercise syntax, options, and widths. Check reparsing,
  both formatting passes, and source and AST agreement where supported.
  Use structural or behavioral checks for sensitive cases. For comments,
  compare owners in source order and check each directive's target and
  protected content. Text can stabilize even when a directive changes
  targets. Core tests exercise Doc layout independently of syntax.
- **[Conformance]** reports mismatches, unsupported syntax, parse errors,
  panics, and idempotence failures separately. Whole files use stable
  Prettier output as the reference. Migration measures how often SWC
  changes or rejects that output, including intentional differences.
  Review reports and snapshots with the implementation.
- **[File pragmas]** require plugin checks for selection and insertion.
  Compare printers after the host applies the same file policy. Exclude
  host-only cases from native pass rates and explain why.
- **Performance** comparisons use equivalent inputs, options, and builds.
  Where possible, reuse parsed trees to isolate formatting. Include parsing
  in end-to-end measurements. Report instruction counts and elapsed time
  separately.

For a mismatch, try the same input and options with the latest Prettier
release and Prettier's `main`. Apply the [divergence criteria] and consider
an upstream report if Prettier also exhibits the issue.

[Formatter invariants]: FormatterInvariants.md
[JavaScript and TypeScript]: FormatterJavaScript.md
[Prettier plugin]: PrettierPlugin.md
[formatter README]: ../../crates/swc_formatter/README.md
[api]: ../../crates/swc_formatter/src/lib.rs
[host]: ../../crates/swc_formatter_host/src/lib.rs
[core]: ../../crates/swc_formatter_core/src/document.rs
[JavaScript]: FormatterJavaScript.md#parser-and-ast-requirements
[Markdown]: ../../crates/swc_formatter/src/markdown.rs
[range Doc]: ../../crates/swc_formatter_host/src/range.rs
[comment ownership]: FormatterInvariants.md#comment-ownership
[ignore target]: FormatterInvariants.md#prettier-ignore
[protected content]: FormatterInvariants.md#protected-content
[GraphQL]: ../../crates/swc_formatter_graphql/src/syntax.rs
[Markup]: ../../crates/swc_formatter_markup/src/children/content.rs
[cursor]: FormatterJavaScript.md#comment-lookup-and-emission
[document construction]: FormatterInvariants.md#document-construction
[printing semantics]: FormatterInvariants.md#printing-semantics
[dispatcher]: ../../crates/swc_formatter_host/src/embedded.rs
[built-in formatters]: ../../crates/swc_formatter/src/builtins.rs
[JavaScript templates]: FormatterJavaScript.md#embedded-templates
[Conformance]: ../../tasks/testsuite/README.md#formatter-conformance
[File pragmas]: FormatterInvariants.md#file-pragmas
[divergence criteria]: FormatterInvariants.md#intentional-differences
