# JavaScript and TypeScript formatter

This guide covers JS, JSX, TS, and TSX. Read the [formatter design] for
the shared pipeline and the [formatter invariants] for the rules that
apply across languages.

## Design

### Parser and AST requirements

The [source and AST entry points] share document construction.

- `format` parses a program with `CommentMode::Flat` and
  `preserve_parens: true`. Parse errors stop formatting.
- `format_ast` requires a program root, the original source, the complete
  flat comment list, and preserved parentheses. The caller supplies these
  details. Expression and statement fragment roots lack the required
  program context.

Parser settings select the language and source type. [Format options]
separate syntax choices from the session's print settings. See Rustdoc
for the native and Prettier presets and [format errors].

### Grammar contexts

The parent passes the actual AST child and its role to the formatting
rule. Precedence, operand role, and statement position determine
[expression parentheses]. Type syntax has its own rules.

The [statement boundary] uses the first token an expression will emit,
including any opening parenthesis, to place a protective semicolon.
Lists control separators and closing delimiters. The printer chooses
among legal breaks in the resulting Doc.

The [JSX formatter] uses the resolved line ending to preserve attribute
values. If converting a literal newline would change the value, it
encodes that character as an entity.

### Comment lookup and emission

Use the full comment list to determine [ownership](#comment-ownership).
The [comment cursor] tracks which comments remain to be printed. A parent
can inspect the next separator before its child has emitted all its
comments. Claim each comment once, in source order.

[Directive lookup] derives [ignore targets](#ignore-targets) from the
owners already determined at the enclosing syntax boundary. The cursor
and output placement cannot change those targets. Preserving a gap or
a pair of parentheses leaves the child's choice of raw or formatted
content intact.

### Embedded templates

JS sends the literal segments of a template (quasis) to a guest such as
CSS, HTML, or GraphQL. The guest supplies the delimiters and interpolation
slots. JS fills each slot with its own `${…}` Doc.

The [native dispatcher] selects guests within the session. The
[Prettier plugin] can defer guest selection to the host. Both paths
follow the [template literal rules](#template-literals).

## Invariants

Preserve evaluation order, statement and optional-chain boundaries, and
type semantics.

### Statement boundaries and ASI

Use ECMAScript source lines for automatic semicolon insertion (ASI).
[Visual lines] govern layout. Check the actual syntax tree. In
`return /* comment */` followed by a newline and `value`, the return
statement has no argument. Joining the lines would change the program.

At either edge of an ignored statement or field, the surrounding
statement list or class applies the usual ASI rules and the
`semicolons` option (Prettier's `semi`). It may add, remove, or move a
leading guard or trailing terminator it owns, subject to the
[comment ownership rules](#statement-lists).

For example, when `prettier-ignore` targets the declaration
`const f = () => { a(); b() };`, the semicolon after `a()` belongs to
the [protected content]. The statement list controls the semicolon
after `}`.

Place a leading guard on the expression's line, before any inline PURE
or JSDoc annotation bound to that expression. If the annotation starts
on an earlier line, put any required separator on the preceding statement
so the annotation stays with the expression.

### Directive prologues

Keep directives such as `"use strict"` in effect without turning ordinary
strings into directives. Preserve scope, statements that end the prologue,
and quotes or escapes that affect activation.

### Comment ownership

Apply the shared [ownership model]. Honor language bindings such as
[JSDoc](#jsdoc) first. Then consider the syntactic slot, the enclosing
container, and the comment's input placement.

#### Syntactic slots

An assignment's right-hand side, an arrow function's body, a controlled
statement, and the type after an annotation colon each occupy a single
slot. The slot owns the comments introducing its child. A block comment
may share a line with the child or precede it on a separate line. All
three comments below belong to their respective initializers.

<!-- prettier-ignore -->
```js
const a = /* comment */
  value;
const b = /* comment */ value;
const c =
  /* comment */ value;
```

Between independent [list items](#list-items), a line break can determine
which item owns the comment.

#### Containers

Files, blocks, arrays, argument lists, and parameter lists are containers.
In `f((x))`, the outer parentheses delimit the argument list. The inner
pair groups one expression and introduces no new owner.

An empty container owns its **dangling** comments. Both arrays below
can expand or collapse. A line comment requires a break before the
closing delimiter. In `[/* comment */,]`, the [hole](#array-holes)
counts as an item and owns the comment.

<!-- prettier-ignore -->
```js
const a = [/* comment */];
const b = [
  /* comment */
];
```

In the first two calls, `a` owns the comment in either placement.
In the third, the blank line makes the comment **detached**. The
argument list owns it. Keep the separating blank line.

<!-- prettier-ignore -->
```js
f( // comment
  a, b
);
f(
  // comment
  a, b
);
f(
  // comment

  a, b
);
```

In `f( // comment`, the callee `f` lies outside the argument list. The
first argument is the only candidate when no blank line intervenes.
In `f(a, // comment`, the preceding argument `a` is also a candidate.
The comment ends its line, so it belongs to `a`.

#### Function types

[Structural consistency] applies to function types too. Suppose
`// cache key` immediately follows `(` in both types. Prettier puts the comment
above `key` in the first type and beside `(` in the second. The type
parameter `<T>` is outside the parameter list. In both cases, `key` is the
only adjacent parameter, so we print the comment above it.

<!-- prettier-ignore -->
```ts
type Lookup = (
  // cache key
  key: string,
) => string;

type GenericLookup = <T>(
  // cache key
  key: string,
) => T;
```

#### Statement lists

A semicolon never owns a comment. Skip standalone empty statements when
finding the preceding and following statements. In `/** Run. */; g()`,
`g()` is the only candidate. The empty body in `if (x) ;` occupies a
required [slot](#syntactic-slots) and must stay there.

When both statements can own a comment, use the original semicolons and
line breaks to determine input placement. This choice is independent of
the `semicolons` option. Treat adjacent comments separated only by
horizontal whitespace as a group unless a syntax binding splits them.

- A comment starting a line leads the next statement, even if a
  semicolon separates the comment from that statement.
- A comment ending a line after code trails the preceding statement.
  A semicolon counts as code even when it starts the line.
- Inline block comments lead the next statement. If a semicolon comes
  between them and that statement, they trail the preceding one.

In both examples, `A` belongs to `f()` and `B` belongs to `g()`.

<!-- prettier-ignore -->
```js
f()
; // A
/* B */
;g()

f(); /* A */; /* B */ g();
```

Keep comments in source order. When a leading comment precedes a
trailing one, keep enough punctuation and line breaks to preserve both
owners on the next pass.

#### Ignore targets

Apply the [shared target rules] to the owner. When a statement owns a
directive, it is also the target. In the examples below, the first
comment belongs to `f( 1 )` and the second to `g( 2 )`. Replacing
`prettier-ignore` with `note` in either comment leaves its owner
unchanged and removes the protection.

<!-- prettier-ignore -->
```js
f( 1 ); // prettier-ignore
g( 2 );

f( 1 ); /* prettier-ignore */ g( 2 );
```

In `const x = /* prettier-ignore */ f( 1 );`, the initializer slot owns
the comment. The target is the call `f( 1 )`. The declaration still
controls the spacing around `=`.

Some constructs select a target through the surrounding syntax.

- **Files and blocks.** A blank line can detach an opening directive
  from the first statement. The container owns the comment and keeps
  the blank line. The directive targets the first nonempty statement
  in that list. An empty list supplies no target.
- **JSX.** In `{/* prettier-ignore */}<Item />`, the empty expression
  owns the comment. The directive targets the following element.
  Skip intervening JSX whitespace only if it renders no text.
- **TypeScript unions.** An own-line directive introducing a union
  protects the first member. Between members, an own-line directive
  before the next `|` protects the member that follows it.
- **TypeScript mapped types.** An own-line directive between the opening
  `{` and the key's `[` protects the entire mapped type.

#### Punctuation

Look past a separator comma, statement terminator, or case colon when
finding the owner of a trailing comment. In `b, /* comment */`,
`b; /* comment */`, and `case b: /* comment */`, the comment belongs
to `b` when it ends the line.

A leading ASI guard follows the same rule. Here the comment belongs to
the statement starting with `[`.

<!-- prettier-ignore -->
```js
work()
/* comment */
;[a, b].forEach(f)
```

- **Statement terminators and leading ASI guards.** After resolving
  [statement ownership](#statement-lists), move these across comments
  only if the grammar, owners, and directive targets stay intact.
- **Optional trailing commas.** Ignore them when determining placement
  and ownership. They may cross a comment where syntax permits.
- **Line boundaries.** A separator comma or case colon may cross a comment
  to end the preceding item. A member access dot may do so to start the
  next member. Keep punctuation already in place while the break remains.
- **Infix operators.** In a binary expression or intersection type, a
  run of comments starting on a new visual line before the operator can
  introduce the right operand. The operator may end the preceding line
  if no comment has a syntax binding. A run starting on the left operand's
  line stays on the left.
- **Grouping parentheses.** The enclosed expression owns comments that
  introduce or trail it. An opening comment may follow `(` or start the
  next line. Keep it inside a retained pair. When adding or removing
  parentheses, keep each comment on the same side of the expression.

#### List items

The second argument, `b`, owns the comment in all three calls. The
input placements are leading, inline, and trailing, respectively.

<!-- prettier-ignore -->
```js
foo(
  a,
  /* comment */
  b,
  c
);

foo(a, b /* comment */, c);

foo(
  a,
  b, /* comment */
  c
);
```

The second call may wrap into the third layout. Its output placement
then becomes trailing, and reparsing still gives the comment to `b`.
Flattening to `foo(a, b, /* comment */ c)` could attach it to `c`.

#### Array holes

Array expressions and destructuring patterns share the same [slot order].
Preserve hole counts, element indices, and each comment's slot. The comma
ending a hole represents that slot. In the same three placements, the
comment belongs to the second of three holes.

<!-- prettier-ignore -->
```js
[
  ,
  /* comment */
  ,
  ,
];

[, /* comment */, ,];

[
  ,
  , /* comment */
  ,
];
```

In `[a, /* comment */, c]`, the hole owns the comment. Moving it to
`[a /* comment */,, c]` changes the owner to `a` without moving the hole.

### JSDoc

Preserve the declaration or expression JSDoc describes. Changing this
binding can silently change the types consumers see.

Apply the same [slot rules](#syntactic-slots) to JSDoc. A line break
may change around a comment that stays bound to the same expression.

Keep the parentheses and assertion scope in `/** @type {T} */ (value)`
and the equivalent `@satisfies` form.

### Template literals

Only an embedded formatter may rewrite the literal segments of a tagged
template. Preserve the raw text when embedding is disabled, the language
is unknown, or the formatter declines the request.

Keep each `${…}` interpolation exactly once, in source order, with its
delimiters. The enclosing JS or TS grammar governs the expression.

### JSX and TSX whitespace

Follow the pinned Prettier version for JSX child whitespace. Collapsible
whitespace and adjacent single-space expressions such as `{" "}{" "}`
may become one separator. Preserve the value of explicit multi-space
strings such as `{"  "}`.

[formatter design]: Formatter.md
[formatter invariants]: FormatterInvariants.md
[source and AST entry points]: ../../crates/swc_formatter/src/js.rs
[Format options]: ../../crates/swc_formatter_js/src/options.rs
[format errors]: ../../crates/swc_formatter_js/src/lib.rs
[expression parentheses]: ../../crates/swc_formatter_js/src/formatter/expressions/parentheses.rs
[statement boundary]: ../../crates/swc_formatter_js/src/formatter/statements/boundary.rs
[JSX formatter]: ../../crates/swc_formatter_js/src/formatter/jsx.rs
[comment cursor]: ../../crates/swc_formatter_js/src/formatter/comments/cursor.rs
[Directive lookup]: ../../crates/swc_formatter_js/src/formatter/suppression.rs
[protected content]: FormatterInvariants.md#protected-content
[shared target rules]: FormatterInvariants.md#prettier-ignore
[native dispatcher]: Formatter.md#embedded-languages
[Prettier plugin]: PrettierPlugin.md#embedded-languages
[Visual lines]: FormatterInvariants.md#source-and-visual-lines
[ownership model]: FormatterInvariants.md#comment-ownership
[structural consistency]: FormatterInvariants.md#structural-consistency
[slot order]: ../../crates/swc_formatter_js/src/formatter/array_slots.rs
