use super::events::{Node, Parsed, parse, parse_with_options};
use super::*;
use md::{
    BlockMath, Extensions, InlineExtension, InlineKind, InlineMath, Limits, LinkTarget,
    ReferenceKind, SyntaxKind, SyntaxPart, SyntaxRole,
};

fn formatter_options() -> ParseOptions {
    crate::SyntaxOptions::default().parse_options()
}

fn with_extensions(extensions: Extensions) -> ParseOptions {
    ParseOptions {
        syntax: Syntax {
            extensions,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn math_options() -> ParseOptions {
    let mut options = formatter_options();
    options.syntax.extensions.inline_math = InlineMath::SingleOrMore;
    options.syntax.extensions.block_math = BlockMath::Paired;
    options
}

fn parse_math(source: &str) -> Parsed<'_> {
    parse_with_options(source, math_options())
}

fn fence(block: &Block) -> &Fence {
    let BlockKind::Fence(value) = &block.kind else {
        panic!("expected fence")
    };
    &value.syntax
}

fn paragraph<'a>(doc: &'a Document<'_>, block: &Block) -> &'a [Inline] {
    let BlockKind::Paragraph(nodes) = &block.kind else {
        panic!("expected paragraph")
    };
    doc.inlines(*nodes)
}

impl Node<'_> {
    fn children(self) -> Vec<Self> {
        let mut children = Vec::new();
        self.for_each_child(|node| children.push(node));
        children
    }

    fn descendants(self) -> impl Iterator<Item = Self> {
        let mut nodes = Vec::new();
        self.walk(&mut |node| nodes.push(node));
        nodes.into_iter()
    }
}

#[cfg(target_pointer_width = "64")]
#[test]
fn node_layout() {
    assert_eq!(size_of::<Block>(), 64);
    assert_eq!(size_of::<Inline>(), 24);
}

#[test]
fn source_lines() {
    let mut document = parse("one\ntwo\n\nthree");
    document.blocks[0].lines[1].lazy = true;
    assert!(!document.lines[1].lazy);
    assert_eq!(document.blocks[0].lines.len(), 2);

    let doc = parse("\u{feff}λ\r\n> one\r> two\n");
    assert_eq!(doc.text(doc.lines[0].raw), "\u{feff}λ");
    assert_eq!(doc.text(doc.blocks[0].span()), "λ");
    assert_eq!(doc.text(3..5), "λ");
    assert_eq!(doc.text(doc.lines[0].ending()), "\r\n");
    assert_eq!(doc.text(doc.lines[1].ending()), "\r");
    let fragment = doc.blocks[0].fragments(6..7).next().unwrap();
    assert_eq!(doc.text(fragment.ending()), "\n");

    let BlockKind::BlockQuote(children) = &doc.blocks[1].kind else {
        panic!()
    };
    assert_eq!(
        children[0].logical_text(doc.source, children[0].span()),
        "one\ntwo"
    );

    let source = format!("> [start\r\n{}> end](/guide)", "> *α*\r\n".repeat(300));
    let doc = parse(&source);
    let tree = doc.syntax();
    let link = tree
        .descendants()
        .find(|node| matches!(node.kind, SyntaxKind::Link { .. }))
        .unwrap();
    let emphasis: Vec<_> = link
        .descendants()
        .filter(|node| node.kind == SyntaxKind::Emphasis)
        .map(|node| node.span)
        .collect();
    let expected: Vec<_> = source
        .match_indices("*α*")
        .map(|(start, text)| Span::from(start as u32..(start + text.len()) as u32))
        .collect();
    assert_eq!(emphasis, expected);
}

#[test]
fn containers_and_fences() {
    fn offset(source: &str, needle: char) -> Option<u32> {
        source.find(needle).map(|n| n as u32)
    }

    let doc = parse("> - [x] task\r\n>   ~~~ts linenums\r\n>   const π = 1;\r\n>   ~~~~\n");
    let BlockKind::BlockQuote(quote) = &doc.blocks[0].kind else {
        panic!()
    };
    let BlockKind::List(list) = &quote[0].kind else {
        panic!()
    };
    let item = &list.items[0];
    assert!(item.task.unwrap().checked);
    assert_eq!(doc.text(item.marker), "-");
    let fenced = fence(&item.blocks[1]);
    assert_eq!(doc.text(fenced.lang.unwrap()), "ts");
    assert_eq!(doc.text(fenced.meta.unwrap()), "linenums");
    assert_eq!(doc.text(fenced.closing.unwrap()), "~~~~");
    assert_eq!(fenced.code.value(doc.source), "const π = 1;");
    assert_eq!(
        fenced.code.mapped(doc.source).source_offset(6),
        offset(doc.source, 'π')
    );
    assert_eq!(fenced.code.mapped(doc.source).source_offset(7), None);

    let doc = parse("> \t~~~\r\n>\t\tλ\r\n");
    let BlockKind::BlockQuote(quote) = &doc.blocks[0].kind else {
        panic!()
    };
    let fenced = fence(&quote[0]);
    assert_eq!(fenced.closing, None);
    assert_eq!(fenced.code.value(doc.source), "\tλ");

    let doc = parse("  ~~~\r\n\tλ\n  ~~~");
    let fenced = fence(&doc.blocks[0]);
    assert_eq!(fenced.code.value(doc.source), "  λ");
    assert_eq!(
        fenced.code.mapped(doc.source).source_offset(0),
        offset(doc.source, '\t')
    );
    assert_eq!(
        fenced.code.mapped(doc.source).source_offset(2),
        offset(doc.source, 'λ')
    );

    let doc = parse("- ~~~\r\n  body\r\n\r\n\r\n- next");
    let BlockKind::List(list) = &doc.blocks[0].kind else {
        panic!("expected a list");
    };
    let code = fence(&list.items[0].blocks[0]).code.mapped(doc.source);
    assert_eq!(code.value, "body\n\n");
    assert_eq!(
        code.source_offset(code.value.len()),
        Some(list.items[0].span.end)
    );

    let doc = parse("[^n]: - ~~~\n      body\n\n");
    let tree = doc.syntax();
    let code = tree
        .descendants()
        .find(|node| node.kind == SyntaxKind::Code { fenced: true })
        .unwrap();
    assert_eq!(code.lines().len(), 2);
}

#[test]
fn list_markers() {
    fn start(source: &str) -> Option<u32> {
        let doc = parse(source);
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        list.start()
    }

    assert_eq!(start("- item"), None);
    assert_eq!(start("0. item"), Some(0));
    assert_eq!(start("999999999) item"), Some(999_999_999));
}

#[test]
fn task_lists() {
    fn items<'a>(doc: &'a Document<'_>) -> &'a [ListItem] {
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        &list.items
    }

    let doc = parse("-\n  [ ] Install.\n-\n  [x] Configure.");
    let [unchecked, checked] = items(&doc) else {
        panic!()
    };
    let task = unchecked.task.unwrap();
    assert!(!task.checked);
    assert_eq!(doc.text(task.marker), "[ ]");
    let task = checked.task.unwrap();
    assert!(task.checked);
    assert_eq!(doc.text(task.marker), "[x]");
    assert!(matches!(checked.blocks[0].kind, BlockKind::Blank));
    assert_eq!(doc.text(checked.blocks[1].span()), "Configure.");

    let doc = parse("- Read the guide.\n\n  [x] Configure.");
    assert!(items(&doc)[0].task.is_none());

    let doc = parse("-");
    assert!(items(&doc)[0].task.is_none());
}

#[test]
fn container_lines() {
    fn body(source: &str, kind: SyntaxKind) -> Vec<(&str, bool, u8)> {
        let document = parse_with_options(
            source,
            with_extensions(Extensions {
                alerts: true,
                task_lists: true,
                ..Default::default()
            }),
        );
        let syntax = document.syntax();
        let node = syntax.descendants().find(|node| node.kind == kind).unwrap();
        node.projected
            .as_ref()
            .unwrap()
            .iter()
            .map(|line| {
                (
                    span_text(source, line.content),
                    line.lazy,
                    line.virtual_spaces,
                )
            })
            .collect()
    }

    let lines = body("> - a\n> b\n>\n> c", SyntaxKind::Quote);
    assert_eq!(
        lines,
        [
            ("- a", false, 0),
            ("b", false, 0),
            ("", false, 0),
            ("c", false, 0)
        ]
    );

    let lines = body("> - a\n> b", SyntaxKind::ListItem);
    assert_eq!(lines, [("a", false, 0), ("b", true, 0)]);

    let lines = body("> a\r\nb", SyntaxKind::Quote);
    assert_eq!(lines, [("a", false, 0), ("b", true, 0)]);

    let doc = parse("> a\n   > b\n    > c");
    let quote = doc.syntax().children()[0];
    let markers: Vec<_> = quote.parts.iter().map(|part| part.span).collect();
    assert_eq!(markers, [Span::from(0..1), Span::from(7..8)]);

    let lines = body("- [x]\n  task\n  ~~~\n\tbody\n  ~~~", SyntaxKind::ListItem);
    assert_eq!(
        lines,
        [
            ("[x]", false, 0),
            ("task", false, 0),
            ("~~~", false, 0),
            ("body", false, 2),
            ("~~~", false, 0)
        ]
    );

    let lines = body("> [!NOTE]\n> text", SyntaxKind::Alert);
    assert_eq!(lines, [("[!NOTE]", false, 0), ("text", false, 0)]);
}

#[test]
fn references() {
    fn emphasis(source: &str) -> &str {
        let doc = parse(source);
        assert!(
            !doc.syntax()
                .descendants()
                .any(|node| matches!(node.kind, SyntaxKind::Link { .. }))
        );
        let node = paragraph(&doc, &doc.blocks[0])
            .iter()
            .find(|node| matches!(node.kind, InlineKind::Emphasis(_) | InlineKind::Strong(_)))
            .unwrap();
        span_text(source, node.span)
    }

    assert_eq!(emphasis("*x [a *b] c*"), "*b] c*");

    assert_eq!(emphasis("*foo [2*3*4]"), "*foo [2*");

    assert_eq!(emphasis("*[_*<x_]"), "*[_*");

    assert_eq!(emphasis("![a **b][] c**"), "**b][] c**");

    assert_eq!(emphasis("[a _b][ref] c_"), "_b][ref] c_");

    assert_eq!(emphasis("See [a][*b] c*"), "*b] c*");

    assert_eq!(emphasis("See *a [b][c*]"), "*a [b][c*");

    let doc = parse("Email [team][<support@example.org>].");
    let syntax = doc.syntax();
    let mail = syntax
        .descendants()
        .find(|node| node.kind == SyntaxKind::Autolink)
        .unwrap();
    assert_eq!(doc.text(mail.span), "<support@example.org>");

    let doc = parse("[a *b] c **d**");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert_eq!(doc.text(nodes[0].span), "[a *b] c ");
    assert!(matches!(nodes[1].kind, InlineKind::Strong(_)));

    let doc = parse("[a *b] c*\n\n[a *b]: /u");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0])[0].kind,
        InlineKind::Link(_)
    ));

    let doc = parse(
        "[A b]: <somewhere> 'title'\n[a B]: other\n\n[hello][a b] and ![](link) and [missing]",
    );
    assert_eq!(doc.definitions.len(), 2);
    let first = &doc.definition("  a   B ").unwrap().definition;
    assert_eq!(doc.text(first.destination), "<somewhere>");
    assert_eq!(doc.text(first.title.unwrap()), "'title'");
    let nodes = paragraph(&doc, doc.blocks.last().unwrap());
    let InlineKind::Link(reference) = &nodes[0].kind else {
        panic!()
    };
    let LinkTarget::Reference {
        label: Some(label),
        kind,
        ..
    } = &doc.link(*reference).target
    else {
        panic!()
    };
    assert_eq!(*kind, ReferenceKind::Full);
    assert_eq!(doc.text(*label), "a b");
    let InlineKind::Image(image) = &nodes[2].kind else {
        panic!()
    };
    assert_eq!(doc.text(doc.link(*image).label), "");
    assert!(matches!(nodes[4].kind, InlineKind::Link(_)));
    assert!(doc.definition("missing").is_none());

    let doc = parse("[ẞ]\n\n[SS]: /first\n[ß]: /second");
    let first = doc.definition("ẞ").unwrap();
    assert_eq!(doc.text(first.definition.destination), "/first");

    let doc = parse("[I]: /url");
    assert!(doc.definition("ı").is_none());

    // Beria Erfe case pairs require Unicode 17 or later.
    let doc = parse("[\u{16ea0}]: /url");
    assert!(doc.definition("\u{16ebb}").is_some());

    let doc = parse("*text [label* tail]");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(nodes[0].kind, InlineKind::Emphasis(_)));
    assert_eq!(doc.text(nodes[0].span), "*text [label*");
    assert_eq!(doc.text(nodes[1].span), " tail]");

    let doc = parse("*text [label* tail]\n\n[label* tail]: /url");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(nodes[0].kind, InlineKind::Text));
    assert!(matches!(nodes[1].kind, InlineKind::Link(_)));
    assert_eq!(doc.text(nodes[1].span), "[label* tail]");

    let doc = parse("*outer [*label*] text*");
    let InlineKind::Emphasis(children) = &paragraph(&doc, &doc.blocks[0])[0].kind else {
        panic!()
    };
    assert!(matches!(
        doc.inlines(*children)[1].kind,
        InlineKind::Link(_)
    ));
}

#[test]
fn reference_precedence() {
    fn links(source: &str, options: ParseOptions) -> Vec<(&str, Option<&str>)> {
        let doc = parse_with_options(source, options);
        paragraph(&doc, &doc.blocks[0])
            .iter()
            .filter_map(|node| {
                let (InlineKind::Link(id) | InlineKind::Image(id)) = node.kind else {
                    return None;
                };
                let destination = match doc.link(id).target {
                    LinkTarget::Inline { destination, .. } => Some(destination),
                    LinkTarget::Reference { identifier, .. } => doc
                        .reference_definition(identifier)
                        .map(|entry| entry.definition.destination),
                };
                Some((
                    span_text(source, node.span),
                    destination.map(|span| span_text(source, span)),
                ))
            })
            .collect()
    }

    for options in [formatter_options(), ParseOptions::default()] {
        let parsed = links("[release][not_found]", options);
        assert_eq!(parsed, [("[not_found]", None)]);

        let parsed = links("[a][*b] c*\n\n[*b]: /guide", options);
        assert_eq!(parsed, [("[a][*b]", Some("/guide"))]);

        let parsed = links("[release][](/notes)", options);
        assert_eq!(parsed, [("[](/notes)", Some("/notes"))]);

        let parsed = links("[guide][ ]\n\n[guide]: /guide", options);
        assert_eq!(parsed, [("[guide]", Some("/guide"))]);

        let parsed = links("See [1][Test Text](/guide).", options);
        assert_eq!(parsed, [("[Test Text](/guide)", Some("/guide"))]);

        let parsed = links(
            "See [intro][guide][handbook].\n\n[intro]: /intro\n[handbook]: /docs",
            options,
        );
        assert_eq!(parsed, [("[guide][handbook]", Some("/docs"))]);

        let parsed = links("See ![overview][API](/guide).", options);
        assert_eq!(parsed, [("[API](/guide)", Some("/guide"))]);

        let parsed = links(
            "See [intro][guide][handbook].\n\n[guide]: /guide\n[handbook]: /docs",
            options,
        );
        assert_eq!(
            parsed,
            [
                ("[intro][guide]", Some("/guide")),
                ("[handbook]", Some("/docs"))
            ]
        );

        let parsed = links("See [overview][guide](draft link).", options);
        assert_eq!(parsed, [("[overview][guide]", None)]);
    }

    let source = "See [r].\n\n[r]: /u\n:---:\n\n[r]: /later";
    assert_eq!(
        links(source, ParseOptions::default()),
        [("[r]", Some("/u"))]
    );
    assert_eq!(
        links(source, formatter_options()),
        [("[r]", Some("/later"))]
    );
}

#[test]
fn reference_labels() {
    let doc = parse("[guide\u{a0}!]: /french\n[guide !]: /plain");
    assert_eq!(
        doc.text(
            doc.definition("Guide\u{a0}!")
                .unwrap()
                .definition
                .destination
        ),
        "/french"
    );
    assert_eq!(
        doc.text(doc.definition("Guide !").unwrap().definition.destination),
        "/plain"
    );

    let label = "🌱".repeat(999);
    let source = format!("[{label}]: /url\n\n[{label}]");
    let doc = parse(&source);
    assert!(doc.definition(&label).is_some());

    let label = "🌱".repeat(1000);
    let source = format!("[{label}]: /url");
    assert!(parse(&source).definitions.is_empty());

    let padding = " ".repeat(998);
    let source = format!("[a{padding}b][]\n\n[a b]: /url");
    let doc = parse(&source);
    assert!(
        !doc.syntax()
            .descendants()
            .any(|node| matches!(node.kind, SyntaxKind::Link { .. }))
    );

    let source = format!("[read][a{padding}b]\n\n[read]: /fallback\n[a b]: /url");
    let doc = parse(&source);
    let first = paragraph(&doc, &doc.blocks[0])[0];
    assert!(matches!(first.kind, InlineKind::Link(_)));
    assert_eq!(doc.text(first.span), "[read]");

    let source = format!("[{label}][guide]\n\n[guide]: /url");
    let doc = parse(&source);
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0])[0].kind,
        InlineKind::Link(_)
    ));
}

#[test]
fn inline_values() {
    let doc = parse("` first ` [x][ẞ] `second\nline`");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    let InlineKind::CodeSpan(first) = nodes[0].kind else {
        panic!()
    };
    let InlineKind::Link(link) = nodes[2].kind else {
        panic!()
    };
    let LinkTarget::Reference { identifier, .. } = doc.link(link).target else {
        panic!()
    };
    let InlineKind::CodeSpan(second) = nodes[4].kind else {
        panic!()
    };
    assert!(matches!(
        first.value(doc.source, nodes[0].span, &doc.blocks[0].lines),
        Cow::Borrowed("first")
    ));
    assert_eq!(doc.inline_text(identifier), "ss");
    assert_eq!(
        second.value(doc.source, nodes[4].span, &doc.blocks[0].lines),
        "second line"
    );

    let doc = parse("| Type |\n| --- |\n| `string \\| number` |");
    let BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!()
    };
    let Some([cell]) = table.body().next() else {
        panic!()
    };
    let node = doc.inlines(cell.children)[0];
    let InlineKind::CodeSpan(code) = node.kind else {
        panic!()
    };
    assert_eq!(code.width, 1);
    assert_eq!(doc.text(node.span), r"`string \| number`");
    assert_eq!(
        code.value(doc.source, node.span, &doc.blocks[0].lines),
        "string | number"
    );

    let doc = parse(r"`string \| number`");
    let node = paragraph(&doc, &doc.blocks[0])[0];
    let InlineKind::CodeSpan(code) = node.kind else {
        panic!()
    };
    assert_eq!(
        code.value(doc.source, node.span, &doc.blocks[0].lines),
        r"string \| number"
    );
}

#[test]
fn code_spans() {
    fn after_escape(doc: &Document<'_>, nodes: &[Inline]) -> (u32, String) {
        let [escape, span, ..] = nodes else { panic!() };
        assert!(matches!(escape.kind, InlineKind::Escape));
        let InlineKind::CodeSpan(code) = span.kind else {
            panic!()
        };
        (
            code.width,
            code.value(doc.source, span.span, &doc.blocks[0].lines)
                .into_owned(),
        )
    }

    let doc = parse(r"Run \``*--help*` to inspect the options.");
    assert_eq!(
        after_escape(&doc, &paragraph(&doc, &doc.blocks[0])[1..]),
        (1, "*--help*".into())
    );

    let doc = parse(r#"Show \``printf "``%s``"`."#);
    assert_eq!(
        after_escape(&doc, &paragraph(&doc, &doc.blocks[0])[1..]),
        (1, r#"printf "``%s``""#.into())
    );

    let doc = parse(r"Use the [\``]`](/tokens) character.");
    let InlineKind::Link(link) = paragraph(&doc, &doc.blocks[0])[1].kind else {
        panic!()
    };
    assert_eq!(
        after_escape(&doc, doc.inlines(doc.link(link).children)),
        (1, "]".into())
    );

    let doc = parse(r"Read ``\`` middle`` after the command.");
    let node = paragraph(&doc, &doc.blocks[0])[1];
    let InlineKind::CodeSpan(code) = node.kind else {
        panic!()
    };
    assert_eq!(code.width, 2);
    assert_eq!(
        code.value(doc.source, node.span, &doc.blocks[0].lines),
        "\\"
    );
}

#[test]
fn link_targets() {
    fn assert_shortcut(source: &str, options: ParseOptions, expected: &str, tail: &str) {
        let doc = parse_with_options(source, options);
        let [first, rest] = paragraph(&doc, &doc.blocks[0]) else {
            panic!()
        };
        let (InlineKind::Link(link) | InlineKind::Image(link)) = &first.kind else {
            panic!()
        };
        let LinkTarget::Reference {
            kind: ReferenceKind::Shortcut,
            identifier,
            ..
        } = doc.link(*link).target
        else {
            panic!()
        };
        assert!(doc.reference_definition(identifier).is_some());
        assert_eq!(
            matches!(first.kind, InlineKind::Image(_)),
            expected.starts_with('!')
        );
        assert_eq!(doc.text(first.span), expected);
        assert!(matches!(rest.kind, InlineKind::Text));
        assert_eq!(doc.text(rest.span), tail);
    }

    for options in [formatter_options(), ParseOptions::default()] {
        assert_shortcut(
            "[foo](not a link)\n\n[foo]: /url",
            options,
            "[foo]",
            "(not a link)",
        );

        assert_shortcut("![alt][broken\n\n[alt]: /img", options, "![alt]", "[broken");

        let doc = parse_with_options("[ ](x y)", options);
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0]),
            [Inline {
                kind: InlineKind::Text,
                ..
            }]
        ));

        let doc = parse_with_options("[[WIP] Title](/dest)", options);
        let [
            Inline {
                kind: InlineKind::Link(link),
                ..
            },
        ] = paragraph(&doc, &doc.blocks[0])
        else {
            panic!()
        };
        let link = doc.link(*link);
        let LinkTarget::Inline { destination, .. } = link.target else {
            panic!()
        };
        assert_eq!(doc.text(link.label), "[WIP] Title");
        assert_eq!(doc.text(destination), "/dest");
    }

    let doc = parse_with_options(
        "[[Page]]",
        with_extensions(Extensions {
            wiki_links: true,
            ..Default::default()
        }),
    );
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0])[0].kind,
        InlineKind::Extension(InlineExtension::WikiLink)
    ));
}

#[test]
fn link_fields() {
    fn inline_target(source: &str) -> Option<(&str, Option<&str>)> {
        let doc = parse(source);
        paragraph(&doc, &doc.blocks[0]).iter().find_map(|node| {
            let InlineKind::Link(id) = node.kind else {
                return None;
            };
            let LinkTarget::Inline { destination, title } = doc.link(id).target else {
                return None;
            };
            Some((doc.text(destination), title.map(|span| doc.text(span))))
        })
    }

    assert_eq!(inline_target(r"[guide](Getting\ Started.md)"), None);

    assert_eq!(
        inline_target(r#"[guide](docs\ "Install")"#),
        Some((r"docs\", Some(r#""Install""#)))
    );

    assert_eq!(inline_target("[guide](docs (Install (Windows)))"), None);

    assert_eq!(
        inline_target(r"[guide](docs (Install \(Windows\)))"),
        Some(("docs", Some(r"(Install \(Windows\))")))
    );

    let doc = parse("[guide]: <Getting Started.md> \"Install on\nWindows\"");
    let definition = &doc.definition("guide").unwrap().definition;
    assert_eq!(
        doc.text(definition.title.unwrap()),
        "\"Install on\nWindows\""
    );

    let doc = parse("[guide]: docs (Install (Windows)");
    assert!(doc.definitions.is_empty());

    let doc = parse("[guide]: docs\n(Install (Windows)");
    assert!(doc.definition("guide").unwrap().definition.title.is_none());
    assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));
}

#[test]
fn nested_links() {
    fn links(source: &str) -> Vec<&str> {
        let document = parse(source);
        let syntax = document.syntax();
        syntax
            .descendants()
            .filter(|node| matches!(node.kind, SyntaxKind::Link { .. }))
            .map(|node| span_text(source, node.span))
            .collect()
    }

    let spans = links("[outer *[inner](/i)*](/o)");
    assert_eq!(spans, ["[inner](/i)"]);

    let spans = links("[see [docs](/d \"a]b\")");
    assert_eq!(spans, ["[docs](/d \"a]b\")"]);

    let source = format!(
        "{}then *read* `help` and [docs](/d)",
        "x in [0, 1) and ".repeat(100)
    );
    let doc = parse(&source);
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(
        nodes
            .iter()
            .any(|n| matches!(n.kind, InlineKind::Emphasis(_)))
    );
    assert!(
        nodes
            .iter()
            .any(|n| matches!(n.kind, InlineKind::CodeSpan(_)))
    );
    assert!(matches!(nodes.last().unwrap().kind, InlineKind::Link(_)));

    let spans = links("[outer [inner][r]](/o)\n\n[r]: /i");
    assert_eq!(spans, ["[inner][r]"]);

    let spans = links("[outer ![alt](/img)](/o)");
    assert_eq!(spans, ["[outer ![alt](/img)](/o)", "![alt](/img)"]);

    let spans = links("![alt [inner](/i)](/img)");
    assert_eq!(spans, ["![alt [inner](/i)](/img)", "[inner](/i)"]);

    let spans = links("[outer [missing]](/o)");
    assert_eq!(spans.first(), Some(&"[outer [missing]](/o)"));

    let doc = parse("[a <i title=\"]\"> b](/target)");
    let InlineKind::Link(link) = &paragraph(&doc, &doc.blocks[0])[0].kind else {
        panic!()
    };
    let link = doc.link(*link);
    assert_eq!(doc.text(link.label), "a <i title=\"]\"> b");
    assert!(matches!(
        doc.inlines(link.children)[1].kind,
        InlineKind::Html
    ));

    let doc = parse("[x <https://example.org/?q=](x)>");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(nodes[0].kind, InlineKind::Text));
    assert!(matches!(nodes[1].kind, InlineKind::Autolink));
    assert_eq!(doc.text(nodes[1].span), "<https://example.org/?q=](x)>");
}

#[test]
fn autolinks() {
    fn links(source: &str, options: ParseOptions) -> Vec<&str> {
        let doc = parse_with_options(source, options);
        doc.syntax()
            .descendants()
            .filter(|node| node.kind == SyntaxKind::Autolink)
            .map(|node| span_text(source, node.span))
            .collect()
    }

    for options in [
        formatter_options(),
        with_extensions(Extensions {
            autolink_literals: true,
            ..Default::default()
        }),
    ] {
        assert_eq!(links("http://localhost", options), ["http://localhost"]);

        let source = "[see [notes] and https://example.org\n\nNext www.example.org";
        assert_eq!(links(source, options), ["www.example.org"]);

        let source = "Release 1.2.3: 请看 HtTpS://build/docs. More at WWw.example.org.";
        assert_eq!(
            links(source, options),
            ["HtTpS://build/docs", "WWw.example.org"]
        );

        let source = "> Changelog:\r\n> (see https://example.org/f(a))).\r\n";
        assert_eq!(links(source, options), ["https://example.org/f(a)"]);

        let source = "cc @team: email first.last@example.org";
        assert_eq!(links(source, options), ["first.last@example.org"]);

        let source = "Contact mailto:help@example.org.";
        assert_eq!(links(source, options), ["mailto:help@example.org"]);

        let source = "Chat xmpp:foo@bar.baz/txt@bin.com.";
        assert_eq!(links(source, options), ["xmpp:foo@bar.baz/txt@bin.com"]);

        let source = "Write to _support@example.org_ today.";
        assert_eq!(links(source, options), ["support@example.org"]);

        let source = "_dmarc@sub_domain.example...or";
        assert_eq!(links(source, options), ["_dmarc@sub_domain.example"]);

        assert!(links("support@example.org_", options).is_empty());

        let source = "Read https://example.org/?q=\"x>y\" now";
        assert_eq!(links(source, options), ["https://example.org/?q=\"x>y"]);

        assert_eq!(links("git+https://ci/repo", options), ["https://ci/repo"]);

        assert!(links("abchttp://ci", options).is_empty());

        assert_eq!(
            links("Server\nhttps://ci:8443/job", options),
            ["https://ci:8443/job"]
        );

        assert!(links("http:///path", options).is_empty());

        assert!(links("http://*host*", options).is_empty());

        assert_eq!(
            links("'https://build/docs(v1)'", options),
            ["https://build/docs(v1)"]
        );

        assert_eq!(links("__https://内网__", options), ["https://内网"]);

        assert_eq!(links("_https://a.b/c_", options), ["https://a.b/c"]);

        assert_eq!(links("_www.a.b_", options), ["www.a.b"]);

        assert!(links("__https://a.b__", options).is_empty());

        assert!(links("See www.build_preview.local.", options).is_empty());

        let url = "https://build_preview.apps.example.test";
        assert_eq!(
            links("https://build_preview.apps.example.test.", options),
            [url]
        );

        assert!(links("x/www.a.b", options).is_empty());

        assert_eq!(links("(www.a.b)", options), ["www.a.b"]);

        assert!(links("The hostname begins with www.", options).is_empty());

        assert_eq!(links("www./docs", options), ["www./docs"]);

        assert_eq!(
            links("See https://example.org/docs&nbsp;", options),
            ["https://example.org/docs"]
        );

        assert_eq!(
            links("See https://example.org/docs&madeup;", options),
            ["https://example.org/docs"]
        );

        assert_eq!(
            links("See https://example.org/docs?q=ru&hl=en", options),
            ["https://example.org/docs?q=ru&hl=en"]
        );

        assert_eq!(
            links("<https://example.org/docs&nbsp;>", options),
            ["<https://example.org/docs&nbsp;>"]
        );

        assert!(links("Clone ssh://git@github.com/org/repo.git", options).is_empty());

        assert!(links("See /home/user@example.com/file", options).is_empty());
        assert_eq!(
            links("scyther@pokemon.com/beedrill@pokemon.com", options),
            ["scyther@pokemon.com", "beedrill@pokemon.com"]
        );

        assert_eq!(
            links("Mail user@example.com", options),
            ["user@example.com"]
        );

        assert!(links("[https://a.b/c](guide)", options).is_empty());

        assert!(links("[see https://a.b/c]", options).is_empty());

        assert!(links("[see www.a.b]", options).is_empty());

        assert_eq!(links("[see user@a.b]", options), ["user@a.b"]);

        assert_eq!(links("[see user@a.b][missing]", options), ["user@a.b"]);

        assert!(links("[see user@a.b][ref]\n\n[ref]: /guide", options).is_empty());

        assert!(links("[see [user@a.b]](guide)", options).is_empty());

        assert_eq!(links("![user@a.b](icon)", options), ["user@a.b"]);

        assert!(links("![see www.a.b](icon)", options).is_empty());

        assert!(links("[![www.a.b](icon)](guide)", options).is_empty());

        assert_eq!(
            links("(see https://a.b/(doc).)", options),
            ["https://a.b/(doc)"]
        );

        assert!(links("install typescript@4.9.5", options).is_empty());

        assert_eq!(links("mail user@a.1b.", options), ["user@a.1b"]);

        assert_eq!(
            links("Contact -alerts@example.org.", options),
            ["-alerts@example.org"]
        );

        assert_eq!(
            links("Contact +alerts@example.org.", options),
            ["+alerts@example.org"]
        );

        assert_eq!(
            links("Contact alerts+deploy@example.org.", options),
            ["alerts+deploy@example.org"]
        );

        assert!(links(r"Contact \+alerts@example.org.", options).is_empty());

        assert_eq!(
            links("(.archive@example.org)", options),
            [".archive@example.org"]
        );

        assert_eq!(links("<admin@localhost>", options), ["<admin@localhost>"]);

        assert!(links(r"<admin\+tag@example.test>", options).is_empty());

        let uri = "<https://example.test/Coût\u{a0}total.pdf>";
        assert_eq!(links(uri, options), [uri]);

        assert!(links("<urn:product\u{1f}id>", options).is_empty());

        assert!(links("<urn:product\u{7f}id>", options).is_empty());
    }

    let source = "Archive: FtP://downloads.example.org/pub";
    assert!(links(source, formatter_options()).is_empty());
}

#[test]
fn inline_html() {
    fn inline_kinds(source: &str, options: ParseOptions) -> Vec<SyntaxKind> {
        let doc = parse_with_options(source, options);
        doc.syntax().children()[0]
            .children()
            .into_iter()
            .map(|node| node.kind)
            .collect()
    }

    for options in [formatter_options(), ParseOptions::default()] {
        let kinds = inline_kinds("a<!>b", options);
        assert_eq!(kinds, [SyntaxKind::Text]);

        let kinds = inline_kinds("Use <! before [the name](#name) and > after it.", options);
        assert_eq!(
            kinds,
            [
                SyntaxKind::Text,
                SyntaxKind::Link {
                    image: false,
                    reference: None,
                },
                SyntaxKind::Text,
            ]
        );

        let kinds = inline_kinds("a <!d> b", options);
        assert_eq!(
            kinds,
            [SyntaxKind::Text, SyntaxKind::InlineHtml, SyntaxKind::Text]
        );
    }
}

#[test]
fn inline_delimiters() {
    let doc = parse("a <!--> b <!---> c");
    let comments: Vec<_> = paragraph(&doc, &doc.blocks[0])
        .iter()
        .filter(|node| matches!(node.kind, InlineKind::Html))
        .map(|node| doc.text(node.span))
        .collect();
    assert_eq!(comments, ["<!-->", "<!--->"]);

    let doc = parse("*£*word");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert_eq!(nodes.len(), 1);
    assert!(matches!(nodes[0].kind, InlineKind::Text));

    let doc = parse("*\u{20dd}*word");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0])[0].kind,
        InlineKind::Emphasis(_)
    ));

    let doc = parse("Copy *\u{2028}heading* from the export.");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0])[1].kind,
        InlineKind::Emphasis(_)
    ));

    let doc = parse("Copy a\u{2028}_summary_ from the export.");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0]),
        [Inline {
            kind: InlineKind::Text,
            ..
        }]
    ));

    let doc = parse("Copy *\u{b}heading* from the export.");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0])[1].kind,
        InlineKind::Emphasis(_)
    ));

    let doc = parse("Copy *\u{a0}heading* from the export.");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0]),
        [Inline {
            kind: InlineKind::Text,
            ..
        }]
    ));
}

#[test]
fn definition_paragraphs() {
    let title = format!("\"{}end\"", "line\n".repeat(40));
    let source = format!("[guide]: /docs\n{title}");
    let doc = parse(&source);
    let definition = &doc.definition("guide").unwrap().definition;
    assert_eq!(doc.text(definition.title.unwrap()), title);

    let doc = parse("[a]: /b\n    code");
    assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));

    let doc = parse("[a]: /b\n\n    code");
    assert!(matches!(doc.blocks[2].kind, BlockKind::IndentedCode(_)));

    let doc = parse("[a]: /b\n    [b]: /c");
    assert_eq!(
        doc.text(doc.definition("b").unwrap().definition.destination),
        "/c"
    );

    let doc = parse("[a\n> b]: /c");
    assert!(doc.definitions.is_empty());
    assert!(matches!(doc.blocks[1].kind, BlockKind::BlockQuote(_)));

    let doc = parse("[a]:\n|name|value|\n|-|-|");
    assert!(doc.definitions.is_empty());
    assert_eq!(doc.blocks.len(), 2);
    assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
    assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));

    let doc = parse("- [a]:\n  |name|value|\n  |-|-|");
    assert!(doc.definitions.is_empty());
    let BlockKind::List(list) = &doc.blocks[0].kind else {
        panic!()
    };
    let blocks = &list.items[0].blocks;
    assert_eq!(blocks.len(), 2);
    assert!(matches!(blocks[0].kind, BlockKind::Paragraph(_)));
    assert!(matches!(blocks[1].kind, BlockKind::Table(_)));

    let doc = parse("[a]: /u\n|name|value|\n|-|-|");
    assert!(doc.definition("a").is_some());
    assert_eq!(doc.blocks.len(), 2);
    assert!(matches!(doc.blocks[0].kind, BlockKind::Definition(_)));
    assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));

    let doc = parse("[r]: /u \"t\"\n:---:");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Table(_)));
    assert!(doc.definitions.is_empty());

    let doc = parse("[a]: /first\n[b]: /second\n|---|");
    assert!(doc.definition("a").is_some());
    assert!(doc.definition("b").is_none());
    assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));

    let doc = parse("[r]: /u\n:---: | ---");
    assert!(doc.definition("r").is_some());
    assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));
}

#[test]
fn delimited_blocks() {
    let doc = parse("  $$  math  \nx\n  $$");
    let meta = doc.blocks[0].math_meta(doc.source).unwrap();
    assert_eq!(doc.text(meta), "math");

    let doc = parse("Install\n{{ site.version\n}} today.");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
    assert_eq!(doc.text(doc.blocks[0].span()), doc.source());

    let doc = parse("> Install\n> {% if enabled\n> continued");
    let children = doc.syntax().children()[0].children();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].kind, SyntaxKind::Paragraph);

    let doc = parse("Install\n{% if enabled\n%}");
    assert!(matches!(
        doc.blocks[1].kind,
        BlockKind::Extension(BlockExtension::Liquid { .. })
    ));

    let doc = parse_math("Cost\n$$ per service\nvaries.");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
    assert_eq!(doc.text(doc.blocks[0].span()), doc.source());

    let doc = parse_math("First\n$$\nx\n\n$$");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
    assert_eq!(doc.text(doc.blocks[0].span()), "First\n$$\nx");

    let doc = parse_math("First\n$$\nx\n$$");
    assert!(matches!(
        doc.blocks[1].kind,
        BlockKind::Extension(BlockExtension::Math {
            closing: Some(_),
            ..
        })
    ));

    let doc = parse("First\n$$\nx");
    assert!(matches!(
        doc.blocks[1].kind,
        BlockKind::Extension(BlockExtension::Math { closing: None, .. })
    ));
}

#[test]
fn delimited_containers() {
    fn quoted_paragraph<'a>(doc: &'a Document<'_>) -> &'a Block {
        let [quote] = doc.blocks.as_slice() else {
            panic!();
        };
        let BlockKind::BlockQuote(children) = &quote.kind else {
            panic!();
        };
        let [block] = children.as_slice() else {
            panic!();
        };
        assert!(matches!(block.kind, BlockKind::Paragraph(_)));
        block
    }

    fn leaf<'a>(doc: &'a Document<'_>) -> &'a BlockKind {
        let [container, outside] = doc.blocks.as_slice() else {
            panic!();
        };
        assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(outside.span()), "Outside.");
        let children = match &container.kind {
            BlockKind::BlockQuote(children) => children.as_slice(),
            BlockKind::List(list) => list.items[0].blocks.as_slice(),
            _ => panic!(),
        };
        let [block] = children else { panic!() };
        &block.kind
    }

    let doc = parse_math("> Pricing\n$$ per service");
    assert_eq!(quoted_paragraph(&doc).lines.len(), 2);

    let doc = parse_math("> Math\n$$\nx");
    let block = quoted_paragraph(&doc);
    assert!(block.lines[1].lazy && block.lines[2].lazy);

    let doc = parse_math("> Math\n$$\nx\n$$");
    let [quote, math] = doc.blocks.as_slice() else {
        panic!()
    };
    assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
    assert!(matches!(
        math.kind,
        BlockKind::Extension(BlockExtension::Math {
            closing: Some(_),
            ..
        })
    ));

    let doc = parse("> Math\n$$\nx");
    assert!(matches!(
        doc.blocks[1].kind,
        BlockKind::Extension(BlockExtension::Math { closing: None, .. })
    ));

    let doc = parse_math("- Pricing\n$$ per service");
    let BlockKind::List(list) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(list.items[0].blocks[0].lines.len(), 2);

    let doc = parse("> $$$\n> x^2\n> $$\nOutside.");
    let BlockKind::Extension(BlockExtension::Math { body, closing, .. }) = leaf(&doc) else {
        panic!();
    };
    assert!(closing.is_none());
    assert_eq!(body.len(), 2);
    assert_eq!(doc.text(body[1].content), "$$");

    let doc = parse("- $$\n  x^2\nOutside.");
    assert!(matches!(
        leaf(&doc),
        BlockKind::Extension(BlockExtension::Math { body, closing: None, .. })
            if body.len() == 1 && doc.text(body[0].content) == "x^2"
    ));

    let doc = parse("> $$\n> x^2\n> $$$\nOutside.");
    assert!(matches!(
        leaf(&doc),
        BlockKind::Extension(BlockExtension::Math { closing: Some(span), .. })
            if doc.text(*span) == "$$$"
    ));

    let doc = parse_math("> $$\n> x^2\n> $$\nOutside.");
    assert!(matches!(
        leaf(&doc),
        BlockKind::Extension(BlockExtension::Math { body, closing: Some(_), .. })
            if body.len() == 1 && doc.text(body[0].content) == "x^2"
    ));

    let doc = parse_math("> $$\n> x^2\nOutside.\n> $$");
    let [quote, outside, _] = doc.blocks.as_slice() else {
        panic!();
    };
    let BlockKind::BlockQuote(children) = &quote.kind else {
        panic!();
    };
    assert!(matches!(children[0].kind, BlockKind::Paragraph(_)));
    assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
    assert_eq!(doc.text(outside.span()), "Outside.");

    let doc = parse_math("> Intro.\n> $$\nInside.");
    let block = quoted_paragraph(&doc);
    assert!(block.lines[2].lazy);
    assert_eq!(doc.text(block.lines[2].content), "Inside.");

    for options in [formatter_options(), math_options()] {
        let doc = parse_with_options("> Start a tag with\n{% followed by a keyword.", options);
        assert!(quoted_paragraph(&doc).lines[1].lazy);

        let doc = parse_with_options("- Consider the set\n{{1, 2}, 3}.", options);
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        assert!(list.items[0].blocks[0].lines[1].lazy);

        let doc = parse_with_options("> {% assign\n> name = 'Guide' %}\nOutside.", options);
        assert!(matches!(
            leaf(&doc),
            BlockKind::Extension(BlockExtension::Liquid { .. })
        ));

        let doc = parse_with_options("- {{ page.title\n  | escape }}\nOutside.", options);
        assert!(matches!(
            leaf(&doc),
            BlockKind::Extension(BlockExtension::Liquid { .. })
        ));

        let doc = parse_with_options("> {{ page.title\n> | escape }} again\nInside.", options);
        let block = quoted_paragraph(&doc);
        assert!(block.lines[2].lazy);

        let doc = parse_with_options("> {{ page.title\n| escape }} in the sidebar.", options);
        let block = quoted_paragraph(&doc);
        assert!(block.lines[1].lazy);
        assert!(
            paragraph(&doc, block)
                .iter()
                .any(|node| matches!(node.kind, InlineKind::Extension(InlineExtension::Liquid)))
        );

        let doc = parse_with_options("> Intro.\n{{ title\n| escape }} here.", options);
        let block = quoted_paragraph(&doc);
        assert!(block.lines[1].lazy && block.lines[2].lazy);
        assert!(matches!(
            paragraph(&doc, block)[2].kind,
            InlineKind::Extension(InlineExtension::Liquid)
        ));

        let doc = parse_with_options("> Intro.\n{{ title\n| escape }}", options);
        let [quote, outside] = doc.blocks.as_slice() else {
            panic!()
        };
        assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
        assert!(matches!(
            outside.kind,
            BlockKind::Extension(BlockExtension::Liquid { .. })
        ));

        let doc = parse_with_options("> {{ page.title\n| escape }}", options);
        let [quote, outside] = doc.blocks.as_slice() else {
            panic!()
        };
        assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
        assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(outside.span()), "| escape }}");

        let doc = parse_with_options("> {{ page.title\n| escape\n> }}", options);
        let [quote, outside, later_quote] = doc.blocks.as_slice() else {
            panic!()
        };
        assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
        assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(outside.span()), "| escape");
        assert!(matches!(later_quote.kind, BlockKind::BlockQuote(_)));

        let doc = parse_with_options("> {{ first\nOutside.\n> {{ second\n> }}", options);
        let [first, outside, second] = doc.blocks.as_slice() else {
            panic!()
        };
        assert!(matches!(first.kind, BlockKind::BlockQuote(_)));
        assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(outside.span()), "Outside.");
        let BlockKind::BlockQuote(children) = &second.kind else {
            panic!()
        };
        assert!(matches!(
            children[0].kind,
            BlockKind::Extension(BlockExtension::Liquid { .. })
        ));
    }
}

#[test]
fn footnote_paragraphs() {
    fn footnote_blocks<'a>(doc: &'a Document<'_>, expected_label: &str) -> &'a [Block] {
        let BlockKind::Extension(BlockExtension::Footnote { label, blocks }) = &doc.blocks[0].kind
        else {
            panic!();
        };
        assert_eq!(doc.text(*label), expected_label);
        blocks
    }

    let doc = parse("[^n]: first\ncontinued\n\noutside");
    let tree = doc.syntax();
    let note = tree.children()[0];
    assert_eq!(note.kind, SyntaxKind::FootnoteDefinition);
    assert_eq!(doc.text(note.children()[0].span), "first\ncontinued");
    assert_eq!(doc.text(tree.children()[2].span), "outside");

    let doc = parse("[^n]: first\n\n    second\ncontinued");
    let tree = doc.syntax();
    assert_eq!(
        doc.text(tree.children()[0].children()[2].span),
        "second\ncontinued"
    );

    for options in [
        formatter_options(),
        with_extensions(Extensions {
            footnotes: true,
            ..Default::default()
        }),
    ] {
        let doc = parse_with_options("[^café]: -\tItem\n      > Quote", options);
        let [list, quote] = footnote_blocks(&doc, "café") else {
            panic!();
        };
        assert!(matches!(list.kind, BlockKind::List(_)));
        assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));

        let doc = parse_with_options("[^café]: -\tItem\n       > Quote", options);
        let [list] = footnote_blocks(&doc, "café") else {
            panic!();
        };
        let BlockKind::List(list) = &list.kind else {
            panic!();
        };
        assert!(matches!(
            list.items[0].blocks[1].kind,
            BlockKind::BlockQuote(_)
        ));

        let doc = parse_with_options("[^n]: One\n  \n    two", options);
        assert_eq!(footnote_blocks(&doc, "n").len(), 3);
        assert_eq!(doc.blocks.len(), 1);

        let doc = parse_with_options("[^n]: ```\n  \n    \n      \n    ```", options);
        let [code] = footnote_blocks(&doc, "n") else {
            panic!();
        };
        let BlockKind::Fence(fence) = &code.kind else {
            panic!();
        };
        assert!(fence.syntax.closing.is_some());
        assert_eq!(fence.value(doc.source), "  \n\n  ");

        let doc = parse_with_options("[^abc🙂]: -\tItem\n      > Quote", options);
        let [list, quote] = footnote_blocks(&doc, "abc🙂") else {
            panic!();
        };
        assert!(matches!(list.kind, BlockKind::List(_)));
        assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
    }
}

#[test]
fn footnote_references() {
    fn link_fields(source: &str) -> (&str, &str) {
        let doc = parse(source);
        let [_, node, _] = paragraph(&doc, &doc.blocks[0]) else {
            panic!()
        };
        let InlineKind::Link(id) = node.kind else {
            panic!()
        };
        let link = doc.link(id);
        let LinkTarget::Inline { destination, .. } = link.target else {
            panic!()
        };
        (
            span_text(source, link.label),
            span_text(source, destination),
        )
    }

    let fields = link_fields("See [^operator [a-z]](/regex) for details.");
    assert_eq!(fields, ("^operator [a-z]", "/regex"));

    let fields = link_fields("See [^ and $](/anchors) for details.");
    assert_eq!(fields, ("^ and $", "/anchors"));

    let fields = link_fields("See [^](/anchors) for details.");
    assert_eq!(fields, ("^", "/anchors"));

    let fields = link_fields("See [^top](#toc) for details.");
    assert_eq!(fields, ("^top", "#toc"));

    let doc = parse("See [^top][toc].\n\n[toc]: #contents");
    let InlineKind::Link(id) = paragraph(&doc, &doc.blocks[0])[1].kind else {
        panic!()
    };
    assert_eq!(doc.text(doc.link(id).label), "^top");

    let doc = parse("See [RFC 9110][^note].\n\n[^note]: Clarification.");
    let reference = paragraph(&doc, &doc.blocks[0])[1];
    assert!(matches!(
        reference.kind,
        InlineKind::Extension(InlineExtension::Footnote { .. })
    ));
    assert_eq!(doc.text(reference.span), "[^note]");

    let fields = link_fields("See [^1](#fn-1).\n\n[^2]: Another note.");
    assert_eq!(fields, ("^1", "#fn-1"));

    let doc = parse("[^TOP](#toc)\n\n[^top]: The note.");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(
        nodes[0].kind,
        InlineKind::Extension(InlineExtension::Footnote { .. })
    ));
    assert_eq!(doc.text(nodes[1].span), "(#toc)");

    let doc = parse("[^top]: The note.\n\n[^TOP](#toc)");
    let nodes = paragraph(&doc, &doc.blocks[2]);
    assert!(matches!(
        nodes[0].kind,
        InlineKind::Extension(InlineExtension::Footnote { .. })
    ));

    let doc = parse("[^top](<unterminated)");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(
        nodes[0].kind,
        InlineKind::Extension(InlineExtension::Footnote { .. })
    ));

    let doc = parse("[^top]");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(
        nodes[0].kind,
        InlineKind::Extension(InlineExtension::Footnote { .. })
    ));

    let doc = parse("Read the note[^error\\]code].\n\n[^error\\]code]: A note.");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    let InlineKind::Extension(InlineExtension::Footnote { label }) = nodes[1].kind else {
        panic!()
    };
    assert_eq!(doc.text(label), "error\\]code");
    assert!(
        doc.syntax()
            .descendants()
            .any(|n| n.kind == SyntaxKind::FootnoteDefinition)
    );
}

#[test]
fn description_paragraphs() {
    let doc = parse_with_options(
        "Term\n: first\n\n    second\n\n  outside",
        with_extensions(Extensions {
            description_lists: true,
            ..Default::default()
        }),
    );
    let tree = doc.syntax();
    let description = tree.children()[0].children()[1];
    assert_eq!(description.kind, SyntaxKind::Description);
    assert_eq!(description.children()[2].kind, SyntaxKind::Paragraph);
    assert_eq!(doc.text(description.children()[2].span), "second");
    assert_eq!(doc.text(tree.children()[2].span).trim_start(), "outside");
}

#[test]
fn html_blocks() {
    fn kinds(node: Node<'_>) -> Vec<SyntaxKind> {
        node.children()
            .into_iter()
            .map(|child| child.kind)
            .collect()
    }

    let heading = SyntaxKind::Heading {
        level: 1,
        setext: false,
    };
    for options in [formatter_options(), ParseOptions::default()] {
        let doc = parse_with_options("<SCRIPT/>\n\n# Heading", options);
        assert_eq!(
            kinds(doc.syntax()),
            [SyntaxKind::Paragraph, SyntaxKind::Blank, heading]
        );
        assert_eq!(kinds(doc.syntax().children()[0]), [SyntaxKind::InlineHtml]);

        let doc = parse_with_options("text\n<script/>\nmore", options);
        assert_eq!(kinds(doc.syntax()), [SyntaxKind::Paragraph]);

        let doc = parse_with_options("text\n<hgroup>\nmore", options);
        assert_eq!(kinds(doc.syntax()), [SyntaxKind::Paragraph]);

        let doc = parse_with_options("<hgroup>\ntext", options);
        assert_eq!(kinds(doc.syntax()), [SyntaxKind::Html]);

        let doc = parse_with_options("<div/x>\n\n# Heading", options);
        assert_eq!(
            kinds(doc.syntax()),
            [SyntaxKind::Paragraph, SyntaxKind::Blank, heading]
        );

        let doc = parse_with_options("text\n<div/>\nmore", options);
        assert_eq!(
            kinds(doc.syntax()),
            [SyntaxKind::Paragraph, SyntaxKind::Html]
        );

        let doc = parse_with_options("<script defer/>\n\n# Heading", options);
        assert_eq!(kinds(doc.syntax()), [SyntaxKind::Html]);

        let doc = parse_with_options("<pre><script></script>\n\n*text*\n</pre>", options);
        assert_eq!(
            kinds(doc.syntax()),
            [SyntaxKind::Html, SyntaxKind::Blank, SyntaxKind::Paragraph]
        );
        assert_eq!(doc.text(doc.blocks[0].span()), "<pre><script></script>");

        let doc = parse_with_options("> <pre>\n> </SCRIPT>\n> text\ncontinued", options);
        assert_eq!(kinds(doc.syntax()), [SyntaxKind::Quote]);
        assert_eq!(
            kinds(doc.syntax().children()[0]),
            [SyntaxKind::Html, SyntaxKind::Paragraph]
        );
    }
}

#[test]
fn continuation_boundaries() {
    let doc = parse("[^a]: text\n\n    more\n\n[^b]: next");
    assert_eq!(doc.text(doc.blocks[0].span()), "[^a]: text\n\n    more");

    let doc = parse("> - first\nlazy continuation");
    let BlockKind::BlockQuote(children) = &doc.blocks[0].kind else {
        panic!()
    };
    let BlockKind::List(list) = &children[0].kind else {
        panic!()
    };
    let body = &list.items[0].blocks[0];
    assert_eq!(
        body.logical_text(doc.source(), body.span()),
        "first\nlazy continuation"
    );

    let doc = parse("> <div>\n> >\n> body\noutside");
    assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));
    assert_eq!(doc.text(doc.blocks[1].span()), "outside");

    let doc = parse("- <!-- open\n  comment\noutside");
    assert_eq!(doc.text(doc.blocks[1].span()), "outside");

    let doc = parse("> - a\n2. b");
    assert!(matches!(doc.blocks[1].kind, BlockKind::List(_)));

    let doc = parse("> - item\n\t~~~\noutside");
    let tree = doc.syntax();
    let [item] = tree.children()[0].children()[0].children()[..] else {
        panic!("expected one list item");
    };
    let [body] = item.children()[..] else {
        panic!("expected one paragraph");
    };
    assert_eq!(body.kind, SyntaxKind::Paragraph);
    assert_eq!(doc.text(body.span), "item\n\t~~~\noutside");

    let doc = parse("> [^n]: note\n> continued\n> 2. item\nnext");
    let tree = doc.syntax();
    let list = tree.children()[0].children()[1];
    assert_eq!(list.kind, SyntaxKind::List { ordered: true });
    assert_eq!(doc.text(list.span), "2. item\nnext");

    let doc = parse("> > a\n> +");
    let tree = doc.syntax();
    assert_eq!(
        tree.children()[0].children()[1].kind,
        SyntaxKind::List { ordered: false }
    );

    let doc = parse("> a\n> 2. text\ncontinued");
    let tree = doc.syntax();
    assert_eq!(tree.children()[0].children().len(), 1);
    assert_eq!(doc.text(tree.children()[0].span), doc.source());

    let doc = parse("> > <pre>\n> > code\n> paragraph\ncontinued");
    let BlockKind::BlockQuote(children) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(
        children[1].logical_text(doc.source(), children[1].span()),
        "paragraph\ncontinued"
    );

    let doc = parse("Read https://example.com/a_(b). Then a@b.example!");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert_eq!(doc.text(nodes[1].span), "https://example.com/a_(b)");
    assert_eq!(doc.text(nodes[3].span), "a@b.example");
}

#[test]
fn table_rows() {
    let doc = parse("a | b\n:--- | ---:\nc\nd | | e\n");
    let BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(table.header().len(), 2);
    assert_eq!(doc.text(table.header()[0].span), "a");
    assert_eq!(table.body().len(), 2);
    assert_eq!(doc.text(table.body().next().unwrap()[0].span), "c");
    assert_eq!(table.alignment(0), Alignment::Left);
    assert_eq!(table.alignment(1), Alignment::Right);
    assert_eq!(table.alignment(2), Alignment::None);
    let mut rows = table.rows().map(|row| {
        row.iter()
            .map(|cell| doc.text(cell.span))
            .collect::<Vec<_>>()
    });
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.next().unwrap(), ["a", "b"]);
    assert_eq!(rows.next().unwrap(), ["c"]);
    assert_eq!(rows.next().unwrap(), ["d", "", "e"]);

    let doc = parse("a|b\n---|---");
    let BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(table.header().len(), 2);
    assert_eq!(table.body().len(), 0);
    assert_eq!(table.rows().len(), 1);

    let doc = parse("| a | x \\\\| y |\n| - | - |\n| c \\| d | e |");
    let BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(doc.text(table.header()[1].span), r"x \\| y");
    assert_eq!(doc.text(table.body().next().unwrap()[0].span), r"c \| d");
    let header = doc.syntax().children()[0].children()[0];
    assert_eq!(header.parts.len(), 3);
}

#[test]
fn table_boundaries() {
    fn assert_only_paragraph(blocks: &[Block]) {
        assert_eq!(blocks.len(), 1);
        assert!(matches!(blocks[0].kind, BlockKind::Paragraph(_)));
    }

    let doc = parse("Key\n:---:\nValue\n");
    let BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(table.alignments().collect::<Vec<_>>(), [Alignment::Center]);
    assert_eq!(table.rows().len(), 2);

    let doc = parse("Key\n---\n");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Heading(_)));

    let doc = parse("|\n|-|");
    assert_only_paragraph(&doc.blocks);

    let doc = parse("||\n|-|");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Table(_)));

    let doc = parse("Delimiter\n|-|\n{{\n    code");
    assert!(matches!(&doc.blocks[0].kind, BlockKind::Table(table) if table.body().len() == 1));
    assert!(matches!(doc.blocks[1].kind, BlockKind::IndentedCode(_)));

    let doc = parse_math("Price\n|-|\n$$\n\nText");
    assert!(matches!(&doc.blocks[0].kind, BlockKind::Table(table) if table.body().len() == 1));

    let doc = parse("Key\n|-|\n{% include\nfile %}");
    assert!(matches!(&doc.blocks[0].kind, BlockKind::Table(table) if table.body().len() == 0));
    assert!(matches!(
        doc.blocks[1].kind,
        BlockKind::Extension(BlockExtension::Liquid { .. })
    ));

    let doc = parse("Changes\n2. Step | Result\n--- | ---\nrun | ok");
    let BlockKind::Table(table) = &doc.blocks[1].kind else {
        panic!()
    };
    assert_eq!(doc.text(table.header()[0].span), "2. Step");
    assert_eq!(table.body().len(), 1);

    let doc = parse("Changes\n1. Step | Result\n--- | ---");
    assert!(matches!(doc.blocks[1].kind, BlockKind::List(_)));

    let mut options = formatter_options();
    options.syntax.extensions.description_lists = true;
    let doc = parse_with_options("Key | Value\n--- | ---\n: text", options);
    assert!(matches!(&doc.blocks[0].kind, BlockKind::Table(table) if table.header().len() == 2));

    let doc = parse_with_options("Name | Count\n--- | ---\nApples | 2\n\n: caption", options);
    assert!(matches!(doc.blocks[0].kind, BlockKind::Table(_)));
    assert!(matches!(doc.blocks[2].kind, BlockKind::Paragraph(_)));

    let doc = parse("> a | b\n> - | -\nc | d");
    let tree = doc.syntax();
    assert_eq!(
        tree.children()[0].children()[1].kind,
        SyntaxKind::List { ordered: false }
    );

    let doc = parse("- |a|\n  |-|\n  |b|\n|c|");
    assert_eq!(doc.text(doc.blocks[1].span()), "|c|");
    let tree = doc.syntax();
    let table = tree
        .descendants()
        .find(|node| node.kind == SyntaxKind::Table)
        .unwrap();
    assert_eq!(table.children().len(), 2);

    let doc = parse("> a | b\n-|-\nc | d");
    assert_eq!(
        doc.syntax().children()[0].children()[0].kind,
        SyntaxKind::Paragraph
    );

    let doc = parse("first\n|a|\n|-|\n2. b");
    assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
    assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));
    assert!(matches!(doc.blocks[2].kind, BlockKind::List(_)));

    for options in [
        formatter_options(),
        with_extensions(Extensions {
            tables: true,
            ..Default::default()
        }),
    ] {
        let doc = parse_with_options("x\n    |a|b|\n|-|-|", options);
        assert_only_paragraph(&doc.blocks);

        let doc = parse_with_options("x\n\t|a|b|\n|-|-|", options);
        assert_only_paragraph(&doc.blocks);

        let doc = parse_with_options("> x\n>     |a|b|\n> |-|-|", options);
        assert_eq!(doc.blocks.len(), 1);
        let BlockKind::BlockQuote(blocks) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_only_paragraph(blocks);

        let doc = parse_with_options("- x\n      |a|b|\n  |-|-|\ncontinued", options);
        assert_eq!(doc.blocks.len(), 1);
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_only_paragraph(&list.items[0].blocks);

        let doc = parse_with_options("[a]: /u\n    |a|b|\n|-|-|", options);
        assert!(matches!(doc.blocks[0].kind, BlockKind::Definition(_)));
        assert_only_paragraph(&doc.blocks[1..]);

        let doc = parse_with_options("x\n   |a|b|\n|-|-|", options);
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));
    }
}

#[test]
fn lexical_fields() {
    let doc = parse("# *first* and last ##");
    let heading = doc.syntax().children()[0];
    assert_eq!(
        doc.text(heading.heading_content().unwrap()),
        "*first* and last"
    );

    let doc = parse("#");
    assert!(doc.syntax().children()[0].heading_content().is_none());

    let doc = parse("> [](< > \"\")\r\n> ![][id]");
    let view = doc.syntax();
    let links: Vec<_> = view
        .descendants()
        .filter(|n| matches!(n.kind, SyntaxKind::Link { .. }))
        .collect();
    assert_eq!(links.len(), 2);
    let empty = links[0]
        .parts
        .iter()
        .find(|p| p.role == SyntaxRole::Title)
        .unwrap();
    assert_eq!(empty.span, Span::from(10..10));
    assert_eq!(
        links[0].fragments_in(empty.span).collect::<Vec<_>>(),
        [empty.span]
    );
    view.walk(&mut |node| {
        let mut ranges = Vec::new();
        node.for_each_gap(|gap| ranges.push(gap));
        node.for_each_child(|child| ranges.push(child.span));
        ranges.sort_by_key(|s| (s.start, s.end));
        let combined: String = ranges.into_iter().map(|r| doc.text(r)).collect();
        assert_eq!(combined, doc.text(node.span));
    });

    let doc = parse("> ~~~text\r\n> 一\r\n> two\r\n> ~~~");
    let node = doc.syntax().children()[0].children()[0];
    assert_eq!(node.lines().len(), 2);
    let surface: String = node.fragments().map(|span| doc.text(span)).collect();
    assert_eq!(surface, "~~~text\r\n一\r\ntwo\r\n~~~");

    let BlockKind::BlockQuote(children) = &doc.blocks[0].kind else {
        panic!()
    };
    let body = &fence(&children[0]).code;
    let code = body.mapped(doc.source);
    let parts = code.source_fragments(0..code.value.len()).unwrap();
    assert_eq!(
        parts.into_iter().map(|s| doc.text(s)).collect::<Vec<_>>(),
        ["一\r\n", "two"]
    );
    assert!(body.contiguous_range().is_none());
    assert_eq!(code.source_fragments(1..3), None);
    assert_eq!(code.source_fragments(0..2), None);
    assert_eq!(code.source_fragments(0..code.value.len() + 1), None);
    let start = body.lines[0].content.start;
    assert_eq!(
        code.source_fragments(0..0),
        Some(vec![Span::from(start..start)])
    );

    let doc = parse("> *one*\r\n> two");
    let emphasis = doc
        .syntax()
        .descendants()
        .find(|n| n.kind == SyntaxKind::Emphasis)
        .unwrap();
    let entire = doc.syntax().span;
    let fragments: Vec<_> = emphasis.fragments_in(entire).map(|s| doc.text(s)).collect();
    assert_eq!(fragments, ["*one*", "\r\n"]);
}

#[test]
fn link_field_escapes() {
    fn escapes(source: &str) -> Vec<Span> {
        let document = parse(source);
        let syntax = document.syntax();
        syntax
            .descendants()
            .filter(|node| node.kind == SyntaxKind::Escape)
            .map(|node| {
                assert_eq!(node.fragments().collect::<Vec<_>>(), [node.span]);
                assert_eq!(
                    node.parts,
                    [SyntaxPart {
                        role: SyntaxRole::Marker,
                        span: Span::from(node.span.start..node.span.start + 1),
                    }]
                );
                node.span
            })
            .collect()
    }

    let ranges = escapes(r#"[x\!](<π\*> "t\?")"#);
    assert_eq!(
        ranges,
        [Span::from(2..4), Span::from(9..11), Span::from(15..17)]
    );

    let ranges = escapes(r"![x](/a\\\*\q)");
    assert_eq!(ranges, [Span::from(7..9), Span::from(9..11)]);

    let ranges = escapes("> [i\\*]: /π\\!\r\n>   \"a\r\n>    b\\?\"");
    assert_eq!(
        ranges,
        [Span::from(4..6), Span::from(12..14), Span::from(30..32)]
    );

    let ranges = escapes(r"[x][id\!]");
    assert_eq!(ranges, [Span::from(6..8)]);

    assert!(escapes(r"<https://example.com/a\*>").is_empty());
}

#[test]
fn entity_events() {
    fn entities(source: &str) -> Vec<&str> {
        let document = parse(source);
        let syntax = document.syntax();
        syntax
            .descendants()
            .filter(|node| node.kind == SyntaxKind::Entity)
            .map(|node| span_text(source, node.span))
            .collect()
    }

    let doc = parse("α&amp;β");
    let [text] = paragraph(&doc, &doc.blocks[0]) else {
        panic!()
    };
    assert!(matches!(text.kind, InlineKind::Text));
    assert_eq!(span_text(doc.source, text.span), "α&amp;β");

    let text = entities("> α&amp;&#33;β");
    assert_eq!(text, ["&amp;", "&#33;"]);

    assert!(entities(r"\&amp; `&amp;`").is_empty());

    let fields = entities(r#"[x](<π&amp;> "&quot;\&amp;&#34;&unknown;")"#);
    assert_eq!(fields, ["&amp;", "&quot;", "&#34;"]);

    let fields = entities("> [a&amp;]: /&#x21;\r\n>   \"&quot;\"");
    assert_eq!(fields, ["&#x21;", "&quot;"]);

    assert!(entities("[x][a&amp;]").is_empty());
    assert!(entities("<https://example.com/?x&amp;y>").is_empty());
}

#[test]
fn inline_math() {
    let doc = parse("Use $$ to open and `$$` to close.");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(nodes[1].kind, InlineKind::CodeSpan(_)));
    assert_eq!(doc.text(nodes[1].span), "`$$`");

    let doc = parse("Use {{ to open and `}}` to close.");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(nodes[1].kind, InlineKind::CodeSpan(_)));

    let source = format!("{}`$` then `done`", "$x ".repeat(60));
    let doc = parse_math(&source);
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(
        nodes.last().unwrap().kind,
        InlineKind::CodeSpan(_)
    ));

    let doc = parse("Render {{ name | replace: \"`\", \"\" }} then `code`.");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(
        nodes[1].kind,
        InlineKind::Extension(InlineExtension::Liquid)
    ));

    let source = format!(
        "Prices: {}see *details* at [rates](/rates).",
        "$5, $10, $20, ".repeat(20)
    );
    let doc = parse_math(&source);
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(
        !nodes
            .iter()
            .any(|node| matches!(node.kind, InlineKind::Recovery(_)))
    );
    assert!(
        nodes
            .iter()
            .any(|node| matches!(node.kind, InlineKind::Emphasis(_)))
    );
    assert!(
        nodes
            .iter()
            .any(|node| matches!(node.kind, InlineKind::Link(_)))
    );

    let source = "[$5](/prices), ".repeat(48);
    let doc = parse_math(&source);
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert_eq!(
        nodes
            .iter()
            .filter(|node| matches!(node.kind, InlineKind::Link(_)))
            .count(),
        48
    );
    assert!(
        !nodes
            .iter()
            .any(|node| matches!(node.kind, InlineKind::Recovery(_)))
    );

    let doc = parse_math("[$5](/prices) then $x$");
    let last = paragraph(&doc, &doc.blocks[0]).last().unwrap();
    assert!(matches!(
        last.kind,
        InlineKind::Extension(InlineExtension::Math { width: 1 })
    ));
    assert_eq!(doc.text(last.span), "$x$");

    let links = (1..=48)
        .map(|n| format!("[Plan ${n}](/plans/{n})"))
        .collect::<Vec<_>>()
        .join(", ");
    for tail in [String::new(), " and further details".repeat(256)] {
        let source = format!("{links}, then calculate $x$.{tail}");
        let doc = parse_math(&source);
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert_eq!(
            nodes
                .iter()
                .filter(|node| matches!(node.kind, InlineKind::Link(_)))
                .count(),
            48
        );
        assert!(nodes.iter().any(|node| matches!(
            node.kind,
            InlineKind::Extension(InlineExtension::Math { width: 1 })
        ) && doc.text(node.span) == "$x$"));
        assert!(
            !nodes
                .iter()
                .any(|node| matches!(node.kind, InlineKind::Recovery(_)))
        );
    }

    let doc = parse_math("[$5](/a) [$x[$y](/b)");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    let InlineKind::Link(id) = nodes[2].kind else {
        panic!()
    };
    let math = &doc.inlines(doc.link(id).children)[0];
    assert!(matches!(
        math.kind,
        InlineKind::Extension(InlineExtension::Math { width: 1 })
    ));
    assert_eq!(doc.text(math.span), "$x[$");

    let doc = parse_math(r"Costs $5 or \$10 with $$x$$.");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(nodes.iter().any(|node| matches!(
        node.kind,
        InlineKind::Extension(InlineExtension::Math { width: 2 })
    )));
}

#[test]
fn extension_link_labels() {
    fn label<'a>(doc: &'a Document<'_>, expected: &str) -> &'a [Inline] {
        let nodes = paragraph(doc, &doc.blocks[0]);
        let InlineKind::Link(id) = nodes[0].kind else {
            panic!()
        };
        let link = doc.link(id);
        let LinkTarget::Inline { destination, .. } = link.target else {
            panic!()
        };
        assert_eq!(doc.text(destination), expected);
        doc.inlines(link.children)
    }

    let doc = parse("[the interval $$[0,1)$$](/intervals)");
    let nodes = label(&doc, "/intervals");
    assert!(matches!(
        nodes[1].kind,
        InlineKind::Extension(InlineExtension::Math { width: 2 })
    ));
    assert_eq!(doc.text(nodes[1].span), "$$[0,1)$$");

    let doc = parse_math("[the interval $(0,1]$](/intervals)");
    let nodes = label(&doc, "/intervals");
    assert!(matches!(
        nodes[1].kind,
        InlineKind::Extension(InlineExtension::Math { width: 1 })
    ));
    assert_eq!(doc.text(nodes[1].span), "$(0,1]$");

    let doc = parse_math("[$[0,1)$ costs $5](/prices) then $x$");
    let nodes = label(&doc, "/prices");
    assert!(matches!(
        nodes[0].kind,
        InlineKind::Extension(InlineExtension::Math { width: 1 })
    ));
    assert_eq!(doc.text(nodes[1].span), " costs $5");
    assert!(matches!(
        paragraph(&doc, &doc.blocks[0]).last().unwrap().kind,
        InlineKind::Extension(InlineExtension::Math { width: 1 })
    ));

    let doc = parse_math("[Basic $5][PRICING] or use $n$ seats.\n\n[pricing]: /prices");
    let nodes = paragraph(&doc, &doc.blocks[0]);
    let InlineKind::Link(id) = nodes[0].kind else {
        panic!()
    };
    let link = doc.link(id);
    let LinkTarget::Reference {
        identifier,
        kind: ReferenceKind::Full,
        ..
    } = link.target
    else {
        panic!()
    };
    let definition = doc.reference_definition(identifier).unwrap();
    assert_eq!(doc.text(definition.definition.destination), "/prices");
    assert_eq!(doc.text(link.label), "Basic $5");
    assert!(matches!(
        nodes[2].kind,
        InlineKind::Extension(InlineExtension::Math { width: 1 })
    ));
    assert_eq!(doc.text(nodes[2].span), "$n$");

    for options in [formatter_options(), math_options()] {
        let doc = parse_with_options(r#"[{{ name | replace: "[", "" }}](/guide)"#, options);
        let nodes = label(&doc, "/guide");
        assert!(matches!(
            nodes[0].kind,
            InlineKind::Extension(InlineExtension::Liquid)
        ));
        assert_eq!(doc.text(nodes[0].span), r#"{{ name | replace: "[", "" }}"#);

        let doc = parse_with_options(
            r#"[{% assign name = "](/old)" %}{{ name }}](/guide)"#,
            options,
        );
        let nodes = label(&doc, "/guide");
        assert_eq!(nodes.len(), 2);
        assert!(
            nodes
                .iter()
                .all(|node| matches!(node.kind, InlineKind::Extension(InlineExtension::Liquid)))
        );

        let doc = parse_with_options("[{{ name](/guide)", options);
        let nodes = label(&doc, "/guide");
        assert!(matches!(nodes[0].kind, InlineKind::Text));
    }
}

#[test]
fn recovery() {
    let short_input = ParseOptions {
        limits: Limits {
            max_input_bytes: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let doc = parse_with_options("\u{feff}text\r\n", short_input);
    assert_eq!(doc.text(doc.blocks[0].span()), doc.source());

    let limited = ParseOptions {
        limits: Limits {
            max_inline_steps: Some(22),
            ..Default::default()
        },
        ..with_extensions(Extensions {
            autolink_literals: true,
            ..Default::default()
        })
    };

    let doc = parse_with_options("https://example.org/日本", limited);
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(nodes[0].kind, InlineKind::Text));
    assert!(matches!(
        nodes[1].kind,
        InlineKind::Recovery(RecoveryReason::InlineWork)
    ));

    let doc = parse_with_options("editor@markdown.example.org", limited);
    let nodes = paragraph(&doc, &doc.blocks[0]);
    assert!(matches!(
        nodes.last().unwrap().kind,
        InlineKind::Recovery(RecoveryReason::InlineWork)
    ));

    let doc = parse_with_options(
        "é一",
        ParseOptions {
            limits: Limits {
                max_inline_steps: Some(1),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let root = doc.syntax();
    let recovered = root
        .descendants()
        .find(|n| n.kind == SyntaxKind::Recovery(RecoveryReason::InlineWork))
        .unwrap();
    assert_eq!(doc.text(recovered.span), "一");

    let doc = parse("~~~guest\n**untouched\n  [unterminated(");
    assert!(fence(&doc.blocks[0]).closing.is_none());
    assert_eq!(
        fence(&doc.blocks[0]).code.value(doc.source),
        "**untouched\n  [unterminated("
    );

    let source = format!("{}x\n", "> ".repeat(4096));
    let doc = parse(&source);
    let mut block = &doc.blocks[0];
    while let BlockKind::BlockQuote(children) = &block.kind {
        block = &children[0];
    }
    assert!(matches!(
        block.kind,
        BlockKind::Recovery(RecoveryReason::Nesting)
    ));

    let source = format!(
        "{}text\n> more\nlast",
        "> ".repeat(ParseOptions::default().limits.max_nesting + 2)
    );
    let doc = parse(&source);
    let tree = doc.syntax();
    let recovered = tree
        .descendants()
        .find(|node| node.kind == SyntaxKind::Recovery(RecoveryReason::Nesting))
        .unwrap();
    assert_eq!(doc.text(recovered.span), "> > text\n> more\nlast");
}
