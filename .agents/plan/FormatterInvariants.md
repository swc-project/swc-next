# Formatter invariants

These rules apply across languages, including cases the formatter does
not yet handle. The [formatter design] explains how the layers interact.
Language guides such as [JavaScript and TypeScript] define how the rules
apply to specific syntax.

## Compatibility policy

Match the pinned Prettier version's output with equivalent options.
Internal document structures may differ. A mismatch alone does not
establish a bug.

The invariants below take priority. Never reproduce a known Prettier bug
just to match its output. Apply the
[divergence criteria](#intentional-differences) when results differ.

## Output guarantees

### Meaning

Preserve the meaning of the input under the selected language and dialect.
What matters depends on the consumer. For example, a line break can change
a statement boundary in JavaScript or introduce visible space in HTML.

### Idempotence

With the same options, one pass must reach a byte-for-byte fixed point,
including line endings and the final newline.

```text
format(format(source)) == format(source)
```

Do not rely on extra passes or output postprocessing.

### Parity

- **Source and AST.** Where both entry points exist, they must agree
  when the language's [input requirements] hold.
- **Native and plugin.** Given equivalent input, options, and host policy,
  outputs must agree except for verified, narrowly scoped differences in
  Unicode display width. Check idempotence and consumer behavior with each
  printer independently.

## Comment ownership

The **owner** is the part of the syntax a comment belongs to. Use one
ownership model for all comments, including `prettier-ignore`. Line and
block comments follow the same rules.

**Input placement** describes where the comment occurs in the original
source. It helps identify the owner. **Output placement** describes
where the comment appears in the formatted text.

- **Always preserve the owner.** Reparsing must identify the same owner.
  Keep comments in order and inside their original container. If Prettier
  changes the binding, keep the original owner and [register the difference].
- **Preserve input placement by default.** A different output placement
  is legal only if the same rules applied to the output recover the
  original owner and any [directive target](#prettier-ignore). When
  Prettier changes only placement, weigh semantics, consistency, and
  implementation cost. Apply the decision to [equivalent syntax].

### Finding the owner

Find the gap containing the comment in the original source. Identify
the smallest syntactic construct that defines both sides of that gap.
Only neighbors at that level are candidates. A delimiter marks a
boundary. A separator can help choose between two items even when the
separator itself cannot own a comment.

1. Honor any binding required by the language. If the grammar assigns
   the comment to a single **slot** (a child position), that slot owns it.
2. In a **container** (a sequence of items), a blank line detaches an
   opening comment group from the first item. The container owns that
   group. Otherwise, consider the adjacent items. If both are candidates,
   use [input placement](#placement) and the enclosing syntax to choose
   between them.
3. A sole candidate owns the comment. If neither neighbor can own it,
   the container does.

An empty container owns its **dangling** comments. Keep the blank line
between **detached** comments and the first item of a nonempty container.

### Placement

Read input placement from the complete source. For a multiline comment,
check for code before it on the first line and after it on the last.
Use these defaults when both sides of a gap can own the comment.

| Input placement | Position in the source         | Default owner                      |
| --------------- | ------------------------------ | ---------------------------------- |
| Leading         | Starts a line                  | Following item or token            |
| Trailing        | Follows code and ends the line | Preceding item or token            |
| Inline          | Code on both sides             | Determined by the enclosing syntax |

A leading block comment may occupy its own line. The enclosing syntax
controls spacing and line breaks around inline comments. For example,
an inline comment on a [list item] can become trailing when the list
wraps. Every layout in the Doc must keep it with that item.

Keep comments on their original side of each retained token by default.
Each language defines which punctuation can move without changing the
owner. See [JavaScript comment ownership] for examples of slots, containers,
and punctuation.

### `prettier-ignore`

The **target** is the syntax a directive protects. Derive it from the
comment's resolved owner and that owner's role in the original syntax.
Never repeat the choice between neighboring items when resolving a
target.

- For an ordinary item, the item itself is the target.
- For a slot, the target is the child occupying that slot.
- For a detached or dangling comment, the language defines which syntax
  the directive can select. Ownership by a container alone never
  protects the whole container.

Language rules may change which syntax an owner selects for protection.
They must leave ownership intact. See [JavaScript ignore targets]. If
there is no eligible target, treat the directive as an ordinary comment.
It suppresses nothing.

Preserve the target of **each** effective directive. Checking only the
set of protected items would miss two directives swapping targets.
Keep the line breaks and punctuation needed to recover each target in
the original comment order on the next pass.

#### Protected content

The **protected content** is the source interval the target owns.
Determine both ends from the grammar. The enclosing syntax controls its
own separators and delimiters even when the parser includes them in the
target's span. See [JavaScript boundary semicolons].

Copy that interval verbatim, including nested syntax, whitespace, comments,
and punctuation. Comments inside the interval are already printed by the
copy. Comments outside it follow the usual placement rules.

## Architecture constraints

### File pragmas

In every language, the caller checks file pragmas on the complete file
before selecting a range or dispatching embedded code. Native formatters
treat `@format`, `@prettier`, `@noformat`, and `@noprettier` as ordinary
comments. They never insert markers or use them to skip formatting.

### Document construction

- **Source.** Resolve owners, directive targets, and protected content
  from the complete original source. Moving a cursor, emitting a child,
  or measuring a layout must never change those decisions.
- **Syntax.** Language formatters decide which layouts are legal. Keep
  language policy out of the shared document model and validation rule
  tables out of production code.
- **Width independence.** The same input and syntax options must produce
  the same document (Doc) for every print width and indentation setting.
  Encode layout alternatives and indentation scopes in the Doc. Only the
  printer may measure fit and turn indentation levels into spaces or tabs.
  Preserve literal whitespace when the language gives it meaning.
  Syntax options can change the Doc. For example, check width independence
  separately for each Markdown `proseWrap` mode.
- **Lifetime.** All text referenced by a Doc must remain valid through
  printing. Formatting an existing AST must leave no formatter allocations
  in the caller's AST.

Preserve the shared Doc instruction and encoding contracts. Guard
recursive calls against excessive nesting.

## Printing semantics

### Source and visual lines

**Source lines** follow the language grammar. Terminate line comments
before following code.

**Visual lines** break only at CR, LF, or CRLF. U+2028 and U+2029 do not
reset columns, split comment text, count as visual breaks, or trigger
group expansion on their own. These rules leave the parser, AST, and Doc
encoding unchanged.

### Display width

The native printer sums the non-CJK string widths of individual text
instructions using `unicode-width`. Splitting a Unicode sequence across
instructions can change its measured width. Line breaks may differ from
Prettier. A language's string length rules are independent of display width.

## Intentional differences

This document defines the criteria. Register individual cases in the
Rust conformance suite's [`KNOWN_DIVERGENCES`][registry].

### Structural consistency

Use the same layout for the same syntactic relationship. A difference
elsewhere in the code may affect how much fits on a line, but it should
not change which item a comment accompanies. When Prettier treats
equivalent cases differently, prefer one consistent rule.

See [the function type example] for a case where adding a type parameter
should leave the layout of a parameter comment unchanged.

### Registering a difference

1. **Verify.** Retain raw comparisons. Check nearby cases, source and AST
   parity where supported, and first and second passes separately. Test
   semantic effects with actual consumers. Reparsing and AST checks alone
   cannot establish runtime or consumer equivalence.
2. **Scope.** Register only valid, stable output. Give a specific reason,
   identify the exact fixture and options, and ensure regression coverage.
   Keep unresolved failures visible. Preserve compatible, stable layouts
   when fixing another case's idempotence.
3. **Recheck.** Revisit the decision when inputs, options, outputs, or the
   reference version change.

[formatter design]: Formatter.md
[JavaScript and TypeScript]: FormatterJavaScript.md
[input requirements]: Formatter.md#source-and-ast
[register the difference]: #registering-a-difference
[equivalent syntax]: #structural-consistency
[JavaScript comment ownership]: FormatterJavaScript.md#comment-ownership
[list item]: FormatterJavaScript.md#list-items
[JavaScript ignore targets]: FormatterJavaScript.md#ignore-targets
[JavaScript boundary semicolons]: FormatterJavaScript.md#statement-boundaries-and-asi
[the function type example]: FormatterJavaScript.md#function-types
[registry]: ../../tasks/testsuite/src/formatter/divergences.rs
