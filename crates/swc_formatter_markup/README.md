# swc_formatter_markup

Experimental markup formatting for HTML, Vue, Angular, Astro, Svelte and XML.
`MarkupDocumentProducer` reads events from `swc_next_markup_parser` and
describes legal line breaks and indentation in a Doc. The printer chooses
a layout using the configured width and indentation settings.

Use `swc_next_formatter::markup::format` to format a whole file with the
built-in guest formatters. Select a dialect for component files.

```rust
use swc_next_formatter::markup::{self, Dialect, FormatOptions};

let mut options = FormatOptions::default();
options.syntax.dialect = Dialect::Vue;
let output = markup::format("<template><b>{{x+y}}</b></template>", options)?;
```

HTML documents recognize YAML (`---`) and TOML (`+++`) front matter.
The built-in host formats YAML and preserves TOML. Use
`markup::format_with_dispatcher` to supply a TOML formatter.

Use `markup::format_range` for a half-open UTF-8 byte selection. Pass the
complete source so a template can use the script language declared elsewhere
in the component. A selection inside a script or style body covers its
element. A selection confined to a verbatim body such as a Svelte Pug
template or to character data in XML mixed content returns no edit.
In Vue, other component sections keep their original text even when
Prettier expands the selection to the entire file.

Layout support is partial. The formatter keeps XML mixed content, explicit
whitespace preservation regions and unsupported template expressions in
source form. It also preserves regions affected by parser recovery or deep
nesting. A dispatcher can supply embedded documents and expression fragments.

With the default HTML whitespace sensitivity, SWC keeps adjacent text together
across scripts and processing instructions. For example, `A<script></script>B`
still renders as `AB`. This intentionally differs from Prettier, which can
insert a visible space around the script.

When embedded formatting is disabled or a guest declines a script or style
body, SWC preserves the original indentation if a line continuation or
template literal could make it part of a value. Prettier 3.10.2 can insert
spaces into a continued string when reindenting the surrounding tag.

In embedded SVG, SWC honors inherited `xml:space="preserve"` until a descendant
resets it with `xml:space="default"`. For example, `<text xml:space="preserve">A  B</text>`
keeps both spaces. Prettier 3.10.2 collapses them, changing the rendered label.

In JavaScript HTML templates, SWC formats static attribute values such as
`style="color:red"` and `class="a   b"`. An interpolation in one attribute
keeps that value out of CSS parsing and class whitespace normalization.
Prettier 3.10.2 [skips these operations for embedded HTML](https://github.com/prettier/prettier/pull/7556#discussion_r376439367)
even when the value is static.

Run the [Prettier comparisons](../../tasks/testsuite/README.md#formatter-conformance)
for HTML, Vue and Angular and the pinned Astro and Svelte plugins. Reports
list intentional differences separately and check that a second pass leaves
the output unchanged. XML fixtures are maintained outside this repository.

```sh
cargo run --locked -p testsuite --bin formatter --profile conformance -- --markup
```
