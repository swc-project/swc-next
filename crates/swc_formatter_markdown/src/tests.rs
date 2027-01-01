use std::cell::Cell;

use crate::document::{
    BlockExtension, BlockKind, Document, parse_document as parse,
    parse_document_with_options as parse_with_options,
};
use swc_next_formatter_core::{Doc, IndentStyle, LineEnding, PrintOptions, Writer};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedError, EmbeddedErrorKind,
    EmbeddedOptions, FallbackReason, FormatContext, FormatSession, InputKind, TextRequest,
};
use swc_next_markdown_parser::{
    BlockMath, Dialect, Extensions, FrontMatterStyle, Inline, InlineKind, InlineMath, Limits,
    ParseOptions, Strikethrough,
};

use crate::{MarkdownDocumentProducer, ProseWrap, SyntaxOptions, ast_to_writer, plugin_document};

fn format(source: &str, layout: PrintOptions, syntax: SyntaxOptions) -> String {
    let session = FormatSession::new(layout);
    let produced = session
        .produce(&MarkdownDocumentProducer, source, &syntax)
        .unwrap();
    let from_ast =
        format_ast_with_layout(&syntax.parse(source), session.context(), syntax, layout).unwrap();
    let result = produced.print(layout);
    assert_eq!(from_ast, result);
    let repeated = session
        .produce(&MarkdownDocumentProducer, &result, &syntax)
        .unwrap();
    assert_eq!(repeated.print(layout), result);
    result
}

fn format_ast<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<String, EmbeddedError> {
    format_ast_with_layout(document, context, syntax, PrintOptions::default())
}

fn format_ast_with_layout<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
    layout: PrintOptions,
) -> Result<String, EmbeddedError> {
    let writer = ast_to_writer(document, context, syntax)?;
    Ok(writer.with_doc(|doc| doc.print(layout)))
}

#[test]
fn range_context() {
    use crate::bridge::{deferred_range_document, deferred_source_range};

    fn check(source: &str, selected: &str, options: SyntaxOptions) -> Vec<crate::EmbeddedBlock> {
        let start = source.find(selected).unwrap() as u32;
        let range = start..start + selected.len() as u32;
        let session = FormatSession::default();
        let context = session.context();
        let ast = options.parse(source);
        let (expected, slots) = deferred_range_document(&ast, range.clone(), context, options)
            .unwrap()
            .unwrap();
        let (actual, emitted) = deferred_source_range(source, range, context, options)
            .unwrap()
            .unwrap();
        assert_eq!(actual.source_range(), expected.source_range());
        assert_eq!(
            actual.into_document().encode(),
            expected.into_document().encode()
        );
        let embedded = |slots: Vec<crate::bridge::DeferredBlock<'_>>| {
            slots.into_iter().map(|slot| slot.block).collect::<Vec<_>>()
        };
        let blocks = embedded(emitted);
        assert_eq!(blocks, embedded(slots));
        blocks
    }

    let options = SyntaxOptions::default();
    let source = "---\ntitle: one\n---\n\n# Title\n\nText\n\n***\n\nAfter";
    check(source, "***", options);

    let source = "---\n\n# Title\n\nText\n\n***\n\nAfter";
    check(source, "***", options);

    let source = "Before\n\n1) [x][id]\n\n1. y\n\n     code\n\nAfter\n\n[id]: /u";
    check(source, "y", options);

    let source = "~~~js\na\n~~~\n\n~~~js\nb\n~~~\n\n~~~js\nc\n~~~";
    let blocks = check(source, "b", options);
    assert_eq!(blocks.len(), 1);

    let mut custom = options;
    custom.extensions_mut().tables = false;
    let source = "Before\n\nA|B\n---|---\n1|2\n\nAfter";
    check(source, "1|2", custom);

    custom.extensions_mut().description_lists = true;
    let source = "Before\n\nTerm\n:   definition\n\nAfter";
    check(source, "definition", custom);
}

#[test]
fn blocks() {
    fn assert_list_and_code(source: &str, start: u32, value: &str) {
        let document = parse(source);
        let [list, blank, code] = document.blocks.as_slice() else {
            panic!("expected a list and a sibling code block");
        };
        assert!(matches!(&list.kind, BlockKind::List(list) if list.start() == Some(start)));
        assert!(matches!(blank.kind, BlockKind::Blank));
        assert!(matches!(&code.kind, BlockKind::IndentedCode(code) if code.value(source) == value));
    }

    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();
    let mdx = SyntaxOptions {
        dialect: Dialect::Mdx,
        ..syntax
    };

    let source = "A\n    # Heading\nB\n";
    assert_eq!(format(source, layout, mdx), "A\n\n# Heading\n\nB\n");

    let source = "    Title\n    ===\n";
    assert_eq!(format(source, layout, syntax), source);
    assert_eq!(format(source, layout, mdx), "Title\n===\n");

    let source = "<Note>\n  Steps:\n    1. Start\n    2. Stop\n</Note>\n";
    assert_eq!(
        format(source, layout, mdx),
        "<Note>\nSteps:\n\n1. Start\n2. Stop\n</Note>\n"
    );

    let source = "<Note>\n    First\t  \n    Second\n</Note>\n";
    assert_eq!(
        format(source, layout, mdx),
        "<Note>\nFirst\nSecond\n</Note>\n"
    );

    let source = "<Note>\n    - One\n  </Note>\n";
    assert_eq!(format(source, layout, mdx), "<Note>\n- One\n</Note>\n");

    let source = "          - One\n          - Two\n        {value}\n";
    assert_eq!(
        format(source, layout, mdx),
        "- One\n-        Two\n        {value}\n"
    );

    let source = "    - item\n    -\n      next\n    {value}\n";
    assert_eq!(
        format(source, layout, mdx),
        "- item\n-    next\n    {value}\n"
    );

    let source = "          - One\n          -\n        {value}\n";
    assert_eq!(
        format(source, layout, mdx),
        "-        One\n       -\n        {value}\n"
    );

    let source = "> A\n>     - B\n";
    assert_eq!(format(source, layout, mdx), "> A\n>\n> - B\n");

    let source = "-     A\n  - B\n";
    assert_eq!(format(source, layout, mdx), "- A\n- B\n");

    let source = "#  heading  #\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "# heading\n");

    let source = "#  heading ##   ###\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "# heading ## ###\n");

    let source = "> ## # #\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "# C# #\n";
    assert_eq!(format(source, layout, syntax), "# C#\n");

    let source = "# \\# #\n";
    assert_eq!(format(source, layout, syntax), "# \\#\n");

    let source = "> * first\n>   + nested\n>\n> paragraph\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "> - first\n>   - nested\n>\n> paragraph\n");

    let source = "2. [X]  done\n3. next\n\n4) different\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "2. [x] done\n3. next\n\n4) different\n");

    let source = "<!-- prettier-ignore -->\n* first\n\n- second\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "<!-- prettier-ignore -->\n1) first\n\n1. second\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "* first\n\n- second\n";
    assert_eq!(format(source, layout, syntax), "- first\n\n* second\n");

    let source = "- a\n\n* b\n  ***\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "1. a\n\n1) b\n   ***\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- a\n\n* ---\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- para\n   <div>\n   body\n   </div>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "1. para\n\n    <div>\n    </div>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- para\n  <div>\n  </div>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- para\n<div>\n</div>\n";
    assert_eq!(format(source, layout, syntax), "- para\n\n<div>\n</div>\n");

    let source = "- para\n<span>\n  text\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-    item\n\n    separate code block\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);

    let source = "1.   first\n2.   second\n\n    separate code block\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);

    let source = "   09.    item\n\n         separate code\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    assert_list_and_code(&result, 9, "     separate code");

    let source = "   09.    item\n\n        separate code\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "   9.    item\n\n        separate code\n");
    assert_list_and_code(&result, 9, "    separate code");

    let source = "   10.    item\n\n         separate code\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    assert_list_and_code(&result, 10, "     separate code");

    let source = "   09.     inner code\n\n      separate code\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    assert_list_and_code(&result, 9, "  separate code");

    let source = "   -     inner code block\n\n    separate code block\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);

    let source = "   -\n\n    separate code block\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "-\n\n    separate code block\n");

    let source = "1. a\n\n-\n\n    separate code block\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- # Parent\n     -\n      code\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "$$$$ formula\n$$\nx\n$$$$\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "$$$ formula\n$$\nx\n$$$\n");

    let source = "$$\n   \n$$\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "$$\n$$\n");
}

#[test]
fn list_indentation() {
    let defaults = PrintOptions::default();
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: 4.try_into().unwrap(),
        ..defaults
    };
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..defaults
    };
    let syntax = SyntaxOptions::default();
    let encode = |source: &str, layout| {
        FormatSession::new(layout)
            .produce(&MarkdownDocumentProducer, source, &syntax)
            .unwrap()
            .encode()
    };
    let session = FormatSession::default();
    let reprint = |source: &str, bytes: &[u8], layout| {
        assert_eq!(encode(source, layout), bytes);
        Doc::decode(session.allocator(), bytes)
            .unwrap()
            .print(layout)
    };

    let source = "- parent\n  - child\n";
    let bytes = encode(source, defaults);
    assert_eq!(reprint(source, &bytes, tabs), "- parent\n    - child\n");
    assert_eq!(reprint(source, &bytes, zero), source);

    let source = "1.  first\n2.  second\n";
    let bytes = encode(source, tabs);
    assert_eq!(reprint(source, &bytes, defaults), source);
    assert_eq!(reprint(source, &bytes, zero), "1. first\n2. second\n");

    let wide = PrintOptions {
        indent_width: 7.try_into().unwrap(),
        ..tabs
    };
    let source = "9.  first\n10. second\n    - child\n";
    let bytes = encode(source, defaults);
    assert_eq!(
        reprint(source, &bytes, zero),
        "9. first\n10. second\n    - child\n"
    );
    assert_eq!(
        reprint(source, &bytes, wide),
        "9. first\n10. second\n       - child\n"
    );

    let source = "1.   parent\n     - child\n\n    code\n";
    let bytes = encode(source, defaults);
    assert_eq!(reprint(source, &bytes, zero), source);
    assert_eq!(
        reprint(source, &bytes, wide),
        "1.   parent\n       - child\n\n    code\n"
    );
}

#[test]
fn list_items() {
    let layout = PrintOptions::default();
    let wider = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..layout
    };
    let syntax = SyntaxOptions::default();

    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..layout
    };
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..layout
    };
    let source = "- > First\n  > Second\n";
    for options in [tabs, zero] {
        assert_eq!(format(source, options, syntax), source);
    }

    let source = "- <!-- prettier-ignore -->\n  > a\n  >\n  b\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-   <!-- prettier-ignore -->\n\n\t\t<sample>\n\t\t\tbody\n";
    assert_eq!(
        format(source, layout, syntax),
        "- <!-- prettier-ignore -->\n\n      <sample>\n      \tbody\n"
    );

    let source = "- <!-- prettier-ignore -->\n  - a\n\n  - b\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- > a\n  >\n  b\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- - > quote\n    >\n  outside\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- > quote\n  >\n  # Heading\n";
    assert_eq!(format(source, layout, syntax), "- > quote\n  # Heading\n");

    let source = "- > # Heading\n  >\n  outside\n";
    assert_eq!(format(source, layout, syntax), "- > # Heading\n  outside\n");

    let source = "- > quote\n  >\n  Heading\n  ===\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- > {% include note.html %}\n  >\n  outside\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- para\n  - a\n\n  1. x\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- para\n\n  - a\n\n  1. x\n";
    assert_eq!(format(source, layout, syntax), "- para\n\n  - a\n  1. x\n");

    let source = "- para\n  - a\n\n  1. x\n\n  tail\n";
    assert_eq!(
        format(source, layout, syntax),
        "- para\n  - a\n  1. x\n\n  tail\n"
    );

    let source = "- first\n\n- para\n  - a\n\n  1. x\n";
    assert_eq!(
        format(source, layout, syntax),
        "- first\n\n- para\n  - a\n  1. x\n"
    );

    let source = "- para\n  - a\n\n  1. x\n- next\n";
    let formatted = format(source, layout, syntax);
    assert_eq!(formatted, "- para\n  - a\n  1. x\n\n- next\n");
    assert_eq!(format(&formatted, layout, syntax), formatted);

    let source = "- First\n  <!-- prettier-ignore -->\n\n  Second   paragraph\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-\n    {% include\n  sidebar.html %}\n";
    assert_eq!(
        format(source, layout, syntax),
        "- {% include\n  sidebar.html %}\n"
    );

    let source = "- Install\n    - run bundle\n    {% include note.html %}\n";
    assert_eq!(
        format(source, layout, syntax),
        "- Install\n  - run bundle\n  {% include note.html %}\n"
    );

    let source = "-\n   {{ site.title\n    | escape }}\n";
    assert_eq!(
        format(source, layout, syntax),
        "- {{ site.title\n    | escape }}\n"
    );

    let source = "10)  Read this\n\n     \t{% include note.html %}\n";
    assert_eq!(
        format(source, layout, syntax),
        "10. Read this\n\n    {% include note.html %}\n"
    );

    let source = "-\n   > [!NOTE]\n  > Read this.\n";
    assert_eq!(format(source, layout, with_alerts(syntax)), source);

    let source = "1. - a\n2. - b\n3. done\n";
    assert_eq!(format(source, wider, syntax), "1.  - a\n2.  - b\n3. done\n");

    let aligned = PrintOptions {
        indent_width: 5.try_into().unwrap(),
        ..layout
    };
    let source = "1.  - a\n2.  - b\n3.  done\n";
    assert_eq!(
        format(source, aligned, syntax),
        "1.   - a\n2.   - b\n3.   done\n"
    );

    let narrow = PrintOptions {
        indent_width: 3.try_into().unwrap(),
        ..layout
    };
    let source = "8.  a\n9. - b\n10. end\n";
    assert_eq!(format(source, narrow, syntax), "8. a\n9. - b\n10.   end\n");

    let source = "98. a\n99. b\n100. c\n";
    assert_eq!(format(source, layout, syntax), "98. a\n99. b\n100.  c\n");

    let source = "1.  - a\n2. b\n";
    assert_eq!(format(source, layout, syntax), "1.  - a\n2.  b\n");

    let source = "1. - a\n2. b\n";
    assert_eq!(format(source, wider, syntax), "1.  - a\n2. b\n");

    let source = " 1. a\n 2. b\n";
    assert_eq!(format(source, layout, syntax), "1.  a\n2.  b\n");

    let source = "- parent\n   1. child\n   2. next\n";
    assert_eq!(
        format(source, layout, syntax),
        "- parent\n  1.  child\n  2.  next\n"
    );

    let source = "1. [x]\n   task\n";
    assert_eq!(format(source, layout, syntax), "1. [x] task\n");

    for newline in ["\n", "\r\n", "\r"] {
        let source = format!("1.{newline}\ttext{newline}");
        assert_eq!(format(&source, layout, syntax), "1.  text\n");

        let source = format!("> 1.{newline}>    text{newline}");
        assert_eq!(format(&source, layout, syntax), "> 1. text\n");
    }

    let source = "1.    - item\n2. 9.  text\n";
    assert_eq!(format(source, wider, syntax), "1.  - item\n2.  9. text\n");

    let source = "1.    - item\n2. 9.  text\n3. more\n";
    assert_eq!(
        format(source, wider, syntax),
        "1.  - item\n2.  9.  text\n3.  more\n"
    );

    let source = "1.\n   1.  Setup\n";
    assert_eq!(format(source, wider, syntax), "1.  1. Setup\n");

    let source = "-\n  [ ] Install.\n-\n  [x] Configure.\n";
    assert_eq!(
        format(source, layout, syntax),
        "- [ ] Install.\n- [x] Configure.\n"
    );

    let source = "- [ ] The page is called\n{{ site.title\n| escape }} in the navigation.";
    assert_eq!(
        format(source, layout, syntax),
        "- [ ] The page is called\n      {{ site.title\n  | escape }} in the navigation.\n"
    );

    for layout in [layout, wider] {
        let source = "- [x] read `a\n    b`\n  and more\n";
        assert_eq!(
            format(source, layout, syntax),
            "- [x] read `a\n    b`\n      and more\n"
        );

        let source = "- [ ] see [`a\n  b`\n  documentation](url)\n";
        assert_eq!(
            format(source, layout, syntax),
            "- [ ] see [`a\n  b`\n      documentation](url)\n"
        );

        let source = "- item\n\n  {% include foo.html %}\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "-   item\n\n  {{ value }}\n";
        assert_eq!(format(source, layout, syntax), "-  item\n\n  {{ value }}\n");
    }

    let source = "> 1. First\n>\n>    Read `left\n>    right`.\n";
    assert_eq!(
        format(source, wider, syntax),
        "> 1. First\n>\n>     Read `left\n>    right`.\n"
    );

    let source = "- text\n\n  [a]: /url \"multi\n    line title\"\n";
    assert_eq!(
        format(source, wider, syntax),
        "- text\n\n    [a]: /url \"multi\n    line title\"\n"
    );

    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..syntax
        };
        let source = "- a\n  > q\n\n- b\n  > r\n";
        assert_eq!(
            format(source, layout, syntax),
            "- a\n\n  > q\n\n- b\n  > r\n"
        );
    }
}

#[test]
fn list_code() {
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();

    let source = "*     ---\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "- ```\n  ---\n  ```\n");

    let source = "1.  Build\n2.  \tmake\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "1.  Build\n2.  ```\n     make\n    ```\n");

    let source = "1.  Build\n2.     make\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- 1.     make\n  2.   Install\n\n      make test\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- 001.     make\n\n      make test\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-\n    1.     make\n\n      make test\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-    Build\n\n  +    Install\n\n      run\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "-  Build\n\n  *    Install\n\n      run\n");
    let document = parse(&result);
    let [build, _, install, _, code] = document.blocks.as_slice() else {
        panic!("expected two lists followed by code");
    };
    assert!(matches!(build.kind, BlockKind::List(_)));
    assert!(matches!(install.kind, BlockKind::List(_)));
    assert!(matches!(&code.kind, BlockKind::IndentedCode(code) if code.value(&result) == "  run"));

    let source = "- > Build\n  >\n    \tmake\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "- > Build\n  ```\n    make\n  ```\n");

    let source = "1.    Build\n\n \tmake\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "1.  Build\n\n```\nmake\n```\n");

    let wider = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..layout
    };
    let source = "- Build\n\n    \tmake\n";
    let result = format(source, wider, syntax);
    assert_eq!(result, "- Build\n\n    ```\n      make\n    ```\n");
}

#[test]
fn list_markers() {
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();

    let source = "999999999. a\n2. b\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "999999999. a\n999999999. b\n");

    let source = "-\n  -\n    -\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "- - *\n");

    let source = "> + - -\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "> - - *\n");

    let source = "1. + - -\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "1. - - *\n");

    let source = "- - +\n    + Add an example\n    - Review the draft\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result,
        "- - *\n    * Add an example\n    - Review the draft\n"
    );

    let wide = PrintOptions {
        indent_width: 8.try_into().unwrap(),
        ..layout
    };
    let source = "- - child\n  + sibling\n";
    let result = format(source, wide, syntax);
    assert_eq!(result, "-    - child\n     * sibling\n");

    let source = "- Notes\n\n+ - -\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "- Notes\n\n* - -\n");

    let source = "- - - Example\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);

    let narrow = PrintOptions {
        line_width: 6,
        ..layout
    };
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..syntax
        };

        let source = "* a\n* --\n* b\n";
        let result = format(source, layout, syntax);
        assert_eq!(result, "- a\n- \\--\n- b\n");

        let source = "- a\n\n+ **\n";
        let result = format(source, layout, syntax);
        assert_eq!(result, "- a\n\n* \\**\n");

        let source = "* -- item\n";
        let result = format(source, narrow, syntax);
        assert_eq!(result, "- -- item\n");

        let source = "- [  ] Review  the draft\n";
        let result = format(source, layout, syntax);
        assert_eq!(result, "- [  ] Review the draft\n");
        let document = parse(&result);
        let BlockKind::List(list) = &document.blocks[0].kind else {
            panic!("expected a list");
        };
        assert!(list.items[0].task.is_none());

        let source = "1. [ \t ] Count\n";
        let result = format(source, narrow, syntax);
        assert!(result.starts_with("1. [ \t ]"));

        let source = "- [ ] --\n- [X] Text\n";
        let result = format(source, layout, syntax);
        assert_eq!(result, "- [ ] --\n- [x] Text\n");
    }
}

#[test]
fn list_html() {
    use crate::document::Block;

    fn quoted(blocks: &[Block]) -> &[Block] {
        let [
            Block {
                kind: BlockKind::BlockQuote(children),
                ..
            },
        ] = blocks
        else {
            panic!("expected a block quote");
        };
        children
    }

    fn item(blocks: &[Block]) -> &[Block] {
        let [
            Block {
                kind: BlockKind::List(list),
                ..
            },
        ] = blocks
        else {
            panic!("expected a list");
        };
        let [item] = list.items.as_slice() else {
            panic!("expected one list item");
        };
        &item.blocks
    }

    fn after_html(blocks: &[Block]) -> &[Block] {
        let [paragraph, html, rest @ ..] = blocks else {
            panic!("expected a paragraph followed by HTML");
        };
        assert!(matches!(paragraph.kind, BlockKind::Paragraph(_)));
        assert!(matches!(html.kind, BlockKind::Html));
        rest
    }

    let source = "> - x\n>\n>   <!--\n>   a\n>\n>   b\n>   -->\n";
    assert_eq!(preserve(source), source);

    let layout = PrintOptions::default();
    let wider = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..layout
    };
    let syntax = SyntaxOptions::default();

    let source = "> 1. Install\n     <div>Note</div>\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "> 1. Install <div>Note</div>\n");

    let source = "> 1. Read this\n>    <pre>\n>    Example\n>    </pre>\n>    Continue\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    let document = parse(&result);
    let [continuation] = after_html(item(quoted(&document.blocks))) else {
        panic!("expected a paragraph after the HTML");
    };
    assert!(matches!(continuation.kind, BlockKind::Paragraph(_)));
    assert_eq!(document.text(continuation.span()), "Continue");

    for layout in [layout, wider] {
        let source = "- -  Install\n\n    <div>Note</div>\n";
        let result = format(source, layout, syntax);
        let document = parse(&result);
        let [nested, blank, html] = item(&document.blocks) else {
            panic!("expected HTML after the nested list");
        };
        let [paragraph] = item(std::slice::from_ref(nested)) else {
            panic!("expected a paragraph in the nested item");
        };
        assert!(matches!(paragraph.kind, BlockKind::Paragraph(_)));
        assert!(matches!(blank.kind, BlockKind::Blank));
        assert!(matches!(html.kind, BlockKind::Html));
        assert_eq!(html.logical_text(&result, html.span()), "  <div>Note</div>");
    }

    let source = "-  Read this\n  <span>\n     text\n     </span>\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    assert!(after_html(item(&parse(&result).blocks)).is_empty());

    let source = "1. Intro\n   1. See\n   <span>\n   ---\n";
    assert_eq!(format(source, wider, syntax), source);

    let source = "- See\n  > Note\n  <a>\n";
    assert_eq!(format(source, wider, syntax), source);

    let source = "4. Item\n<span>\n2. Label\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "1. Intro\n<img>\n2. Title\n\n   Now   *check*.\n\n5. Next\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result,
        "1. Intro\n<img>\n2. Title\n\n   Now _check_.\n\n5. Next\n"
    );
    assert_eq!(format(&result, layout, syntax), result);

    let source = "1. Intro\n<img>\n2. Title\n\n    Code   *body*.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "1. Intro\n   <source>\n4. Text   *body*.\n";
    assert_eq!(
        format(source, layout, syntax),
        "1. Intro\n   <source>\n2. Text _body_.\n"
    );

    let source = "- [docs]: /api\n <span>\n  See *this*\n  </span>\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    let document = parse(&result);
    let [definition, html] = item(&document.blocks) else {
        panic!("expected a definition followed by HTML");
    };
    assert!(matches!(definition.kind, BlockKind::Definition(_)));
    assert!(matches!(html.kind, BlockKind::Html));

    let source = "> - [docs]: /api\n   <img src=\"logo.png\">\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);

    let source = "> [x]: /docs\n<img src=\"photo.jpg\">\nCaption.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "> [!NOTE]\n> - Note\n<img>\n#  Title\n";
    assert_eq!(format(source, layout, with_alerts(syntax)), source);

    let source = "> - [x]: /docs\n>   ===\n  <img src=\"photo.jpg\">\n*Caption*.\n";
    assert_eq!(format(source, wider, syntax), source);

    let source = "1) [a]: /x\n<img>\n3)  *Second*\n7) Third\n\n9)  Again\n12) Last\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result,
        "1) [a]: /x\n<img>\n3)  *Second*\n7) Third\n\n9) Again\n10) Last\n"
    );

    let source = "> - Note\n> <span>\n> *text*\n>\n> #  Title\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "> - Note\n> <span>\n> *text*\n>\n> # Title\n");

    let source = "+ First\n- Next\n<img>\n- Last\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "+ First\n\n- Next\n<img>\n- Last\n");

    let source = "-  [docs]: /api\n  <br>\n\n- Next\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);

    let source = "> -\tpara\n   \t<div>Note</div>\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "> - para <div>Note</div>\n");

    let source = "1.  one\n2.  two\n\n  <div>Note</div>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-\n   <pre>\n   note\n   </pre>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "-\n   <div>\n\n   paragraph\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "-\n   <div>\n\n  paragraph\n");
    let document = parse(&result);
    let mut children = item(&document.blocks)
        .iter()
        .filter(|block| !matches!(block.kind, BlockKind::Blank));
    assert!(matches!(
        children.next().map(|block| &block.kind),
        Some(BlockKind::Html)
    ));
    assert!(matches!(
        children.next().map(|block| &block.kind),
        Some(BlockKind::Paragraph(_))
    ));
    assert!(children.next().is_none());
}

#[test]
fn footnotes() {
    fn continuation<'a>(document: &'a Document<'_>) -> &'a Inline {
        let [footnote] = document.blocks.as_slice() else {
            panic!("expected one footnote");
        };
        let BlockKind::Extension(BlockExtension::Footnote { blocks, .. }) = &footnote.kind else {
            panic!("expected a footnote definition");
        };
        let [paragraph] = blocks.as_slice() else {
            panic!("expected one paragraph");
        };
        let BlockKind::Paragraph(children) = &paragraph.kind else {
            panic!("expected a paragraph");
        };
        let [_, hard_break, next] = document.inlines(*children) else {
            panic!("expected text on both sides of a hard break");
        };
        assert!(matches!(hard_break.kind, InlineKind::HardBreak));
        next
    }

    let layout = PrintOptions::default();
    let syntax = SyntaxOptions {
        prose_wrap: ProseWrap::Never,
        ..SyntaxOptions::default()
    };

    let source = "[^n]: first  \n    2. second\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    let document = parse(&result);
    let next = continuation(&document);
    assert!(matches!(next.kind, InlineKind::Text));
    assert_eq!(document.text(next.span), "2. second");

    let source = "[^n]: first  \n    <span>\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, source);
    let document = parse(&result);
    let next = continuation(&document);
    assert!(matches!(next.kind, InlineKind::Html));
    assert_eq!(document.text(next.span), "<span>");

    let source = "[^n]: first\n    2. second\n";
    assert_eq!(format(source, layout, syntax), "[^n]: first 2. second\n");

    let source = "[^café]: -\tItem\n      > Quote\n";
    assert_eq!(
        format(source, layout, syntax),
        "[^café]: - Item\n\n    > Quote\n"
    );

    let narrow = PrintOptions {
        line_width: 12,
        ..layout
    };
    let preserve = SyntaxOptions::default();
    let source = "[^n]: [abcdef](\n/u)\n";
    assert_eq!(format(source, narrow, preserve), "[^n]: [abcdef](/u)\n");

    let source = "[^n]: [abcdef](\n/u)\nnext\n";
    assert_eq!(
        format(source, narrow, preserve),
        "[^n]:\n    [abcdef](/u)\n    next\n"
    );

    let source = "[^n]: [a](/u\n    \"long title\")\n";
    assert_eq!(
        format(source, narrow, preserve),
        "[^n]: [a](/u \"long title\")\n"
    );

    let wider = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..layout
    };
    let source = "- Notes\n\n  [^n]: Read `a\n      b`.\n";
    let result = format(source, wider, preserve);
    assert_eq!(result, "- Notes\n\n    [^n]:\n      Read `a\n      b`.\n");

    let source = "> [^1]: a   b\n>\n>     c    d\n>     \n>     e   f\n";
    let result = format(source, layout, preserve);
    assert_eq!(result, "> [^1]: a b\n>\n>     c d\n>     \n>     e f\n");

    let source = "- [^n]: first   paragraph\n  \n      second   paragraph\n";
    let result = format(source, layout, preserve);
    assert_eq!(
        result,
        "- [^n]: first paragraph\n\n      second paragraph\n"
    );

    let source = "> - More[^1]\n>\n>     [^1]: first\n>\n>       second\n";
    assert_eq!(format(source, wider, preserve), source);

    let source = "> - More[^1]\n>\n>     [^1]: first\n>    \n>       second\n";
    assert_eq!(format(source, wider, preserve), source);
}

#[test]
fn definition_paragraphs() {
    let source = "[ref]: /manual\n1.\n2. more\n===\n";
    assert_eq!(preserve(source), source);

    let source = "[ref]: /manual\n<hi>\n2. more\n===\n";
    assert_eq!(preserve(source), source);

    let source = "[ref]: /manual\n    # title\n2. more\n===\n";
    assert_eq!(preserve(source), source);

    let source = "[ref]: /manual\ntitle\n===\n";
    assert_eq!(preserve(source), "[ref]: /manual\n\ntitle\n===\n");

    let source = "[ref]: /manual\n  \"Title\"\nGuide\n===\n";
    assert_eq!(preserve(source), "[ref]: /manual \"Title\"\n\nGuide\n===\n");

    let layout = PrintOptions::default();
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..Default::default()
        };
        let source = "[ref]: /manual\n2024. Release notes\n---\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[//]: # \"x\"\n<img src=\"a\"/>\ntext **b**\n";
        let result = format(source, layout, syntax);
        let document = parse(&result);
        let [definition, paragraph] = document.blocks.as_slice() else {
            panic!()
        };
        assert!(matches!(definition.kind, BlockKind::Definition(_)));
        assert!(matches!(paragraph.kind, BlockKind::Paragraph(_)));

        let source = "> [a]: /u\n> <a>\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "> [a]: /u\n> <b>\nCaption.\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[ref]: /manual\n2. Step two\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[ref]: /manual\n1.\ncontinued\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = " > [ref]: /manual\n >  \t# Example\n";
        assert_eq!(
            format(source, layout, syntax),
            "> [ref]: /manual\n>     # Example\n"
        );

        let source = "- Read on.\n\n  [ref]: /manual\n  2) Step two\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "- [docs]: /u\n|-|\nUse `a | b`\n";
        let result = format(source, layout, syntax);
        let document = parse(&result);
        assert!(document.definition("docs").is_some());
        let BlockKind::List(list) = &document.blocks[0].kind else {
            panic!()
        };
        let BlockKind::Paragraph(nodes) = list.items[0].blocks[1].kind else {
            panic!()
        };
        assert!(
            document
                .inlines(nodes)
                .iter()
                .any(|node| matches!(node.kind, InlineKind::CodeSpan(_)))
        );

        let mut descriptions = syntax;
        descriptions.extensions_mut().description_lists = true;
        let source = "[ref]: /url\nTerm\n: definition\n";
        let expected = if prose_wrap == ProseWrap::Preserve {
            source
        } else {
            "[ref]: /url\n\nTerm : definition\n"
        };
        assert_eq!(format(source, layout, descriptions), expected);

        let source = "[ref]: /url\nTerm\n\n: definition\n";
        assert_eq!(format(source, layout, descriptions), source);

        let source = "[ref]: /url\nTerm\n: definition\n---\n";
        let result = format(source, layout, descriptions);
        let document = descriptions.parse(&result);
        assert!(matches!(
            document.blocks.last().unwrap().kind,
            BlockKind::Heading(_)
        ));

        let source = "[a]: /u\ntext\n";
        assert_eq!(format(source, layout, syntax), "[a]: /u\n\ntext\n");
    }
}

#[test]
fn footnote_code() {
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();
    let mdx = SyntaxOptions {
        dialect: Dialect::Mdx,
        ..syntax
    };
    for options in [syntax, mdx] {
        let source = "[^n]:        text   *here*\n";
        assert_eq!(format(source, layout, options), "[^n]: text _here_\n");

        let source = "[^long]:\t\ttext   *here*\n";
        assert_eq!(format(source, layout, options), "[^long]: text _here_\n");
    }

    let source = "[^n]:\n        text   *here*\n";
    assert_eq!(format(source, layout, syntax), source);
    assert_eq!(format(source, layout, mdx), "[^n]: text _here_\n");

    let source = "- text\n  [^n]:\n          note\n";
    assert_eq!(format(source, layout, mdx), "- text\n  [^n]:\n      note\n");

    let source = "    - item[^n]\n      [^n]: first\n          - sub\n";
    assert_eq!(
        format(source, layout, mdx),
        "- item[^n]\n  [^n]: first\n      - sub\n"
    );

    let source = "[^n]:\n        {value}\n";
    assert_eq!(format(source, layout, mdx), source);

    let source = "[^n]:\n        <A> {value}</A>\n";
    assert_eq!(format(source, layout, mdx), source);

    let source = "- text\n      [^n]: note\n      | --- |\n";
    assert_eq!(
        format(source, layout, mdx),
        "- text\n  [^n]: | note |\n      | ---- |\n"
    );

    let source = "Note[^x]\n\n[^x]: Example\n\n    ```text\n    one\n  \n    two\n    ```\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]: One\n  \n    two\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]: First   *part*.\n\t\n    Next   *part*.\n";
    let result = format(source, layout, syntax);
    assert_eq!(result, "[^note]: First _part_.\n\n    Next _part_.\n");
    assert_eq!(format(&result, layout, syntax), result);

    let source = "  - [^n]: First   *part*.\n\n        <pre>\n        a\n      \t\n        b\n        </pre>\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result,
        "- [^n]: First _part_.\n\n      <pre>\n      a\n    \t\n      b\n      </pre>\n"
    );
    assert_eq!(format(&result, layout, syntax), result);

    let source = "> [^note]: One\n>\n>     two\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]:\n    <pre>\n    first\n  \n    second\n    </pre>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]:\n    ```\n      \n    ```\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]:\n    ~~~~unknown\n    first  \n    \t\n    last\n    ~~~~\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result,
        "[^note]:\n    ```unknown\n    first  \n    \t\n    last\n    ```\n"
    );

    let source = "[^note]:\n        code\n      \n        more\n";
    assert_eq!(
        format(source, layout, syntax),
        "[^note]:\n        code\n\n        more\n"
    );

    let source = "[^note]:\n        code\n          \n        more\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]: Note.\n\n    <pre>\n\n    other </pre>\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- [^note]:\n      ```\n        \n      ```\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]:\n    - ```\n        \n      ```\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "> [^note]:\n>     ```\n>     one\n>     \n>     two\n>     ```\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "> [^note]:\n>     ```\n>       \n>     ```\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[^note]:\n    > ```\n    >   \n    > ```\n";
    assert_eq!(format(source, layout, syntax), source);
}

#[test]
fn prose() {
    fn assert_bracketed_reference(source: &str) {
        use swc_next_markdown_parser::{LinkTarget, ReferenceKind};

        let document = parse(source);
        let inlines = match &document.blocks[0].kind {
            BlockKind::Heading(heading) => document.inlines(heading.children),
            BlockKind::Paragraph(inlines) => document.inlines(*inlines),
            _ => panic!("expected a heading or paragraph"),
        };
        let [open, link, close] = inlines else {
            panic!("expected a link surrounded by literal brackets");
        };
        assert!(matches!(open.kind, InlineKind::Text));
        assert!(matches!(close.kind, InlineKind::Text));
        assert_eq!(document.text(open.span), "[");
        assert_eq!(document.text(close.span), "]");
        let InlineKind::Link(link) = &link.kind else {
            panic!("expected a link");
        };
        let LinkTarget::Reference {
            kind: ReferenceKind::Shortcut,
            identifier,
            ..
        } = &document.link(*link).target
        else {
            panic!("expected a shortcut reference");
        };
        let definition = document.reference_definition(*identifier).unwrap();
        assert_eq!(document.text(definition.definition.destination), "target");
    }

    let layout = PrintOptions {
        line_width: 12,
        ..PrintOptions::default()
    };
    let preserve = SyntaxOptions::default();
    let always = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..preserve
    };
    let never = SyntaxOptions {
        prose_wrap: ProseWrap::Never,
        ..preserve
    };

    for syntax in [preserve, always, never] {
        let source = "\n\n\u{feff}# Heading";
        let result = format(source, layout, syntax);
        assert_eq!(result, "\n\u{feff}# Heading\n");
        assert!(matches!(
            parse(&result).blocks[1].kind,
            BlockKind::Paragraph(_)
        ));

        let source = "\u{feff}\u{feff}Title\n---\n";
        assert_eq!(format(source, layout, syntax), "\n\u{feff}Title\n---\n");

        let source = "\u{feff}note";
        assert_eq!(format(source, layout, syntax), "note\n");
    }

    let source = "alpha    beta\ngamma delta\n";
    assert_eq!(
        format(source, layout, preserve),
        "alpha beta\ngamma delta\n"
    );

    let source = "今天天气很好。   你好。\n另一句。\n";
    assert_eq!(
        format(source, layout, never),
        "今天天气很好。 你好。\n另一句。\n"
    );

    let source = "<img src=\"logo.svg\"><br>\n<small> Caption text</small>\n";
    assert_eq!(format(source, layout, never), source);

    let source = "note\\\n_ _\n_ more\n";
    assert_eq!(format(source, layout, never), source);

    let source = "alpha beta gamma delta\n";
    assert_eq!(format(source, layout, always), "alpha beta\ngamma delta\n");

    let source = "alpha beta > text\n";
    assert_eq!(format(source, layout, always), "alpha beta >\ntext\n");

    let source = "alpha  \nbeta\\\ngamma\n";
    assert_eq!(format(source, layout, never), source);

    for syntax in [preserve, always, never] {
        let source = "first line\t  \ncity\n";
        assert_eq!(format(source, layout, syntax), "first line  \ncity\n");
    }

    let source = "alpha\\ \nbeta\n";
    assert_eq!(format(source, layout, preserve), source);

    let source = "foo\n    # bar\n";
    for syntax in [preserve, always, never] {
        assert_eq!(format(source, layout, syntax), "foo # bar\n");
    }

    let source = "> foo  \n>     1. item\n";
    for syntax in [preserve, always, never] {
        assert_eq!(format(source, layout, syntax), source);
    }

    let source = "foo\\\n    | --- |\n";
    assert_eq!(format(source, layout, preserve), source);

    let wide = PrintOptions::default();
    let mut plain = never;
    plain.extensions_mut().wiki_links = false;
    let source = "[[hello\nworld]]\n\n[hello world]: target\n";
    assert_eq!(
        format(source, wide, plain),
        "[[hello world]]\n\n[hello world]: target\n"
    );

    for syntax in [always, never] {
        let source = "[[one\ntwo]]\n==\n";
        assert_eq!(format(source, wide, syntax), source);

        let source = "[[one\ntwo]]\n";
        assert_eq!(format(source, wide, syntax), source);

        let source = "[[one two]]\n==\n";
        assert_eq!(format(source, wide, syntax), source);

        let source = "one\ntwo\n==\n";
        assert_eq!(format(source, wide, syntax), "one two\n==\n");
    }

    for syntax in [preserve, always, never] {
        let source = "[[release notes\n    # *Highlights*]]\n";
        let result = format(source, wide, syntax);
        assert_eq!(result, "[[release notes\n    # _Highlights_]]\n");

        let source = "[[hello\nworld]]\n==\n\n[hello world]: target\n";
        let result = format(source, wide, syntax);
        assert_bracketed_reference(&result);
        assert_eq!(result, source);

        let source = "[[hello\nworld]]\n\n[hello world]: target\n";
        let result = format(source, wide, syntax);
        assert_bracketed_reference(&result);
        assert_eq!(result, source);

        let source = "> - [[hello\n>   world]]\n\n[hello world]: target\n";
        assert_eq!(format(source, wide, syntax), source);

        let source = "[[hello\nworld\\]]\n\n[hello world\\]]: target\n";
        assert_eq!(format(source, wide, syntax), source);

        let source = "[[hello\nworld\\]\n]]\n\n[hello world\\]]: target\n";
        let folded = "[[hello world\\] ]]\n\n[hello world\\]]: target\n";
        let expected = if syntax == preserve { source } else { folded };
        assert_eq!(format(source, wide, syntax), expected);

        let source = "\\[[hello\nworld]]\n\n[hello world]: target\n";
        let folded = "\\[[hello world]]\n\n[hello world]: target\n";
        let expected = if syntax == preserve { source } else { folded };
        assert_eq!(format(source, wide, syntax), expected);

        let source = "\\[[hello\nworld][ref]]\n\n[ref]: target\n";
        let folded = "\\[[hello world][ref]]\n\n[ref]: target\n";
        let expected = if syntax == preserve { source } else { folded };
        assert_eq!(format(source, wide, syntax), expected);

        let source = "[ [hello\nworld]]\n\n[hello world]: target\n";
        let folded = "[ [hello world]]\n\n[hello world]: target\n";
        let expected = if syntax == preserve { source } else { folded };
        assert_eq!(format(source, wide, syntax), expected);

        let source = "\\ [[hello\nworld]]\n\n[hello world]: target\n";
        assert_eq!(format(source, wide, syntax), source);
    }
}

fn preserve(source: &str) -> String {
    use swc_next_markdown_parser::{EventKind, SyntaxKind, span_text};

    fn contents(source: &str) -> (Vec<EventKind>, Vec<&str>) {
        let mut events = Vec::new();
        let mut words = Vec::new();
        swc_next_markdown_parser::parse(
            source,
            SyntaxOptions::default().parse_options(),
            swc_next_markdown_parser::events(|event| match event.kind {
                EventKind::Token(SyntaxKind::Text) => {
                    words.extend(span_text(source, event.span).split_ascii_whitespace())
                }
                EventKind::Token(SyntaxKind::Escape) => {
                    words.push(&span_text(source, event.span)[1..])
                }
                EventKind::Token(SyntaxKind::SoftBreak | SyntaxKind::Blank) => {}
                kind => events.push(kind),
            }),
        );
        (events, words)
    }

    let result = format(source, PrintOptions::default(), SyntaxOptions::default());
    assert_eq!(contents(&result), contents(source));
    result
}

#[test]
fn paragraph_continuations() {
    let source = "created in\n1991.\n";
    assert_eq!(preserve(source), "created in 1991.\n");

    let source = "released Dec 6,\n2018) for details.\n";
    assert_eq!(preserve(source), "released Dec 6, 2018) for details.\n");

    let source = "word\n2. more\n";
    assert_eq!(preserve(source), "word 2. more\n");

    let source = "word\n+\n";
    assert_eq!(preserve(source), "word +\n");

    let source = "word\n*\n";
    assert_eq!(preserve(source), "word *\n");

    let source = "word\n1.\n";
    assert_eq!(preserve(source), "word 1.\n");

    let source = "word\n12)\n";
    assert_eq!(preserve(source), "word 12)\n");

    let source = "See\n    2.\t**more**\n";
    assert_eq!(preserve(source), "See 2. **more**\n");

    let source = "- created in\n  1991.\n";
    assert_eq!(preserve(source), "- created in 1991.\n");

    let source = "> see\n> 2) more\n";
    assert_eq!(preserve(source), "> see 2) more\n");

    let source = "first\nsecond\n1.\n2. more\nlast\n";
    assert_eq!(preserve(source), "first\nsecond 1. 2. more\nlast\n");

    let source = "version\n2.0\n";
    assert_eq!(preserve(source), source);

    let source = "(see\n) here\n";
    assert_eq!(preserve(source), source);

    let source = "In\n1999\\. it\n";
    assert_eq!(preserve(source), source);

    let source = "identifier\n123456789. more\n";
    assert_eq!(preserve(source), "identifier 123456789. more\n");

    let source = "identifier\n1234567890. more\n";
    assert_eq!(preserve(source), source);

    let source = "word\n1. item\n";
    assert_eq!(preserve(source), "word\n\n1. item\n");

    let source = "word\n+ item\n";
    assert_eq!(preserve(source), "word\n\n- item\n");

    let source = "word\n-\n";
    assert_eq!(preserve(source), source);

    let source = "word\n2. more\n    -\n";
    assert_eq!(preserve(source), "word 2. more\n\\-\n");

    let source = "word  \n2. more\n";
    assert_eq!(preserve(source), source);

    let source = "word\\\n+\n";
    assert_eq!(preserve(source), source);

    let source = "创建于\n1991.\n";
    assert_eq!(preserve(source), source);

    let source = "かな\n+\n";
    assert_eq!(preserve(source), source);

    let source = "한글\n2. more\n";
    assert_eq!(preserve(source), source);
}

#[test]
fn mdx_paragraphs() {
    let layout = PrintOptions::default();
    let mdx = SyntaxOptions {
        dialect: Dialect::Mdx,
        ..Default::default()
    };

    let narrow = PrintOptions {
        line_width: 18,
        ..layout
    };
    let source = "See version\n01. New entry\n";
    assert_eq!(format(source, layout, mdx), "See version 01. New entry\n");
    let markdown = SyntaxOptions::default();
    assert_eq!(
        format(source, layout, markdown),
        "See version\n\n1. New entry\n"
    );

    let source = "See version\n1) New entry\n";
    assert_eq!(format(source, layout, mdx), "See version\n\n1. New entry\n");

    let source = "See version\n\n01. New entry\n";
    assert_eq!(format(source, layout, mdx), "See version\n\n1. New entry\n");

    let source = "<B /> version one to\n2. new entry\n";
    let result = format(source, narrow, mdx);
    assert_eq!(result, "<B /> version one\nto 2. new entry\n");
    assert!(
        matches!(mdx.parse(&result).blocks.as_slice(), [block] if matches!(block.kind, BlockKind::Paragraph(_)))
    );

    let source = "<B /> version one to\n2. new\n3. more\n";
    assert_eq!(
        format(source, narrow, mdx),
        "<B /> version one\nto 2. new 3. more\n"
    );

    let source = "<B /> version one to\n2. new\nkeep this line\n";
    assert_eq!(
        format(source, narrow, mdx),
        "<B /> version one to 2. new\nkeep this line\n"
    );

    let source = "<B /> version one to\n2. new  \n3. more\n";
    assert_eq!(
        format(source, narrow, mdx),
        "<B /> version one to 2. new  \n3. more\n"
    );

    let source = "<B /> version one to  \n2. new\n";
    assert_eq!(format(source, narrow, mdx), source);

    let source = "<B /> Read [the guide](\nurl) before you start.\n";
    let result = format(source, narrow, mdx);
    assert_eq!(result, "<B /> Read\n[the guide](url)\nbefore you start.\n");

    let source = "- <Button>Go</Button>\nmore\n";
    assert_eq!(
        format(source, layout, mdx),
        "- <Button>Go</Button>\n  more\n"
    );

    let source = "> <Check /> Done\nmore\n";
    assert_eq!(format(source, layout, mdx), "> <Check /> Done\n> more\n");

    let source = "- <Button />\nmore\n";
    assert_eq!(format(source, layout, mdx), "- <Button />\n\nmore\n");

    let source = "- a\n<span>b</span>\n";
    assert_eq!(format(source, layout, mdx), "- a\n  <span>b</span>\n");

    let source = "- [x] Hi\n  <Button>Go</Button>\n";
    assert_eq!(
        format(source, layout, mdx),
        "- [x] Hi\n      <Button>Go</Button>\n"
    );

    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions { prose_wrap, ..mdx };
        let source = "<Notice>\nLabel\n{value}</Notice>\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "- Welcome\n{value} <Icon />\nNext\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "> Welcome\n> {value} <Icon /> {count}\n> Next\n";
        assert_eq!(format(source, layout, syntax), source);
    }

    let reflow = SyntaxOptions {
        prose_wrap: ProseWrap::Never,
        ..mdx
    };
    let source = "Label\n{a} {b}\n";
    assert_eq!(format(source, layout, reflow), "Label {a} {b}\n");

    let source = "Label\n<Icon /> {a} {b}\n";
    assert_eq!(format(source, layout, reflow), "Label <Icon /> {a} {b}\n");

    let source = "Label\n{value} <Icon /> text\n";
    assert_eq!(
        format(source, layout, reflow),
        "Label {value} <Icon /> text\n"
    );

    let wide_indent = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..layout
    };
    let source = "- a\n  {`foo\n    bar`}\n";
    assert_eq!(format(source, wide_indent, mdx), source);

    let source = "> 1. a\n>    {foo}\n";
    assert_eq!(format(source, wide_indent, mdx), source);

    let source = "- a\n  {{ value | upcase }} text\nnext\n";
    let expected = "- a\n  {{ value | upcase }} text\n  next\n";
    assert_eq!(format(source, layout, mdx), expected);

    let mut plain = mdx;
    plain.extensions_mut().liquid = false;
    for syntax in [mdx, plain] {
        let source = "- a\n{{ foo }}\n";
        let document = syntax.parse(source);
        assert!(matches!(
            document.blocks[1].kind,
            BlockKind::Extension(BlockExtension::MdxExpression)
        ));
        assert_eq!(format(source, layout, syntax), source);

        let source = "- a\n{{ foo }} text\n";
        assert_eq!(format(source, layout, syntax), "- a\n  {{ foo }} text\n");
    }
}

#[test]
fn paragraph_boundaries() {
    let layout = PrintOptions::default();
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..Default::default()
        };
        let source = "Current release  \n{{ version }}\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "Video   *title*\n<source src=\"a.mp4\">\nSource   *line*.\n";
        assert_eq!(
            format(source, layout, syntax),
            "Video _title_\n<source src=\"a.mp4\">\nSource   *line*.\n"
        );

        let source = "> Note\n<span>\nSee *this*.\n\nMore.\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "{% include toc.html %}\n***\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "{{ title }}\n---\n";
        assert_eq!(format(source, layout, syntax), source);
    }

    let source = "a | b\n    > more\n--- | ---\n";
    assert_eq!(preserve(source), source);

    let source = "a | b\n    > more\n--- | ---\n===\n";
    assert_eq!(preserve(source), source);

    let source = "word\n2. more\n===\n";
    assert_eq!(preserve(source), source);

    let source = "word  \n*\n2. more\n";
    assert_eq!(preserve(source), source);

    let source = "**\n*\n";
    assert_eq!(preserve(source), source);

    let source = "> **\n> *\n";
    assert_eq!(preserve(source), source);

    let source = "**\n    * *\n2. more\n";
    assert_eq!(preserve(source), source);

    let source = "left | right\n2. more\n--- | ---\n3. next\n";
    assert_eq!(preserve(source), source);

    let source = "left | right\n2. more\n    ***\n--- | ---\n";
    assert_eq!(
        preserve(source),
        "left | right 2. more\n    ***\n--- | ---\n"
    );

    let source = "left | [right\n2. more](url)\n--- | ---\n";
    assert_eq!(preserve(source), source);

    let source = "See [x](<part\n2. more>)\n";
    assert_eq!(preserve(source), source);

    let source = "[x]: <part\n2. more>\n";
    assert_eq!(preserve(source), source);

    let source = "See [[part\n2. more]]\n";
    assert_eq!(preserve(source), source);
}

#[test]
fn nested_list_openings() {
    let source = "- first\n- # Title\n  [a]: /x\n  See [a].\n";
    assert_eq!(preserve(source), source);

    let source = "- first\n- # Title\n  [a]: /x\n\n  See [a].\n";
    assert_eq!(preserve(source), source);

    let source = "- first\n\n  [a]: /x\n- See [a].\n";
    assert_eq!(preserve(source), "- first\n\n  [a]: /x\n\n- See [a].\n");

    let source = "- parent\n  2. child\n  |---|\n\n  [id]: /url\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2. child |\n  | -------- |\n\n  [id]: /url\n"
    );

    let source = "- parent\n  2. | a\n     --- | ---\n     3. more\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2.  | a   |\n  | --- | --- |\n  3.  more\n"
    );

    let source = "- parent\n  2. child\n  |---|\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2. child |\n  | -------- |\n"
    );

    let source = "- parent\n  2. child\n  |---|\n     created in\n     1991.\n  3. one   two\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2. child   |\n  | ---------- |\n  | created in |\n  1991.\n  1992. one two\n"
    );

    let source = "- parent\n  2. child\n  |---|\n\n     next   para\n     1991.\n  3. one   two\n";
    assert_eq!(
        preserve(source),
        "- parent\n\n  | 2. child |\n  | -------- |\n\n  next para 1991. 3. one two\n"
    );

    let source = "- parent\n  2. > hello\n  |---|\n  3. created in\n     1991.\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2. > hello |\n  | ---------- |\n  3. created in 1991.\n"
    );

    let source = "- parent\n  02. `start\n     |---|\n      end`\n  3. next   item\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 02. `start |\n  | ---------- |\n      end`\n  3. next item\n"
    );

    let layout = PrintOptions::default();
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..Default::default()
        };
        let source =
            "- parent\n  2. Key|Val\n     ---|---\n     a|b\n  3. created in\n     1991.\n";
        assert_eq!(
            format(source, layout, syntax),
            "- parent\n  | 2. Key | Val |\n  | ------ | --- |\n  | a      | b   |\n  3. created in 1991.\n"
        );
    }

    let source = "- parent\n  2. Key | Val\n     --- | ---\n  3. next\n\n     > one   two\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2. Key | Val |\n  | ------ | --- |\n  3. next\n\n     > one two\n"
    );

    let source = "- parent\n  2. a|b\n     ---|---\n  3. c|d\n     ---|---\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | 2. a | b   |\n  | ---- | --- |\n  3. | c   | d   |\n     | --- | --- |\n"
    );

    let source = "- parent\n  +\n  |---|\n  2. more\n";
    assert_eq!(
        preserve(source),
        "- parent\n  | +   |\n  | --- |\n  2. more\n"
    );

    let source = "- parent\n  2.\n     |---|\n";
    assert_eq!(preserve(source), "- parent\n  | 2.  |\n  | --- |\n");

    let source = "> - parent\n>   2. [ ] a\n>   |---|\n>      b\n>   3. [X] two   words\n";
    assert_eq!(
        preserve(source),
        "> - parent\n>   | 2. [ ] a |\n>   | -------- |\n>   | b        |\n>   3. [x] two words\n"
    );

    let source = "- parent\n  1. Key | Val\n     --- | ---\n  2. created in\n     1991.\n";
    assert_eq!(
        preserve(source),
        "- parent\n  1. | Key | Val |\n     | --- | --- |\n  2. created in 1991.\n"
    );
}

#[test]
fn prose_wrap_boundaries() {
    fn hard_breaks(source: &str) -> usize {
        let document = parse(source);
        let [block] = document.blocks.as_slice() else {
            panic!("expected one block");
        };
        let BlockKind::Paragraph(inlines) = &block.kind else {
            panic!("expected a paragraph");
        };
        document
            .inlines(*inlines)
            .iter()
            .filter(|node| matches!(node.kind, InlineKind::HardBreak))
            .count()
    }

    let layout = PrintOptions {
        line_width: 6,
        ..PrintOptions::default()
    };
    let syntax = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..SyntaxOptions::default()
    };
    let wrap = |source: &str| {
        let result = format(source, layout, syntax);
        assert_eq!(hard_breaks(&result), hard_breaks(source));
        result
    };

    let source = "a $$b\n$$ cc $e\n";
    assert_eq!(wrap(source), source);

    let source = "a $$b\n  $$ cc $e\n";
    assert_eq!(wrap(source), source);

    let narrow = PrintOptions {
        line_width: 10,
        ..layout
    };
    let source = "- [r]: /x\n  \"Start\" the paragraph here.\n";
    let result = format(source, narrow, syntax);
    assert_eq!(result, "- [r]: /x\n  \"Start\" the\n  paragraph\n  here.\n");

    let source = "- [r]: /x\n  (Read on) for details.\n";
    let result = format(source, narrow, syntax);
    assert_eq!(result, "- [r]: /x\n  (Read\n  on) for\n  details.\n");

    let source = "one alpha\\ beta\n";
    assert_eq!(wrap(source), "one\nalpha\\ beta\n");

    let source = "part #  \nvalue\n";
    assert_eq!(wrap(source), source);

    let source = "lengthy\\\na b c\n";
    assert_eq!(wrap(source), source);

    let source = "https://example.org/docs\\\nnext\n";
    assert_eq!(wrap(source), source);

    let source = "a  \nword word\n";
    assert_eq!(wrap(source), "a  \nword\nword\n");

    let source = "a bcd  \nx y\n";
    assert_eq!(wrap(source), "a\nbcd  \nx y\n");

    let source = "Total  \n= $125.00 due\n";
    assert_eq!(wrap(source), "Total  \n= $125.00\ndue\n");

    let source = "a run:\n    ```sh\n    npm i\n    ```\n";
    assert_eq!(wrap(source), "a run:\n`sh npm i `\n");

    let source = "alpha\\\\ beta\n";
    assert_eq!(wrap(source), "alpha\\\\\nbeta\n");

    let source = "hello <br> world\n";
    assert_eq!(wrap(source), "hello\n<br>\nworld\n");

    let source = "hello <div> world\n";
    assert_eq!(wrap(source), "hello <div>\nworld\n");

    let source = "Logo <picture> <source> <img> </picture> **Next**\n";
    assert_eq!(
        wrap(source),
        "Logo\n<picture> <source>\n<img>\n</picture>\n**Next**\n"
    );

    let source = "*** separator follows\n";
    assert_eq!(wrap(source), "*** separator\nfollows\n");

    let source = "** separator follows\n";
    assert_eq!(wrap(source), "**\nseparator\nfollows\n");

    let source = "``` `long example` ends here\n";
    assert_eq!(wrap(source), "``` `long example`\nends\nhere\n");

    for prose_wrap in [ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..syntax
        };
        let source = "a  \n*\nb\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "**\n**\n";
        assert_eq!(format(source, layout, syntax), source);
    }

    let source = "Intro\n1.\n    > note\n";
    assert_eq!(format(source, layout, SyntaxOptions::default()), source);

    let never = SyntaxOptions {
        prose_wrap: ProseWrap::Never,
        ..syntax
    };
    let source = "word\n2. more\nrest\n";
    assert_eq!(wrap(source), "word 2.\nmore\nrest\n");
    assert_eq!(format(source, layout, never), "word 2. more rest\n");

    let source = "看看 `npm` 说明\n";
    assert_eq!(wrap(source), "看看\n`npm`\n说明\n");

    let source = "看看 npm 说明\n";
    assert_eq!(wrap(source), source);

    let source = "看看 [npm][docs] 说明\n";
    assert_eq!(wrap(source), source);

    let source = "看看 [npm][docs] 说明\n\n[docs]: /npm\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result.split_once("\n\n").unwrap().0,
        "看看\n[npm][docs]\n说明"
    );

    let source = "hello [^n]: note\n";
    assert_eq!(wrap(source), "hello [^n]:\nnote\n");

    let source = "hello [^a\\]b]:note\n";
    assert_eq!(wrap(source), source);

    let source = "hello [^n] note\n";
    assert_eq!(wrap(source), "hello\n[^n]\nnote\n");

    let source = "hello $$ world\n";
    assert_eq!(wrap(source), "hello $$\nworld\n");

    let source = "$$$meta long $ tail\n";
    assert_eq!(wrap(source), "$$$meta long $\ntail\n");

    let source = "hi\\\n$$ long $\n";
    assert_eq!(wrap(source), source);

    let source = "hello $$x$$ world\n";
    assert_eq!(wrap(source), "hello\n$$x$$\nworld\n");

    let source = "hello $$x\nb$$ tail\n";
    assert_eq!(wrap(source), "hello $$x\nb$$\ntail\n");

    let source = "hello {% raw %}\n";
    assert_eq!(wrap(source), source);

    let source = "hello {{ value }} tail\n";
    assert_eq!(wrap(source), "hello {{ value }}\ntail\n");

    let source = "{{ value }} tail end\n";
    assert_eq!(wrap(source), "{{ value }} tail\nend\n");

    let source = "hello {% raw %}. tail\n";
    assert_eq!(wrap(source), "hello\n{% raw %}.\ntail\n");

    let source = "hello {{ multi\nline }}. tail\n";
    assert_eq!(wrap(source), "hello {{ multi\nline }}.\ntail\n");

    let source = "hello {{ a\n{{ b }} tail end\n";
    assert_eq!(wrap(source), "hello {{ a\n{{ b }} tail\nend\n");

    let source = "hello |---|\n";
    assert_eq!(wrap(source), source);

    let source = "x|y |:-- | --:|\n";
    assert_eq!(wrap(source), source);

    let source = "hello | ---|\n";
    assert_eq!(wrap(source), source);

    let source = "hello |text|\n";
    assert_eq!(wrap(source), "hello\n|text|\n");

    let source = "hello\\\n|---| next\n";
    assert_eq!(wrap(source), source);

    let source = "hello | h\\\n|---|\n";
    assert_eq!(wrap(source), "hello\n| h\\\n\\|---|\n");

    let source = "x  \n    | -- | -- |\n";
    assert_eq!(wrap(source), "x  \n\\| -- | --\n|\n");

    let width_eight = PrintOptions {
        line_width: 8,
        ..layout
    };
    let source = "<span> *text*</span>\n";
    let result = format(source, width_eight, syntax);
    assert_eq!(result, "<span> _text_</span>\n");
    let document = parse(&result);
    let BlockKind::Paragraph(nodes) = document.blocks[0].kind else {
        panic!()
    };
    assert!(matches!(
        document.inlines(nodes)[2].kind,
        InlineKind::Emphasis(_)
    ));

    let source = "<span>\n*text*</span>\n";
    assert_eq!(format(source, width_eight, syntax), source);
}

#[test]
fn inline_links() {
    let layout = PrintOptions::default();
    let options = SyntaxOptions {
        single_quote: true,
        ..SyntaxOptions::default()
    };
    let source = "[*a*](<path> \"title\") and [a][ref].\n\n[ref]: target\n";
    assert_eq!(
        format(source, layout, options),
        "[_a_](path 'title') and [a][ref].\n\n[ref]: target\n"
    );

    let source = "[x](`ticks`) and ``a ` b``.\n";
    assert_eq!(format(source, layout, options), source);

    let source = "[guide](docs \"\") and ![logo](logo.png '')\n";
    assert_eq!(
        format(source, layout, options),
        "[guide](docs '') and ![logo](logo.png '')\n"
    );

    let source = "[guide]: docs ()\n";
    assert_eq!(format(source, layout, options), "[guide]: docs ''\n");

    let source = "[[WIP] Title](guide \"*status*\")\n";
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Never, ProseWrap::Always] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..Default::default()
        };
        assert_eq!(format(source, layout, syntax), source);
    }

    let source = "[x](foo&#10;bar)\n";
    assert_eq!(format(source, layout, options), source);

    let source = "[x](foo&amp;#10;bar)\n";
    assert_eq!(format(source, layout, options), source);

    let source = "[x](/path&#150;segment 'note &#xFFFE;')\n";
    assert_eq!(format(source, layout, options), source);

    let source = "[**Guide**](/guide 'User &amp; API') and [*FAQ*](/faq 'FAQ')\n";
    assert_eq!(
        format(source, layout, options),
        "[**Guide**](/guide 'User & API') and [_FAQ_](/faq 'FAQ')\n"
    );

    let source = "[ref]: /path&#1; \"&#127;\"\n\n[ref]\n";
    assert_eq!(format(source, layout, options), source);

    let source = "[ref]: <a&#xD;b> 'a&NewLine;&NewLine;b'\n\n[ref]\n";
    assert_eq!(format(source, layout, options), source);

    let narrow = PrintOptions {
        line_width: 12,
        ..layout
    };
    let wrap = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..SyntaxOptions::default()
    };
    let source = "[[guide]](/docs \"Quick start guide\")\n";
    assert_eq!(format(source, narrow, wrap), source);

    let source = "[[guide]](<quick start guide>)\n";
    assert_eq!(format(source, narrow, wrap), source);

    let source = "See [the short guide][g].\n\n[g]: url\n";
    assert_eq!(
        format(source, narrow, wrap),
        "See [the\nshort\nguide][g].\n\n[g]: url\n"
    );

    let source = "Some [not a reference][] end\n";
    assert_eq!(
        format(source, narrow, wrap),
        "Some [not a\nreference][]\nend\n"
    );

    let source = "See [a *few words*][r].\n\n[r]: /u\n";
    assert_eq!(
        format(source, narrow, wrap),
        "See [a _few\nwords_][r].\n\n[r]: /u\n"
    );

    let source = "See [a *few words*][].\n\n[a *few words*]: /u\n";
    assert_eq!(
        format(source, narrow, wrap),
        "See [a *few\nwords*][].\n\n[a *few words*]:\n  /u\n"
    );

    let source = "See [a `foo bar` link][r].\n\n[r]: /u\n";
    assert_eq!(
        format(source, narrow, wrap),
        "See [a\n`foo bar`\nlink][r].\n\n[r]: /u\n"
    );

    let source = "See [a `foo\nbar` link][r].\n\n[r]: /u\n";
    let result = format(source, narrow, wrap);
    assert_eq!(result, "See [a\n`foo bar`\nlink][r].\n\n[r]: /u\n");
    assert_eq!(format(&result, narrow, wrap), result);

    let source = "[top]: # \"long title\"\n\n[top]\n";
    let result = format(source, narrow, wrap);
    assert_eq!(result, "[top]: #\n  \"long title\"\n\n[top]\n");
    assert!(parse(&result).definition("top").is_some());

    let source = "[top]: #topic \"long title\"\n\n[top]\n";
    assert_eq!(
        format(source, narrow, wrap),
        "[top]:\n  #topic\n  \"long title\"\n\n[top]\n"
    );

    let source = "[x]: /url trailing text\n\nSee [x] here.\n";
    let result = format(source, narrow, wrap);
    assert_eq!(result, "[x]:\n/url trailing\ntext\n\nSee [x]\nhere.\n");
    assert!(parse(&result).definition("x").is_none());

    let source = "See [x]: /url trailing text\n";
    assert_eq!(
        format(source, narrow, wrap),
        "See [x]:\n/url\ntrailing\ntext\n"
    );

    let source = "[x]: /url \"two words\" trailing text\n";
    let result = format(source, narrow, wrap);
    assert!(parse(&result).definition("x").is_none());
    assert_eq!(format(source, layout, wrap), source);

    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..options
        };

        let source = "See [a    b,\n  c\td] here.\n\n[r]: /u\n";
        let expected = if prose_wrap == ProseWrap::Preserve {
            "See [a b,\nc d] here.\n\n[r]: /u\n"
        } else {
            "See [a b, c d] here.\n\n[r]: /u\n"
        };
        assert_eq!(format(source, layout, syntax), expected);

        let source = "Use [*a* and __b__][] here.\n";
        assert_eq!(
            format(source, layout, syntax),
            "Use [_a_ and **b**][] here.\n"
        );

        let source = "Use [*a* and __b__][] here.\n\n[other]: /u\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[*Note*] text\n\n[_note_]: /u\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[a][*Note*]\n\n[_note_]: /u\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[note][*API*](/new)\n\n[_api_]: /old\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[note][*API*][docs]\n\n[_api_]: /old\n[docs]: /new\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[note][*API*](/new)\n\n[other]: /old\n";
        assert_eq!(
            format(source, layout, syntax),
            "[note][_API_](/new)\n\n[other]: /old\n"
        );

        let source = "[*Note*] text\n\n[*note*]: /u\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[foo   bar\nbaz][]\n\n[foo bar baz]: /u\n";
        let expected = if prose_wrap == ProseWrap::Preserve {
            "[foo bar\nbaz][]\n\n[foo bar baz]: /u\n"
        } else {
            "[foo bar baz][]\n\n[foo bar baz]: /u\n"
        };
        assert_eq!(format(source, layout, syntax), expected);

        let source = "[guide](/guide \"Setup:\n\\- Linux\")\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "> ![preview](/image 'Render:\n> &gt; result')\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[guide]: /guide (Setup:\n1\\. Linux)\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[a](<\nb>)\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "> ![a](<\n> b> \"title\")\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[a](<b c>)\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[**Read __the docs.__**](/docs)\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[__Read **the docs.**__][d]\n\n[d]: /docs\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "a[  text  ](u)b\n";
        assert_eq!(format(source, layout, syntax), "a[ text ](u)b\n");

        let source = "[ [x] ](u)\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[[first\nword]](u)\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "x [a\\\n](u) y\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[a  \n][ref]\n\n[ref]: target\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[hello  \nworld][]\n\n[hello world]: target\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[hello\\\nworld][]\n\n[hello\\ world]: target\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[*hello  \nworld*]\n\n[*hello world*]: target\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[hello\\\nworld]\n\n[hello\\ world]: target\n";
        assert_eq!(format(source, layout, syntax), source);

        let source = "[hello\nworld][]\n\n[hello world]: target\n";
        let folded = "[hello world][]\n\n[hello world]: target\n";
        let expected = if prose_wrap == ProseWrap::Preserve {
            source
        } else {
            folded
        };
        assert_eq!(format(source, layout, syntax), expected);

        let source = "[hello  \nworld][ref]\n\n[ref]: target\n";
        assert_eq!(format(source, layout, syntax), source);
    }

    let source = "See *[Using\nderive]*.\n\n[Using derive]: https://serde.rs/derive.html\n";
    let expected = "See _[Using\nderive]_.\n\n[Using derive]: https://serde.rs/derive.html\n";
    assert_eq!(format(source, layout, options), expected);

    let source = "- a [regular\n  expression] engine\n\n[regular expression]: target\n";
    assert_eq!(format(source, layout, options), source);

    let source = "A [regular expression \nengine].\n\n[regular expression engine]: target\n";
    let expected = "A [regular expression\nengine].\n\n[regular expression engine]: target\n";
    assert_eq!(format(source, layout, options), expected);

    let source = "See [foo\\ \nbar].\n\n[foo\\ bar]: /x\n";
    assert_eq!(format(source, layout, options), source);

    let source = "![a\nb][]\n\n[a b]: image.png\n";
    assert_eq!(
        format(source, layout, options),
        "![a b][]\n\n[a b]: image.png\n"
    );
}

#[test]
fn inline_code() {
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();

    let source = "Run ` x ` then `a``b`.\n";
    assert_eq!(format(source, layout, syntax), "Run `x` then `a``b`.\n");

    let source = "` lead` and `trail ` and `   `\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "> First `x`\r\n> [*a `one\r\n> two`*](url) and ` y `.\r\n";
    let expected = "> First `x`\n> [_a `one\n> two`_](url) and `y`.\n";
    assert_eq!(format(source, layout, syntax), expected);

    let source = "Write [name][`] or ``<sample>`` to insert the value.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "- Fix [parser][`][notes](u (`&lt;em&gt;))\n";
    assert_eq!(format(source, layout, syntax), source);
}

#[test]
fn multiline_code_spans() {
    fn value(source: &str) -> String {
        let doc = parse(source);
        let mut blocks = doc.blocks.as_slice();
        while let [block] = blocks {
            match &block.kind {
                BlockKind::List(list) => blocks = &list.items[0].blocks,
                BlockKind::BlockQuote(inner) => blocks = inner,
                _ => break,
            }
        }
        let [block] = blocks else {
            panic!("expected one block")
        };
        let BlockKind::Paragraph(group) = block.kind else {
            panic!("expected a paragraph")
        };
        let [_, code, _] = doc.inlines(group) else {
            panic!("expected text around code")
        };
        let InlineKind::CodeSpan(span) = code.kind else {
            panic!("expected inline code")
        };
        span.value(doc.source, code.span, &block.lines).into_owned()
    }

    fn preserved(source: &str) -> String {
        let result = format(source, PrintOptions::default(), SyntaxOptions::default());
        assert_eq!(value(&result), value(source));
        result
    }

    let source = "> Run `echo\n>    hello`.\n";
    assert_eq!(value(source), "echo hello");
    assert_eq!(preserved(source), source);

    let source = "- Compare `x\n===\ny`.\n";
    assert_eq!(preserved(source), "- Compare `x === y`.\n");

    let source = "> Try `a | b\n--- | ---\nx | y`.\n";
    assert_eq!(preserved(source), "> Try `a | b --- | --- x | y`.\n");

    let source = "> Run `echo\n\t- item`.\n";
    assert_eq!(preserved(source), "> Run `echo \t- item`.\n");

    let source = "> See ```js\n\t``` for details.\n";
    assert_eq!(preserved(source), "> See `js \t` for details.\n");

    let source = "> Compare `x\n    ===\ny`.\n";
    assert_eq!(preserved(source), "> Compare `x     === y`.\n");

    let source = "> > Run `first\n\t- still code`.\n";
    assert_eq!(preserved(source), "> > Run `first \t- still code`.\n");

    let source = "> Say `你好\r\nworld`.\r\n";
    assert_eq!(preserved(source), "> Say `你好\n> world`.\n");
}

#[test]
fn inline_markers() {
    fn emphasized_autolink(source: &str) -> Option<&str> {
        let document = parse(source);
        let BlockKind::Paragraph(nodes) = document.blocks.first()?.kind else {
            return None;
        };
        let InlineKind::Emphasis(children) = document.inlines(nodes).first()?.kind else {
            return None;
        };
        document.inlines(children).iter().find_map(|node| {
            matches!(node.kind, InlineKind::Autolink).then(|| document.text(node.span))
        })
    }

    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();

    let source = "*Tip*💡 use it\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "Takes *about*~5 minutes.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "[**ETA*~5 min*]\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*New __price__≈5*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*Contact*_support@example.org\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "__Breaking__~~removed~~ API\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "__a ~~b~~ c__\n";
    assert_eq!(format(source, layout, syntax), "**a ~~b~~ c**\n");

    let source = "*x **y** z* and snake_case\n";
    assert_eq!(
        format(source, layout, syntax),
        "_x **y** z_ and snake_case\n"
    );

    let source = "*<https://example.org>*\n";
    assert_eq!(format(source, layout, syntax), "_<https://example.org>_\n");

    let source = "Open [*[the* project page]](/project).\n\n[the_ project page]: /reference\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "_Tip_💡 use it\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "💡__Tip__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*Tip*。Feedback\n";
    assert_eq!(format(source, layout, syntax), "_Tip_。Feedback\n");

    let source = "*Tip*\u{10100}Feedback\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "__https://a.b__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "__http://ci__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "Visit www.__Example__ today.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "Visit www. __Example__ today.\n";
    assert_eq!(
        format(source, layout, syntax),
        "Visit www. **Example** today.\n"
    );

    let source = "Email __me@example.org for help__ today.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*Send _me@example.org a note_ today*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*Contact _dev@example.org today.*\n";
    let formatted = format(source, layout, syntax);
    assert_eq!(emphasized_autolink(&formatted), Some("_dev@example.org"));

    let source = "*Contact dev_team@example.org today.*\n";
    assert_eq!(
        format(source, layout, syntax),
        "_Contact dev_team@example.org today._\n"
    );

    let source = "*Write to me@example.org*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "www.example.org\\*.*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "a <widget *x* foo> and *y*\n";
    assert_eq!(
        format(source, layout, syntax),
        "a <widget *x* foo> and _y_\n"
    );

    let source = "a < b *x* d > e\n";
    assert_eq!(format(source, layout, syntax), "a < b _x_ d > e\n");

    let source = "> a <widget\n> *x* foo> b\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*See www.example.com* for details.\n";
    let formatted = format(source, layout, syntax);
    assert_eq!(emphasized_autolink(&formatted), Some("www.example.com"));
    assert_eq!(formatted, source);

    let source = "*Visit http://example.com.* Then more.\n";
    let formatted = format(source, layout, syntax);
    assert_eq!(emphasized_autolink(&formatted), Some("http://example.com"));
    assert_eq!(formatted, source);

    let source = "*See www.example.com/path* for details.\n";
    let formatted = format(source, layout, syntax);
    assert_eq!(
        emphasized_autolink(&formatted),
        Some("www.example.com/path")
    );
    assert_eq!(formatted, "_See www.example.com/path_ for details.\n");

    let source = "*See www.example.com*\n";
    assert_eq!(format(source, layout, syntax), "_See www.example.com_\n");

    let source = "*Check out _www.example.com_ now*\n";
    assert_eq!(
        format(source, layout, syntax),
        "_Check out _www.example.com_ now_\n"
    );

    let source = "Download https://ci.example.com/artifact/*zip*/archive.zip\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "http://localhost:3000/artifact/*zip*/archive.zip\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*pkg@1.0.0*\n";
    assert_eq!(format(source, layout, syntax), "_pkg@1.0.0_\n");

    let result = format("*x [a *b] c*\n", layout, syntax);
    let document = parse(&result);
    let BlockKind::Paragraph(nodes) = document.blocks[0].kind else {
        panic!()
    };
    let InlineKind::Emphasis(children) = document.inlines(nodes)[1].kind else {
        panic!()
    };
    assert_eq!(document.text(document.inlines(children)[0].span), "b] c");

    let source = "Use *[name_]* here.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "**See *![name_]* here.**\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*See [name][ref_]* here.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*[name_]*\n\n[name_]: /url\n";
    assert_eq!(
        format(source, layout, syntax),
        "_[name_]_\n\n[name_]: /url\n"
    );

    let source = "snake _case ~~*(x)*~~\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "snake _case ~~see *(x)* here~~\n";
    assert_eq!(
        format(source, layout, syntax),
        "snake _case ~~see _(x)_ here~~\n"
    );

    let source = "*a*_b_\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "**a**__b__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "x*a*__*b*__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "x*a**b*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*a__!b*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*a\\__!b*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "__a***b__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "*snake_case*\n";
    assert_eq!(format(source, layout, syntax), "_snake_case_\n");

    let source = "x*a**b**c*\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "__a**b**c__\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "A ` tick and ``code``.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "A ` tick and [``code``](url).\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "![literal `](pic) and ``code``.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "A \\` tick and ``code``.\n";
    assert_eq!(format(source, layout, syntax), "A \\` tick and `code`.\n");
}

#[test]
fn tables() {
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();
    let reflow = SyntaxOptions {
        prose_wrap: ProseWrap::Never,
        ..syntax
    };
    let source = "- A | B\n  -|-\n  |\n  See   *details*.\n  More   text.\n";
    assert_eq!(
        format(source, layout, reflow),
        "- | A   | B   |\n  | --- | --- |\n  |\n  See _details_. More text.\n"
    );

    let source = "| Link |\n| --- |\n| [Docs](path/a\\|b\\ ) |\n";
    let result = format(source, layout, syntax);
    assert!(result.contains(r"[Docs](path/a\|b\\)"));
    assert_eq!(format(&result, layout, syntax), result);

    let source = "|name|number|\n|:---|---:|\n|短|3|\n";
    let result = format(source, layout, syntax);
    assert_eq!(
        result,
        "| name | number |\n| :--- | -----: |\n| 短   |      3 |\n"
    );

    let source = "| Type |\n| --- |\n| ``string \\| number`` |\n";
    assert_eq!(
        format(source, layout, syntax),
        "| Type               |\n| ------------------ |\n| `string \\| number` |\n"
    );

    let source = "| [x](foo\\|bar) |\n| --- |\n";
    assert_eq!(
        format(source, layout, syntax),
        "| [x](foo\\|bar) |\n| ------------- |\n"
    );

    let source = "| [x](url \"a&#92;&#124;b\") |\n| --- |\n";
    assert_eq!(
        format(source, layout, syntax),
        "| [x](url \"a&#92;&#124;b\") |\n| ------------------------ |\n"
    );

    let source = "| [x](url \"a&#10;b\") |\n| --- |\n";
    assert_eq!(
        format(source, layout, syntax),
        "| [x](url \"a&#10;b\") |\n| ------------------ |\n"
    );

    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let mdx = SyntaxOptions {
            dialect: Dialect::Mdx,
            prose_wrap,
            ..syntax
        };
        let expected = "- [ ] review\n  | a   | b   |\n  | --- | --- |\n  | c   | d   |\n";
        let source = "- [ ] review\n  a|b\n  -|-\n  c|d\n";
        assert_eq!(format(source, layout, mdx), expected);

        let source = "- [ ] review\n      a|b\n      -|-\n      c|d\n";
        assert_eq!(format(source, layout, mdx), expected);
    }

    let source = "x\n    |a|b|\n|-|-|\n";
    assert_eq!(format(source, layout, syntax), "x\n|a|b| |-|-|\n");

    let source = "> Name | Age\n--- | ---\n";
    assert_eq!(format(source, layout, syntax), "> Name | Age --- | ---\n");

    let source = "> Name | Age  \n--- | ---\n";
    assert_eq!(
        format(source, layout, syntax),
        "> Name | Age  \n> \\--- | ---\n"
    );

    let source = "[a]:\n|name|value|\n|-|-|\n";
    assert_eq!(
        format(source, layout, syntax),
        "[a]:\n\n| name | value |\n| ---- | ----- |\n"
    );

    let narrow = PrintOptions {
        line_width: 8,
        ..layout
    };
    let wrap = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..syntax
    };
    let source = "1. [r]: /u \"t\"\n   :---:\n";
    let result = format(source, narrow, wrap);
    assert_eq!(result, "1. | [r]: /u \"t\" |\n   | :---------: |\n");

    let compact = SyntaxOptions {
        prose_wrap: ProseWrap::Never,
        ..syntax
    };
    let source = "A | B\n:-- | --:\nx | y\n";
    let result = format(source, layout, compact);
    assert_eq!(result, "| A   |   B |\n| :-- | --: |\n| x   |   y |\n");

    let result = format(source, narrow, compact);
    assert_eq!(result, "| A | B |\n| :-- | --: |\n| x | y |\n");

    let long = "x".repeat(512);
    let rows = "| a | b | c \\| d |\n".repeat(64);
    let source = format!("| A | {long} | C |\n| :-- | :-: | --: |\n{rows}");
    for options in [syntax, wrap, compact] {
        let result = format(&source, layout, options);
        assert_eq!(result, source);
    }

    let source = "name | id\n:--- | ---:\na\nb | | c\n";
    let encode = |layout| {
        FormatSession::new(layout)
            .produce(&MarkdownDocumentProducer, source, &compact)
            .unwrap()
            .encode()
    };
    let bytes = encode(layout);
    assert_eq!(bytes, encode(narrow));
    let session = FormatSession::default();
    let print = |layout| {
        Doc::decode(session.allocator(), &bytes)
            .unwrap()
            .print(layout)
    };

    let result = format(source, narrow, compact);
    assert_eq!(
        result,
        "| name | id |\n| :-- | --: |\n| a |\n| b |  | c |\n"
    );
    // At 14 columns the header fits, but the body has an extra column.
    let header_width = PrintOptions {
        line_width: 14,
        ..layout
    };
    assert_eq!(print(header_width), result);
    assert_eq!(
        print(layout),
        "| name |  id |\n| :--- | --: |\n| a    |\n| b    |     | c   |\n"
    );
}

#[test]
fn verbatim() {
    let layout = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    let source = "---\nkey:  value\n---\n\n<!-- prettier-ignore-start -->\n\n##   untouched     #  \n\n<!-- prettier-ignore-end -->\n\n##   normal #\n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(
        result,
        "---\r\nkey:  value\r\n---\r\n\r\n<!-- prettier-ignore-start -->\r\n\r\n##   untouched     #  \r\n\r\n<!-- prettier-ignore-end -->\r\n\r\n## normal\r\n"
    );

    let source = "> <!-- prettier-ignore -->\n>   #### keep #  \n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(
        result,
        "> <!-- prettier-ignore -->\r\n>   #### keep #  \r\n"
    );

    let source = "<!-- prettier-ignore-start -->\n\n#   first\n\n<!-- prettier-ignore-start -->\n\n#   second\n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(
        result,
        "<!-- prettier-ignore-start -->\r\n\r\n# first\r\n\r\n<!-- prettier-ignore-start -->\r\n\r\n# second\r\n"
    );

    let source =
        "> <!-- prettier-ignore-start -->\n>\n> ##   nested #\n>\n> <!-- prettier-ignore-end -->\n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(
        result,
        "> <!-- prettier-ignore-start -->\r\n>\r\n> ## nested\r\n>\r\n> <!-- prettier-ignore-end -->\r\n"
    );

    let source = "> ~~~unknown\n> a  \n> b\n> ~~~\n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(result, "> ```unknown\r\n> a  \r\n> b\r\n> ```\r\n");

    let source = ">     a  \n>\n>     b\t \n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(result, ">     a  \r\n>\r\n>     b\t \r\n");

    let source = "- first\n\n      code  \n- next\n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(result, "- first\r\n\r\n      code  \r\n\r\n- next\r\n");

    let source = "- outer\n  - inner\n\n        code\t\n- next\n";
    let result = format(source, layout, SyntaxOptions::default());
    assert_eq!(
        result,
        "- outer\r\n  - inner\r\n\r\n        code\t\r\n- next\r\n"
    );
}

#[test]
fn syntax_extensions() {
    let layout = PrintOptions::default();
    let markdown = SyntaxOptions::default();
    let mdx = SyntaxOptions {
        dialect: Dialect::Mdx,
        ..markdown
    };
    let plain = SyntaxOptions {
        extensions: Some(Extensions::default()),
        ..markdown
    };

    let source = "a $*x*$ and $$*y*$$";
    assert_eq!(format(source, layout, markdown), "a $_x_$ and $$*y*$$\n");
    assert_eq!(format(source, layout, mdx), "a $*x*$ and $$*y*$$\n");
    assert_eq!(format(source, layout, plain), "a $_x_$ and $$_y_$$\n");

    let mut custom = mdx;
    custom.extensions_mut().tables = false;
    let source = "A|B\n---|---\n1|2";
    assert_eq!(format(source, layout, custom), "A|B\n---|---\n1|2\n");

    let source = "- [X]  $*x*$";
    assert_eq!(format(source, layout, custom), "- [x] $*x*$\n");
    assert_eq!(format(source, layout, plain), "- [X] $_x_$\n");
}

#[test]
fn extensions_and_recovery() {
    let session = FormatSession::default();
    let syntax = SyntaxOptions::default();
    let print = |document: &Document<'_>| format_ast(document, session.context(), syntax).unwrap();
    let markdown = syntax.parse_options();
    let mut custom = paired_math(syntax).parse_options();
    custom.syntax.extensions.strikethrough = Strikethrough::SingleOrDouble;

    let source = "$$\na   +   b\n$$\n";
    let parsed = parse_with_options(source, custom);
    assert!(matches!(parsed.blocks[0].kind, BlockKind::Extension(_)));
    assert_eq!(print(&parsed), source);

    for options in [markdown, custom] {
        let format = |source: &str| print(&parse_with_options(source, options));

        let source = "~~literal .~!struck?~. tail\n";
        assert_eq!(format(source), source);

        let source = "~~start .~!word!~. end~~\n";
        assert_eq!(format(source), source);
    }

    let recovery = ParseOptions {
        limits: Limits {
            max_input_bytes: Some(1),
            ..Default::default()
        },
        ..markdown
    };
    let format = |source: &str| print(&parse_with_options(source, recovery));

    let source = "\u{feff}#  keep   \n\n";
    assert_eq!(format(source), "#  keep   \n\n");

    let source = "\u{feff}\u{feff}note";
    let result = format(source);
    assert_eq!(result, "\n\u{feff}note");
    assert_eq!(format(&result), result);
}

fn with_alerts(mut options: SyntaxOptions) -> SyntaxOptions {
    options.extensions_mut().alerts = true;
    options
}

fn paired_math(mut options: SyntaxOptions) -> SyntaxOptions {
    let extensions = options.extensions_mut();
    extensions.inline_math = InlineMath::SingleOrMore;
    extensions.block_math = BlockMath::Paired;
    options
}

#[test]
fn block_quotes() {
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();
    let alerts = with_alerts(syntax);

    let source = "> next words\n    <br>\n";
    let expected = "> next words\n> <br>\n";
    assert_eq!(format(source, layout, syntax), expected);

    let narrow = PrintOptions {
        line_width: 12,
        ..layout
    };
    let wrap = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..syntax
    };
    assert_eq!(format(source, narrow, wrap), expected);

    let source = "> next words\n    <div>\n";
    assert_eq!(format(source, narrow, wrap), "> next\n> words <div>\n");

    let source = ">  [!NOTE] text\n";
    assert_eq!(format(source, layout, alerts), ">\n> [!NOTE] text\n");
    assert_eq!(format(source, layout, syntax), "> [!NOTE] text\n");

    let source = ">\n> [!NOTE] explains the label.\n\n[!NOTE]: /docs\n";
    assert_eq!(format(source, layout, alerts), source);

    let source = "> [!NOTE] Text inside an alert.\n";
    assert_eq!(format(source, layout, alerts), source);

    for prose_wrap in [ProseWrap::Always, ProseWrap::Never] {
        let options = SyntaxOptions {
            prose_wrap,
            ..syntax
        };
        let source = "> [!Tip]\n> Line one\n> line two\n";
        assert_eq!(
            format(source, layout, options),
            "> [!Tip]\n> Line one line two\n"
        );
        assert_eq!(format(source, layout, with_alerts(options)), source);

        let source = "> [!INFO]\n> Text\n";
        assert_eq!(format(source, layout, options), "> [!INFO] Text\n");
    }

    let source = ">     [!NOTE] text in a code block\n";
    assert_eq!(format(source, layout, alerts), source);

    let source = "> {% assign\n> name = 'Guide' %}\nOutside.\n";
    assert_eq!(
        format(source, layout, syntax),
        "> {% assign\n> name = 'Guide' %}\n\nOutside.\n"
    );

    let source = "> The page is called\n{{ site.title\n| escape }} in the navigation.\n";
    let expected = "> The page is called\n> {{ site.title\n> | escape }} in the navigation.\n";
    assert_eq!(format(source, layout, syntax), expected);
    assert_eq!(format(source, layout, paired_math(syntax)), expected);

    let source = "> The page is called\n\n{{ site.title\n| escape }} in the navigation.\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "> {{ page.title\n> | upcase\n| escape }}\n";
    let expected = "> {{ page.title\n> | upcase\n\n| escape }}\n";
    assert_eq!(format(source, layout, syntax), expected);
    assert_eq!(format(source, layout, paired_math(syntax)), expected);

    let source = "> $$\n> x^2\nOutside.\n";
    assert_eq!(
        format(source, layout, syntax),
        "> $$\n> x^2\n> $$\n\nOutside.\n"
    );

    let source = "> $$\n> x^2\nOutside.\n> $$\n";
    assert_eq!(
        format(source, layout, paired_math(syntax)),
        "> $$\n> x^2\n\nOutside.\n\n> $$\n"
    );

    let source = "- > a\n  $$\n  b\n";
    assert_eq!(
        format(source, layout, paired_math(syntax)),
        "- > a\n  > $$\n  > b\n"
    );

    for prose_wrap in [ProseWrap::Always, ProseWrap::Never] {
        let reflow = SyntaxOptions {
            prose_wrap,
            ..syntax
        };
        assert_eq!(format(source, layout, paired_math(reflow)), "- > a $$ b\n");

        let nested = "- - > [r]: /u\n  $$\n  b\n";
        let formatted = format(nested, layout, paired_math(reflow));
        let doc = paired_math(reflow).parse(&formatted);
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(list.items[0].blocks.len(), 1);

        let interrupted = "- > a\n  > $$\n  > x\n  $$\n";
        assert_eq!(
            format(interrupted, layout, paired_math(reflow)),
            "- > a $$ x\n  >\n  $$\n"
        );

        let math = "- > a\n  $$\n  b\n  $$\n";
        assert_eq!(format(math, layout, paired_math(reflow)), math);
    }
}

#[test]
fn description_lists() {
    let layout = PrintOptions {
        line_width: 7,
        ..PrintOptions::default()
    };
    let mut preserve = SyntaxOptions::default();
    preserve.extensions_mut().description_lists = true;
    let syntax = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..preserve
    };

    let source = "Term\n    : Definition\n";
    assert_eq!(format(source, layout, preserve), source);

    let source = "Term\n: definition\n  <img>\nCaption\n";
    assert_eq!(format(source, layout, preserve), source);

    let source = "> Term\n> : text\n> <img>\nCaption\n";
    assert_eq!(format(source, layout, preserve), source);

    let source = "> Term\n: Definition\n";
    assert_eq!(
        format(source, layout, preserve),
        "> Term\n>     : Definition\n"
    );

    let mdx = SyntaxOptions {
        dialect: Dialect::Mdx,
        ..preserve
    };
    let source = "> Term\n  : Definition\n  More\n";
    assert_eq!(
        format(source, layout, mdx),
        "> Term\n> \\: Definition\n> More\n"
    );

    let source = "Term\n    : Description\n";
    assert_eq!(format(source, layout, syntax), "Term :\nDescription\n");

    let source = "Term  \n    : Description\n";
    assert_eq!(format(source, layout, syntax), source);

    let source = "Rapport : valider.\n";
    assert_eq!(format(source, layout, syntax), "Rapport :\nvalider.\n");
    let plain = SyntaxOptions {
        extensions: None,
        ..syntax
    };
    assert_eq!(format(source, layout, plain), "Rapport\n:\nvalider.\n");

    let source = "Rapport :valider.\n";
    assert_eq!(format(source, layout, syntax), "Rapport\n:valider.\n");

    let source = "Rapport\n: valider.\n";
    assert_eq!(format(source, layout, syntax), source);

    let wide_indent = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..PrintOptions::default()
    };
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Never, ProseWrap::Always] {
        let options = SyntaxOptions {
            prose_wrap,
            ..preserve
        };
        let source = "- Term\n  : definition\n: more\n";
        assert_eq!(
            format(source, wide_indent, options),
            "- Term\n  : definition\n  \\: more\n"
        );

        let source = "- Term\n  : definition\n  - item\n";
        assert_eq!(format(source, wide_indent, options), source);

        let source = "- Term\n: text\n  : definition\n";
        assert_eq!(format(source, wide_indent, options), source);

        let source = "- - Term\n    : first\n  : note\n    : next\n";
        assert_eq!(
            format(source, wide_indent, options),
            "-   - Term\n      : first\n    : note\n      : next\n"
        );

        let source = "- Term\n  : one\n  - item\n\n  : extra\n";
        assert_eq!(format(source, wide_indent, options), source);

        let source = "- Term\n  : one\n  > note\n\n- Next\n";
        assert_eq!(format(source, wide_indent, options), source);

        let source = "- Term\n  : one\n\n  - item\n";
        assert_eq!(
            format(source, wide_indent, options),
            "- Term\n  : one\n\n    - item\n"
        );
    }
}

#[test]
fn inline_math() {
    let layout = PrintOptions::default();
    for prose_wrap in [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never] {
        let syntax = SyntaxOptions {
            prose_wrap,
            ..Default::default()
        };

        let source = "> Compute $$a + b\n\t$$ here.\n";
        let result = format(source, layout, syntax);
        assert_eq!(result, "> Compute $$a + b\n>     $$ here.\n");
        let document = parse(&result);
        let BlockKind::BlockQuote(blocks) = &document.blocks[0].kind else {
            panic!("expected a quote");
        };
        let [paragraph] = blocks.as_slice() else {
            panic!("expected one paragraph");
        };
        let BlockKind::Paragraph(nodes) = paragraph.kind else {
            panic!("expected a paragraph");
        };
        assert!(matches!(
            document.inlines(nodes)[1].kind,
            InlineKind::Extension(swc_next_markdown_parser::InlineExtension::Math { width: 2 })
        ));

        let source = "> Compute $$a\n\t- b$$.\n";
        let result = format(source, layout, paired_math(syntax));
        assert_eq!(result, "> Compute $$a\n>     - b$$.\n");

        let source = "> > Compute $$a\n\t- b$$.\n";
        let result = format(source, layout, syntax);
        assert_eq!(result, "> > Compute $$a\n> > \t- b$$.\n");
    }
}

#[test]
fn block_math() {
    use crate::document::{Block, BlockExtension, Document};
    use swc_next_markdown_parser::SourceLine;

    fn body(document: &Document<'_>) -> String {
        fn math_lines(blocks: &[Block]) -> Option<&[SourceLine]> {
            blocks.iter().find_map(|block| match &block.kind {
                BlockKind::BlockQuote(children) => math_lines(children),
                BlockKind::List(list) => {
                    list.items.iter().find_map(|item| math_lines(&item.blocks))
                }
                BlockKind::Extension(BlockExtension::Math {
                    closing: Some(_),
                    body,
                    ..
                }) => Some(body),
                _ => None,
            })
        }

        let mut text = String::new();
        for line in math_lines(&document.blocks).expect("expected math block") {
            line.append(document.source(), &mut text);
            text.push('\n');
        }
        text
    }

    fn round_trip(source: &str, options: ParseOptions, layout: PrintOptions) -> String {
        let session = FormatSession::new(layout);
        let format = |parsed: &Document<'_>| {
            format_ast_with_layout(parsed, session.context(), SyntaxOptions::default(), layout)
                .unwrap()
        };
        let parsed = parse_with_options(source, options);
        let formatted = format(&parsed);
        let reparsed = parse_with_options(&formatted, options);
        assert_eq!(body(&reparsed), body(&parsed));
        assert_eq!(format(&reparsed), formatted);
        formatted
    }

    fn list_and_code(
        source: &str,
        options: ParseOptions,
        layout: PrintOptions,
        values: &[&str],
    ) -> String {
        let formatted = round_trip(source, options, layout);
        for text in [source, &formatted] {
            let document = parse_with_options(text, options);
            let blocks = match document.blocks.as_slice() {
                [
                    Block {
                        kind: BlockKind::BlockQuote(blocks),
                        ..
                    },
                ] => blocks,
                blocks => blocks,
            };
            let mut siblings = blocks
                .iter()
                .filter(|block| !matches!(block.kind, BlockKind::Blank));
            for value in values {
                let Some(Block {
                    kind: BlockKind::List(list),
                    ..
                }) = siblings.next()
                else {
                    panic!("expected a list");
                };
                let [math] = list.items.last().unwrap().blocks.as_slice() else {
                    panic!("expected one math block");
                };
                assert!(matches!(
                    math.kind,
                    BlockKind::Extension(BlockExtension::Math {
                        closing: Some(_),
                        ..
                    })
                ));
                assert!(
                    matches!(siblings.next().map(|b| &b.kind), Some(BlockKind::IndentedCode(code)) if code.value(text) == *value)
                );
            }
            assert!(siblings.next().is_none());
        }
        formatted
    }

    let layout = PrintOptions::default();
    let paired = paired_math(SyntaxOptions::default()).parse_options();
    let mut syntax = SyntaxOptions::default();
    let extensions = syntax.extensions_mut();
    extensions.block_math = BlockMath::Paired;
    extensions.inline_math = InlineMath::Off;

    let source = "- [x] a\n  $$\n";
    assert_eq!(format(source, layout, syntax), "- [x] a\n      $$\n");

    let source = "a\n$$\nb\n    $$\n";
    assert_eq!(format(source, layout, syntax), "a\n$$\nb $$\n");

    let source = "a\n    $$\nb\n$$\n";
    assert_eq!(format(source, layout, syntax), "a $$\nb\n$$\n");

    let source = "$$\n$$$\n$$\n";
    assert_eq!(round_trip(source, paired, layout), source);

    let source = "  $$\n    $$ \t\n  $$\n";
    assert_eq!(round_trip(source, paired, layout), source);

    let source = "-\n    $$\n      $$\n    $$\n";
    assert_eq!(round_trip(source, paired, layout), source);

    let source = "  > $$\n  > \t$$\n  > $$\n";
    let formatted = round_trip(source, paired, layout);
    assert_eq!(formatted, ">    $$\n>    \t$$\n>    $$\n");

    let source = " $$\n    $$$\n $$\n";
    let formatted = round_trip(source, SyntaxOptions::default().parse_options(), layout);
    assert_eq!(formatted, "$$$$\n   $$$\n$$$$\n");

    let source = "   09.\n         $$\n           $$\n         $$\n\n      outside\n";
    assert_eq!(round_trip(source, paired, layout), source);

    let source = " -    $$\n      \t\t$$\n      $$\n\n     code\n";
    assert_eq!(list_and_code(source, paired, layout, &[" code"]), source);

    let source = "   -\t$$\n\t\t\t$$\n\t\t$$\n\n     code\n";
    let formatted = list_and_code(source, paired, layout, &[" code"]);
    assert_eq!(
        formatted,
        "   -    $$\n        \t$$\n        $$\n\n     code\n"
    );

    let source = "8) first\n 009)    $$\n         \t\t$$\n         $$\n\n\t    code\n";
    let formatted = list_and_code(source, paired, layout, &["    code"]);
    assert_eq!(
        formatted,
        "   8.    first\n   9.    $$\n         \t\t$$\n         $$\n\n        code\n"
    );

    let source = "* first\n\n +    $$\n      \t\t$$\n      $$\n\n     code\n";
    let formatted = round_trip(source, paired, layout);
    assert_eq!(
        formatted,
        "- first\n\n *    $$\n      \t\t$$\n      $$\n\n     code\n"
    );

    let source = "  >    -    $$\n  >         \t$$\n  >         $$\n  >\n  >       code\n";
    assert_eq!(list_and_code(source, paired, layout, &["  code"]), source);

    let source = "  >    -    $$\n  >         \t$$\n  >         $$\n  >\n  >        code\n >\n >    1.    $$\n >          \t$$\n >          $$\n >\n >         code\n";
    assert_eq!(
        list_and_code(source, paired, layout, &["   code", "    code"]),
        source
    );

    let layout = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        ..layout
    };
    let source = "- item\n\n    $$\n      $$\n    $$\n";
    assert_eq!(round_trip(source, paired, layout), source);
}

struct TestDispatcher {
    calls: Cell<usize>,
}

impl EmbeddedDispatcher for TestDispatcher {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        self.calls.set(self.calls.get() + 1);
        assert_eq!(context.input_kind(), InputKind::Document);
        let mut writer = Writer::new(context.allocator());
        match request.language {
            "empty" | "toml" => {}
            "yaml" => writer.text(request.source.strip_suffix('\n').unwrap_or(request.source)),
            "short" => writer.text("short"),
            "~foo" => writer.text("formatted"),
            "long" => writer.text("line\n````\nline"),
            "plain" => writer.group(false, |writer| {
                writer.text("before");
                writer.line();
                writer.text("after");
            }),
            "unbound" => {
                let id = writer.next_group_id();
                writer.text("~~");
                writer.indent_if_break(id, |writer| writer.text("hidden"));
                writer.text("~~");
                writer.hard_line();
                writer.text("after");
            }
            "conditional" => writer.group(false, |writer| {
                writer.text("before");
                writer.line();
                writer.if_break("````");
                writer.if_flat("ok");
                writer.line();
                writer.text("after");
            }),
            "md" => {
                let doc = context.produce(
                    &MarkdownDocumentProducer,
                    request.source,
                    &SyntaxOptions::default(),
                )?;
                return Ok(DispatchOutcome::Formatted(doc));
            }
            "recurse" => return context.embed_text("recurse", InputKind::Document, request.source),
            "fail" => return Err(EmbeddedError::new(std::io::Error::other("provider error"))),
            _ => {
                return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
            }
        }
        Ok(DispatchOutcome::Formatted(writer.finish()))
    }
}

#[test]
fn fence_dispatch() {
    let session = FormatSession::default();
    let dispatcher = TestDispatcher {
        calls: Cell::new(0),
    };
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let options = SyntaxOptions::default();
    let source = "> ~~~long\n> any source\n> ~~~\n\n~~~short\n```````\n~~~\n\n~~~empty\nbody to discard\n~~~\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(
        result,
        "> `````long\n> line\n> ````\n> line\n> `````\n\n```short\nshort\n```\n\n```empty\n\n```\n"
    );
    assert_eq!(
        format_ast(&parse(&result), context, options).unwrap(),
        result
    );

    let source = "~~~none `meta`\ncontent\n~~~\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, source);

    let source = "~~~ ~foo `flag`\nbody\n~~~\n\nafter\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, "~~~ ~foo `flag`\nformatted\n~~~\n\nafter\n");
    assert_eq!(
        format_ast(&parse(&result), context, options).unwrap(),
        result
    );
    assert_eq!(format(source, session.print_options(), options), source);

    let source = "~~~ ~foo flag\nbody\n~~~\n";
    let result = format(source, session.print_options(), options);
    assert_eq!(result, "```~foo flag\nbody\n```\n");

    let source = "```plain&#10;note\nbody\n```\n";
    assert_eq!(format(source, session.print_options(), options), source);

    let source = "```plain&#150;x note\nbody\n```\n";
    assert_eq!(format(source, session.print_options(), options), source);

    let source = "```short note=&#xFDD0;\nbody\n```\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, "```short note=&#xFDD0;\nshort\n```\n");

    let source = "```unknown note=&amp;copy;\nbody\n```\n";
    assert_eq!(format(source, session.print_options(), options), source);

    let source = "```short note=&#92;*\nbody\n```\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, "```short note=&#92;*\nshort\n```\n");

    let source = "```sh&#111;rt flags&#13;note\nbody\n```\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, "```sh&#111;rt flags&#13;note\nshort\n```\n");

    let source = "~~~md\n#  inner   #\n~~~\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, "```md\n# inner\n```\n");

    let source = "[^n]:\n    > ~~~short\n    > input\n    > ~~~\n";
    let result = format_ast(&parse(source), context, options).unwrap();
    assert_eq!(result, "[^n]:\n    > ```short\n    > short\n    > ```\n");
}

#[test]
fn embedded_fence_layout() {
    fn print(source: &str, line_width: u16) -> String {
        let dispatcher = TestDispatcher {
            calls: Cell::new(0),
        };
        let encode = |width| {
            let session = FormatSession::new(PrintOptions {
                line_width: width,
                ..PrintOptions::default()
            });
            let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
            context
                .produce(&MarkdownDocumentProducer, source, &SyntaxOptions::default())
                .unwrap()
                .encode()
        };
        let bytes = encode(80);
        assert_eq!(bytes, encode(10));
        let session = FormatSession::default();
        let doc = Doc::decode(session.allocator(), &bytes).unwrap();
        doc.print(PrintOptions {
            line_width,
            ..PrintOptions::default()
        })
    }

    let source = "~~~plain\ninput\n~~~\n";
    assert_eq!(print(source, 10), "```plain\nbefore\nafter\n```\n");

    let source = "~~~conditional\ninput\n~~~\n";
    assert_eq!(
        print(source, 16),
        "`````conditional\nbefore ok after\n`````\n"
    );
    assert_eq!(
        print(source, 10),
        "`````conditional\nbefore\n````\nafter\n`````\n"
    );

    let source = "> ~~~conditional\n> input\n> ~~~\n";
    assert_eq!(
        print(source, 16),
        "> `````conditional\n> before\n> ````\n> after\n> `````\n"
    );

    let source = "~~~unbound `flag`\ninput\n~~~\n";
    assert_eq!(
        print(source, 80),
        "~~~~~unbound `flag`\n~~~~\nafter\n~~~~~\n"
    );
}

#[test]
fn front_matter_boundary() {
    fn format_body(
        source: &str,
        parsing: ParseOptions,
        layout: PrintOptions,
        syntax: SyntaxOptions,
    ) -> String {
        let session = FormatSession::new(layout);
        let document = parse_with_options(source, parsing);
        let print = |document: &Document<'_>| {
            format_ast_with_layout(document, session.context(), syntax, layout).unwrap()
        };
        let output = print(&document);
        let reparsed = parse_with_options(&output, parsing);
        let structure = |document: &Document<'_>| {
            document
                .blocks
                .iter()
                .filter(|block| !matches!(block.kind, BlockKind::Blank))
                .map(|block| std::mem::discriminant(&block.kind))
                .collect::<Vec<_>>()
        };
        assert_eq!(structure(&document), structure(&reparsed));
        assert_eq!(print(&reparsed), output);
        output
    }

    let markdown = SyntaxOptions::default().parse_options();
    let mut untagged = markdown;
    untagged.syntax.extensions.front_matter = FrontMatterStyle::YamlAndToml;
    let layout = PrintOptions::default();
    let syntax = SyntaxOptions::default();

    let source = "\n---yaml\n# Title\n\n---\n";
    let output = format_body(source, markdown, layout, syntax);
    assert!(output.starts_with("\n---yaml\n"));

    let source = "---yaml\n# Title\n\n***\n";
    let output = format_body(source, markdown, layout, syntax);
    assert!(output.starts_with("\n---yaml\n"));

    let source = "\n+++\n# Title\n+++\n";
    let output = format_body(source, untagged, layout, syntax);
    assert!(output.starts_with("\n+++\n"));

    let source = "\n---yaml\n---\n";
    assert_eq!(format_body(source, markdown, layout, syntax), source);

    let source = "\n+++\n";
    assert_eq!(format_body(source, markdown, layout, syntax), "+++\n");

    let source = "---yaml\nkey: value\n---\n";
    assert_eq!(format_body(source, markdown, layout, syntax), source);

    let source = "-----\n\n#  Release notes  #\n\n---\n";
    let output = format_body(source, markdown, layout, syntax);
    assert_eq!(output, "***\n\n# Release notes\n\n---\n");

    let narrow = PrintOptions {
        line_width: 8,
        ..layout
    };
    let wrap = SyntaxOptions {
        prose_wrap: ProseWrap::Always,
        ..syntax
    };
    let source = "---yaml notes\n# Title\n\n---\n";
    let output = format_body(source, markdown, narrow, wrap);
    assert!(output.starts_with("\n---yaml\nnotes\n"));

    let source = "+++ notes +++\n";
    let output = format_body(source, markdown, narrow, wrap);
    assert_eq!(output, "\n+++\nnotes\n+++\n");

    let source = "\n--- notes\n# Title\n\n---\n";
    let output = format_body(source, markdown, narrow, wrap);
    assert_eq!(output, "\n--- notes\n\n# Title\n\n---\n");
}

#[test]
fn front_matter_dispatch() {
    let session = FormatSession::default();
    let dispatcher = TestDispatcher {
        calls: Cell::new(0),
    };
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let source = "+++\nvalue\n+++\n";
    let result = format_ast(&parse(source), context, SyntaxOptions::default()).unwrap();
    assert_eq!(result, "+++\n+++\n");

    let source = "---\n  message: |+\n    value  \n\n---\n";
    let result = format_ast(&parse(source), context, SyntaxOptions::default()).unwrap();
    assert_eq!(result, source);

    let source = "---\r\nname: α\r\ntag: β\r\n---\r\n";
    let result = format_ast(&parse(source), context, SyntaxOptions::default()).unwrap();
    assert_eq!(result, "---\nname: α\ntag: β\n---\n");
}

#[test]
fn fence_errors() {
    let session = FormatSession::default();
    let dispatcher = TestDispatcher {
        calls: Cell::new(0),
    };
    let context = session.context_with_dispatcher(
        &dispatcher,
        EmbeddedOptions {
            max_depth: 1,
            ..EmbeddedOptions::default()
        },
    );
    let options = SyntaxOptions::default();

    let source = "```recurse\ntext\n```\n";
    let output = format_ast(&parse(source), context, options);
    assert!(
        matches!(output, Err(error) if error.kind() == EmbeddedErrorKind::DepthLimit { max_depth: 1 })
    );

    let source = "```fail\ntext\n```\n";
    let output = format_ast(&parse(source), context, options);
    assert!(matches!(output, Err(error) if error.kind() == EmbeddedErrorKind::Provider));

    let disabled = session.context_with_dispatcher(
        &dispatcher,
        EmbeddedOptions {
            enabled: false,
            max_depth: 0,
        },
    );
    let output = format_ast(&parse(source), disabled, options).unwrap();
    assert_eq!(output, source);
    assert_eq!(dispatcher.calls.get(), 2);
}

#[test]
fn fence_slots() {
    let session = FormatSession::default();
    let dispatcher = TestDispatcher {
        calls: Cell::new(0),
    };
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let source =
        "λ\n\n> ~~~short flags\n> α\n> ~~~\n\n<!-- prettier-ignore -->\n~~~short\nignored\n~~~\n";
    let document = parse(source);
    let (fallback, slots) = plugin_document(&document, context, SyntaxOptions::default()).unwrap();
    assert_eq!(slots.len(), 1);
    let crate::EmbeddedBlock::Fence(slot) = &slots[0] else {
        panic!()
    };
    assert_eq!(
        document.text(slot.start..slot.end),
        "~~~short flags\n> α\n> ~~~"
    );
    assert_eq!(slot.language, "short");
    assert_eq!(slot.meta.as_deref(), Some("flags"));
    assert_eq!(slot.body, "α\n");
    assert_eq!(dispatcher.calls.get(), 0);
    let formatted = fallback.print(session.print_options());
    assert_eq!(
        formatted,
        "λ\n\n> ```short flags\n> α\n> ```\n\n<!-- prettier-ignore -->\n~~~short\nignored\n~~~\n"
    );

    let source = "- parent\n\n  ```short\n  body\n  ```\n";
    let syntax = SyntaxOptions::default();
    let (fallback, slots) = plugin_document(&parse(source), context, syntax).unwrap();
    assert_eq!(slots.len(), 1);
    assert_eq!(fallback.print(session.print_options()), source);

    let result = context
        .produce(&MarkdownDocumentProducer, source, &syntax)
        .unwrap();
    assert_eq!(dispatcher.calls.get(), 1);
    assert_eq!(
        result.print(session.print_options()),
        "- parent\n\n  ```short\n  short\n  ```\n"
    );
}

#[test]
fn fence_body_lines() {
    fn assert_fallback(source: &str, lines: usize) {
        let session = FormatSession::default();
        let options = SyntaxOptions::default();
        let result = format(source, session.print_options(), options);
        assert_eq!(result, source);
        let document = parse(&result);
        let BlockKind::Fence(fence) = &document.blocks[0].kind else {
            panic!()
        };
        assert_eq!(fence.syntax.code.lines.len(), lines);
        let (fallback, _) = plugin_document(&document, session.context(), options).unwrap();
        assert_eq!(fallback.print(session.print_options()), result);
    }

    assert_fallback("```\n```\n", 0);

    assert_fallback("```unknown\n```\n", 0);

    assert_fallback("```unknown\n\n```\n", 1);

    assert_fallback("```unknown\nbody\n```\n", 1);

    let mut document = parse("```\nbody\n```\n");
    let BlockKind::Fence(fence) = &mut document.blocks[0].kind else {
        panic!("expected a fenced code block");
    };
    fence.replacement = Some("body\n```".into());
    assert_eq!(fence.value(document.source), "body\n```");
    assert_eq!(fence.original().value(document.source), "body");
    let session = FormatSession::default();
    let result = format_ast(&document, session.context(), SyntaxOptions::default()).unwrap();
    assert_eq!(result, "````\nbody\n```\n````\n");
}
