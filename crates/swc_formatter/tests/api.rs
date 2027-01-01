use std::{borrow::Cow, range::Range};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_formatter::js::{
    FormatEdit, FormatRangeError, format, format_ast, format_ast_range, format_range,
};
use swc_next_formatter_core::{Doc, LineEnding, PrintOptions, Writer};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedOptions, FallbackReason,
    FormatContext, FormatSession, InputKind, TextRequest,
};
use swc_next_formatter_js::{
    EcmaDocumentProducer, FormatError, FormatErrorKind, FormatOptions, IndentStyle, IndentWidth,
    QuoteStyle, Semicolons, SyntaxOptions, format_to_doc_buffer,
};

#[test]
fn indentation_width_bounds() {
    assert_eq!(IndentWidth::try_from(0).unwrap().value(), 0);
    assert_eq!(IndentWidth::try_from(64).unwrap().value(), 64);
    assert!(IndentWidth::try_from(65).is_err());
    assert!(IndentWidth::try_from(255).is_err());
}

#[test]
fn layout_configuration() {
    use swc_next_formatter::{LineEnding as ConfigLineEnding, PrintConfig, js::JsFormatterConfig};

    let print = PrintConfig {
        line_ending: Some(ConfigLineEnding::CrLf),
        ..PrintConfig::default()
    };
    let layout = PrintOptions::try_from(print).unwrap();
    assert_eq!(
        layout,
        PrintOptions {
            line_ending: LineEnding::CrLf,
            ..PrintOptions::default()
        }
    );

    let js = JsFormatterConfig {
        line_ending: Some(ConfigLineEnding::CrLf),
        ..JsFormatterConfig::default()
    };
    let options = FormatOptions::try_from(js).unwrap();
    assert_eq!(
        options,
        FormatOptions {
            line_ending: LineEnding::CrLf,
            ..FormatOptions::default()
        }
    );

    let invalid = PrintConfig {
        indent_width: Some(65),
        ..print
    };
    assert!(PrintOptions::try_from(invalid).is_err());

    let invalid = JsFormatterConfig {
        indent_width: Some(65),
        ..js
    };
    assert!(FormatOptions::try_from(invalid).is_err());
}

#[test]
fn parser_options() {
    let options = FormatOptions::prettier();
    let invalid = format("const = ;", ParserOptions::default(), options);
    assert!(invalid.is_err_and(|error| matches!(error.kind(), FormatErrorKind::Parse(_))));

    let module = ParserOptions {
        source_type: SourceType::Module,
        ..ParserOptions::default()
    };
    let reserved = format("await;", module, options);
    assert!(reserved.is_err_and(|error| matches!(error.kind(), FormatErrorKind::Parse(_))));

    let script = ParserOptions {
        source_type: SourceType::Script,
        ..ParserOptions::default()
    };
    let identifier = format("await;", script, options);
    assert!(matches!(
        identifier.map_err(FormatError::into_kind),
        Ok(_) | Err(FormatErrorKind::Unsupported { .. })
    ));
}

fn formatting_results(
    source: &str,
    mut parser_options: ParserOptions,
) -> [Result<String, FormatError>; 3] {
    let options = FormatOptions::prettier();
    let source_result = format(source, parser_options, options);
    parser_options.comments = CommentMode::Flat;
    parser_options.preserve_parens = true;
    let allocator = Allocator::default();
    let parsed = Parser::init(&allocator, source, parser_options, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    let ast_result = format_ast(&parsed.ast, options);
    let session = FormatSession::new(options.into());
    let document_result = session
        .produce(
            &EcmaDocumentProducer::new(parser_options),
            source,
            &options.into(),
        )
        .map(|document| document.print(session.print_options()));
    [source_result, ast_result, document_result]
}

#[test]
fn jsx_text_entities() {
    let options = FormatOptions::prettier();
    let source = "const x = <p>&lt;B/&gt; {name}&#32;more</p>;\n";
    for decode_jsx_html_entities in [false, true] {
        let parser = ParserOptions {
            lang: Lang::Tsx,
            decode_jsx_html_entities,
            ..Default::default()
        };
        for result in formatting_results(source, parser) {
            assert_eq!(result.unwrap(), source);
        }

        let bytes =
            format_to_doc_buffer(source, parser, options.into(), options.line_ending).unwrap();
        let session = FormatSession::new(options.into());
        let document = session.decode(&bytes).unwrap();
        assert_eq!(document.print(session.print_options()), source);
    }
}

fn range_edit(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
) -> Option<FormatEdit> {
    range_edit_in(source, requested, options, Lang::Js)
}

fn range_edit_in(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
    lang: Lang,
) -> Option<FormatEdit> {
    let parser = ParserOptions {
        lang,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..Default::default()
    };
    let allocator = Allocator::default();
    let parsed = Parser::init(&allocator, source, parser, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    let requested = requested.into();
    let edit = format_range(source, requested, parser, options).unwrap();
    assert_eq!(
        edit,
        format_ast_range(&parsed.ast, requested, options).unwrap()
    );
    edit
}

fn text_range(source: &str, selected: &str) -> Range<u32> {
    let start = source.find(selected).unwrap() as u32;
    (start..start + selected.len() as u32).into()
}

fn apply_edit(source: &str, edit: FormatEdit) -> String {
    let mut result = source.to_owned();
    edit.apply_to(&mut result);
    result
}

fn statement_count(source: &str) -> usize {
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        source,
        ParserOptions::default(),
        NoTokenParserConfig,
    )
    .parse();
    assert!(parsed.diagnostics.is_empty());
    // SAFETY: The program and its body belong to this parse.
    let ast = unsafe { parsed.ast.ast() };
    ast.root_program().body(ast).len()
}

#[test]
fn range_formatting() {
    let options = FormatOptions::prettier();
    let source = "const first=1;\nconst second=2;";
    let edit = range_edit(source, 0..14, options).unwrap();
    assert_eq!(edit.source_range, (0..14).into());
    assert_eq!(
        apply_edit(source, edit),
        "const first = 1;\nconst second=2;"
    );

    let edit = range_edit(source, 6..11, options).unwrap();
    assert_eq!(edit.source_range, (0..14).into());
    assert_eq!(edit.replacement, "const first = 1;");

    let source = "function f( ){\r\n    const first=1;\r\n    const second=2;\r\n}";
    let edit = range_edit(source, text_range(source, "second"), options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "function f( ){\r\n    const first=1;\r\n    const second = 2;\r\n}"
    );

    let source = "function f( ){ before();\n// keep\nafter(); }";
    assert_eq!(
        range_edit(source, text_range(source, "// keep"), options),
        None
    );

    let narrow = FormatOptions {
        line_width: 21,
        ..options
    };
    let source = "function f( ){\n    call(first,second);\n}";
    let edit = range_edit(source, text_range(source, "first"), narrow).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "function f( ){\n    call(\n      first,\n      second,\n    );\n}"
    );

    let source = "const a=1; const b=2; const c=3;";
    let edit = range_edit(source, 6..18, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "const a = 1;\nconst b = 2; const c=3;"
    );

    let source = "// prettier-ignore\nconst x={  a:1 };\nconst y=2;";
    assert_eq!(range_edit(source, text_range(source, "a:1"), options), None);

    let source = "const x=/* prettier-ignore */ {   a:1 };\nconst y=2;";
    assert_eq!(range_edit(source, text_range(source, "a:1"), options), None);

    let source = "type T=/* prettier-ignore */ {   value:string };";
    assert_eq!(
        range_edit_in(source, text_range(source, "value"), options, Lang::Ts),
        None
    );

    let source = "const π=1;\r\nconst x=2; // comment\r\nconst y=3;";
    let start = source.find("x=2").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "const π=1;\r\nconst x = 2; // comment\r\nconst y=3;"
    );
}

#[test]
fn range_blocks() {
    let options = FormatOptions::prettier();
    let source = "const f = (x) => // keep\n{\n  work( x );\n}";
    let start = source.find('{').unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(edit.source_range, (start..source.len() as u32).into());
    assert_eq!(
        apply_edit(source, edit),
        "const f = (x) => // keep\n{\n  work(x);\n}"
    );
    let start = source.find("work").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(edit.source_range.start, start);
    assert_eq!(
        apply_edit(source, edit),
        source.replace("work( x )", "work(x)")
    );

    let source = "switch(x){ case 1: // keep\n {\n  work( x );\n } }";
    let start = source.find("work").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        source.replace("work( x )", "work(x)")
    );

    let source = "function f() { // note\n    // about a\n    a( );\n    b( );\n}";
    let start = source.find("a(").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(
        edit.source_range.start,
        source.find("// about").unwrap() as u32
    );
    assert_eq!(apply_edit(source, edit), source.replace("a( )", "a()"));

    let source = "function outer(){ class C {  method(){call( );} } }";
    let start = source.find("  method").unwrap() as u32;
    assert_eq!(range_edit(source, start..start + 2, options), None);

    let source = "function f(){ /* two  words */ call( ); }";
    let start = source.find("  words").unwrap() as u32;
    assert_eq!(range_edit(source, start..start + 2, options), None);

    let source = "// prettier-ignore\nfunction f(){ a( );  b( ); }";
    let start = source.find("  b").unwrap() as u32;
    assert_eq!(range_edit(source, start..start + 2, options), None);
}

#[test]
fn range_static_blocks() {
    let options = FormatOptions::prettier();
    let source = "class C{\n  static {\n    let x=1;\n    use( x );\n  }\n  foo( ){return 2}\n}";
    let open = (source.find("static {").unwrap() + "static ".len()) as u32;
    let close = (source.find("\n  }").unwrap() + "\n  ".len()) as u32;

    let start = source.find("    use").unwrap() as u32;
    let edit = range_edit(source, start..start + 2, options).unwrap();
    assert_eq!(edit.source_range, (open..close + 1).into());
    assert_eq!(
        apply_edit(source, edit),
        "class C{\n  static {\n    let x = 1;\n    use(x);\n  }\n  foo( ){return 2}\n}"
    );

    for brace in [open, close] {
        let edit = range_edit(source, brace..brace + 1, options).unwrap();
        assert_eq!(edit.source_range, (0..source.len() as u32).into());
    }

    let edit = range_edit(source, text_range(source, "use"), options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        source.replace("use( x )", "use(x)")
    );
}

#[test]
fn range_indentation() {
    let narrow = FormatOptions {
        indent_width: IndentWidth::try_from(4).unwrap(),
        line_width: 23,
        ..FormatOptions::default()
    };
    let wide = FormatOptions {
        line_width: 24,
        ..narrow
    };
    let source = "function f( ){\n \tcall(first,second);\n}";
    let start = source.find("first").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, narrow).unwrap();
    assert_eq!(edit.original_text(source), "\n \tcall(first,second);");
    assert_eq!(
        apply_edit(source, edit),
        "function f( ){\n\tcall(\n\t\tfirst,\n\t\tsecond,\n\t);\n}"
    );

    let edit = range_edit(source, start..start + 1, wide).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "function f( ){\n\tcall(first, second);\n}"
    );

    let source = "  foo( );\tcall(first,second);";
    let edit = range_edit(source, text_range(source, "first"), wide).unwrap();
    assert_eq!(edit.original_text(source), "call(first,second);");

    let source = "\tcall(first,second);\nother( );";
    let edit = range_edit(source, text_range(source, "first"), wide).unwrap();
    assert_eq!(apply_edit(source, edit), "call(first, second);\nother( );");

    let source = "\u{feff} \t{\tcall(first,second);}";
    let exact = FormatOptions {
        line_width: 26,
        ..wide
    };
    let edit = range_edit(source, text_range(source, "first"), exact).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "\u{feff} \t{\tcall(first, second);}"
    );

    let edit = range_edit(source, text_range(source, "first"), wide).unwrap();
    assert_eq!(edit.replacement, "call(\n\t\tfirst,\n\t\tsecond,\n\t);");
}

#[test]
fn range_statement_boundaries() {
    let options = FormatOptions {
        semicolons: Semicolons::AsNeeded,
        ..FormatOptions::prettier()
    };
    let source = "const x=1;\nconst y=2;";
    let end = source.find('\n').unwrap() as u32;
    let edit = range_edit(source, 0..end, options).unwrap();
    assert_eq!(apply_edit(source, edit), "const x = 1\nconst y=2;");

    let source = "const a=1\n;[1].map(f)\nconst b=2";
    let edit = range_edit(source, 0..9, options).unwrap();
    assert_eq!(edit.source_range, (0..9).into());
    let result = apply_edit(source, edit);
    assert_eq!(result, "const a = 1\n;[1].map(f)\nconst b=2");
    assert_eq!(statement_count(&result), 3);

    let edit = range_edit(source, 0..11, options).unwrap();
    assert_eq!(edit.source_range, (0..11).into());
    let result = apply_edit(source, edit);
    assert_eq!(result, "const a = 1;[1].map(f)\nconst b=2");
    assert_eq!(statement_count(&result), 3);

    let source = "const xs=get();\n[0].forEach(log);";
    let end = source.find('\n').unwrap() as u32;
    let edit = range_edit(source, 0..end, options).unwrap();
    let result = apply_edit(source, edit);
    assert_eq!(result, "const xs = get();\n[0].forEach(log);");
    assert_eq!(statement_count(&result), 2);

    let source = "init( )\n/** @param {number} x */\nx=>x";
    let edit = range_edit(source, 0..4, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "init()\n/** @param {number} x */\nx=>x"
    );

    let source = "run( )\n// Process each item.\n;[1,2].forEach(log)";
    for options in [options, FormatOptions::prettier()] {
        let edit = range_edit(source, 0..3, options).unwrap();
        let result = apply_edit(source, edit);
        assert_eq!(result, source.replace("run( )", "run()"));
        assert_eq!(statement_count(&result), 2);
    }

    let source = "const x=get();\n[ 0 ].forEach(log);";
    let start = source.find('[').unwrap() as u32;
    let edit = range_edit(source, start..source.len() as u32, options).unwrap();
    let result = apply_edit(source, edit);
    assert_eq!(result, "const x=get();\n[0].forEach(log)");
    assert_eq!(statement_count(&result), 2);

    let source = "foo()\nx=>x";
    let start = source.find('x').unwrap() as u32;
    let edit = range_edit(
        source,
        start..source.len() as u32,
        FormatOptions::prettier(),
    )
    .unwrap();
    let result = apply_edit(source, edit);
    assert_eq!(result, "foo()\n;(x) => x;");
    assert_eq!(statement_count(&result), 2);

    let source = "switch(x){case 0: f( 1 ); default: g();}";
    let start = source.find("f(").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "switch(x){case 0: f(1); default: g();}"
    );

    let source = "'use strict'; ; 'ordinary string';";
    let edit = range_edit(source, 1..4, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "\"use strict\"; ; 'ordinary string';"
    );

    let source = "function f(){ 'use strict'; ; 'ordinary string'; }";
    let start = source.find("; ;").unwrap() as u32 + 2;
    assert_eq!(range_edit(source, start..start + 1, options), None);
}

#[test]
fn range_statement_start() {
    let always = FormatOptions::prettier();
    let as_needed = FormatOptions {
        semicolons: Semicolons::AsNeeded,
        ..always
    };

    for (options, terminator) in [(always, ";"), (as_needed, "")] {
        let select = |source: &str, marker: &str| {
            let start = source.rfind(marker).unwrap() as u32;
            let edit = range_edit(source, start..source.len() as u32, options).unwrap();
            assert_eq!(edit.source_range, (start..source.len() as u32).into());
            let result = apply_edit(source, edit);
            assert_eq!(statement_count(&result), statement_count(source));
            result
        };

        let result = select("class A {}\n[ 1 ].map(f)", "[");
        assert_eq!(result, format!("class A {{}}\n[1].map(f){terminator}"));

        let result = select("function setup() {}\nx => x", "x =>");
        assert_eq!(
            result,
            format!("function setup() {{}}\n(x) => x{terminator}")
        );

        let result = select("if (ready) { init(); }\nx => x", "x =>");
        assert_eq!(
            result,
            format!("if (ready) {{ init(); }}\n(x) => x{terminator}")
        );

        let result = select("if (ready) init()\nx => x", "x =>");
        assert_eq!(result, format!("if (ready) init()\n;(x) => x{terminator}"));

        let source = "init( ) // setup\n/** @param {number} x */\nx=>x";
        let edit = range_edit(source, text_range(source, "x=>x"), options).unwrap();
        assert_eq!(edit.source_range.start, "init( )".len() as u32);
        let result = apply_edit(source, edit);
        assert_eq!(
            result,
            format!("init( ); // setup\n/** @param {{number}} x */\n(x) => x{terminator}")
        );
        assert_eq!(statement_count(&result), 2);

        let source = "init( ) // setup\n/*#__PURE__*/\nx=>x";
        let edit = range_edit(source, text_range(source, "x=>x"), options).unwrap();
        let result = apply_edit(source, edit);
        assert_eq!(
            result,
            format!("init( ); // setup\n/*#__PURE__*/\n(x) => x{terminator}")
        );

        let source = "init( ) // setup\n/*#__PURE__*/ x=>x";
        let edit = range_edit(source, text_range(source, "x=>x"), options).unwrap();
        let result = apply_edit(source, edit);
        assert_eq!(
            result,
            format!("init( ) // setup\n;/*#__PURE__*/ (x) => x{terminator}")
        );

        let result = select("const onReady = function() {}\nx => x", "x =>");
        assert_eq!(
            result,
            format!("const onReady = function() {{}}\n;(x) => x{terminator}")
        );

        let result = select("if (ready) {}\n;[ 1 ].map(f)", "[");
        assert_eq!(result, format!("if (ready) {{}}\n;[1].map(f){terminator}"));

        let source = "f( 1 ); /* prettier-ignore */ /* note */ /** @type {Fn} */ (g)( 2 );";
        assert_eq!(range_edit(source, text_range(source, "1"), options), None);
        let result = select(source, "(g)");
        assert_eq!(
            result,
            format!(
                "f( 1 ); /* prettier-ignore */ /* note */ /** @type {{Fn}} */ (g)(2){terminator}"
            )
        );

        let source =
            "f( 1 ); /* prettier-ignore */ /** @type {Fn} */ /* prettier-ignore */ (g)( 2 );";
        assert_eq!(range_edit(source, text_range(source, "1"), options), None);
        assert_eq!(range_edit(source, text_range(source, "2"), options), None);

        let source = "f( 1 ); // note\n; // prettier-ignore\ng( 2 );";
        assert_eq!(range_edit(source, text_range(source, "1"), options), None);
        let result = select(source, "g(");
        assert_eq!(
            result,
            format!("f( 1 ); // note\n; // prettier-ignore\ng(2){terminator}")
        );

        let source = "f( 1 );\n/* prettier-ignore */\n; /* prettier-ignore */\ng( 2 );";
        assert_eq!(range_edit(source, text_range(source, "1"), options), None);
        assert_eq!(range_edit(source, text_range(source, "2"), options), None);

        let source = "f( 1 ); /* prettier-ignore */ /** Run. */ ; g( 2 );";
        assert_eq!(range_edit(source, text_range(source, "1"), options), None);
        let result = select(source, "g(");
        assert_eq!(
            result,
            format!("f( 1 ); /* prettier-ignore */ /** Run. */ ; g(2){terminator}")
        );

        let source = "f( 1 );\n/* prettier-ignore */ /** Run. */ ; g( 2 );";
        assert_eq!(range_edit(source, text_range(source, "2"), options), None);
    }
}

#[test]
fn range_offsets() {
    let options = FormatOptions::prettier();
    let parser = ParserOptions::default();
    let source = "\u{feff}const π=1;\r\n";
    let edit = range_edit(source, 0..source.len() as u32, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        format(source, parser, options).unwrap()
    );

    let empty = range_edit(source, 3..3, options);
    assert_eq!(empty, None);

    let unchanged = range_edit("const x = 1;\n", 0..5, options);
    assert_eq!(unchanged, None);

    let invalid = format_range(source, 1..2, parser, options);
    assert!(matches!(
        invalid,
        Err(FormatRangeError::InvalidRange { .. })
    ));

    let reversed = Range { start: 3, end: 0 };
    let invalid = format_range(source, reversed, parser, options);
    assert!(matches!(
        invalid,
        Err(FormatRangeError::InvalidRange { requested, source_len })
            if requested == reversed && source_len == source.len()
    ));

    let invalid = format_range(source, 0..u32::MAX, parser, options);
    assert!(matches!(
        invalid,
        Err(FormatRangeError::InvalidRange { .. })
    ));

    let invalid = format_range("const a=1;\nconst =;", 0..5, parser, options);
    assert!(matches!(
        invalid,
        Err(FormatRangeError::Format(error)) if matches!(error.kind(), FormatErrorKind::Parse(_))
    ));
}

#[test]
fn edited_jsx_text() {
    fn format_edited(source: &str) -> String {
        let allocator = Allocator::new();
        let producer = EcmaDocumentProducer::new(ParserOptions {
            lang: Lang::Tsx,
            decode_jsx_html_entities: true,
            ..Default::default()
        });
        let mut program = producer.parse(&allocator, source).unwrap();
        program.with_mut(|ast| {
            let statement = ast.root_program().body(ast).get_node(ast, 0).unwrap();
            let expression = statement
                .as_expression_statement(ast)
                .unwrap()
                .expression(ast);
            let element = expression.as_jsx_element(ast).unwrap();
            let child = element.children(ast).get_node(ast, 0).unwrap();
            let text = child.as_jsx_text(ast).unwrap();
            assert_eq!(ast.get_utf8(text.value(ast)), "a&b");
            let value = ast.add_utf8("x");
            text.set_value(ast, value);
        });
        format_ast(&program, FormatOptions::prettier()).unwrap()
    }

    assert_eq!(format_edited("<p>a&b</p>;"), "<p>x</p>;\n");

    assert_eq!(format_edited("<p>a&amp;b</p>;"), "<p>x</p>;\n");
}

#[test]
fn edited_numeric_literal() {
    let allocator = Allocator::new();
    let parser = ParserOptions {
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..Default::default()
    };
    let mut parsed = Parser::init(&allocator, "0x10;", parser, NoTokenParserConfig).parse();
    // SAFETY: The handle comes from this program. Editing the value clears its source spelling.
    let ast = unsafe { parsed.ast.ast_mut() };
    let statement = ast.root_program().body(ast).get_node(ast, 0).unwrap();
    let expression = statement
        .as_expression_statement(ast)
        .unwrap()
        .expression(ast);
    expression
        .as_numeric_literal(ast)
        .unwrap()
        .set_value(ast, 2.5);

    let options = FormatOptions::prettier();
    let output = format_ast(&parsed.ast, options).unwrap();
    assert_eq!(output, "2.5;\n");

    let edit = format_ast_range(&parsed.ast, 1..3, options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.source_range, (0..5).into());
    assert_eq!(edit.replacement, "2.5;");
}

fn is_unsupported<T>(result: &Result<T, FormatError>) -> bool {
    result
        .as_ref()
        .is_err_and(|error| matches!(error.kind(), FormatErrorKind::Unsupported { .. }))
}

#[test]
fn nesting_limits() {
    let parser = ParserOptions::default();
    let depth = 256;

    let input = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(is_unsupported));

    let input = format!("{}1{}", "f(".repeat(depth), ")".repeat(depth));
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(is_unsupported));

    let input = format!("{};{}", "{".repeat(depth), "}".repeat(depth));
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(is_unsupported));

    let input = format!("{};", "if (value)".repeat(depth));
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(is_unsupported));

    let input = format!(
        "let {}value{} = source;",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(is_unsupported));

    let input = format!(
        "{}value{} = source;",
        "(/** @type {any} */ ".repeat(depth),
        ")".repeat(depth)
    );
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(is_unsupported));

    let typescript = ParserOptions {
        lang: Lang::Ts,
        ..parser
    };
    let input = format!("type T = {}number{};", "(".repeat(depth), ")".repeat(depth));
    let result = formatting_results(&input, typescript);
    assert!(result.iter().all(is_unsupported));

    let input = format!("type T = Root{};", ".Member".repeat(depth));
    let result = formatting_results(&input, typescript);
    assert!(result.iter().all(is_unsupported));

    let jsx = ParserOptions {
        lang: Lang::Jsx,
        ..parser
    };
    let input = format!("{}value{}", "<>".repeat(depth), "</>".repeat(depth));
    let result = formatting_results(&input, jsx);
    assert!(result.iter().all(is_unsupported));
}

#[test]
fn nesting_controls() {
    let parser = ParserOptions::default();
    let options = FormatOptions::prettier();
    let input = format!("{}1{}", "[".repeat(8), "]".repeat(8));
    let result = formatting_results(&input, parser);
    for output in result {
        let output = output.unwrap();
        assert_eq!(format(&output, parser, options).unwrap(), output);
    }

    let input = "f(1);\n".repeat(256);
    let result = formatting_results(&input, parser);
    assert!(result.iter().all(Result::is_ok));

    let typescript = ParserOptions {
        lang: Lang::Ts,
        ..parser
    };
    let input = format!("type T = {}number{};", "Box<".repeat(64), ">".repeat(64));
    let result = formatting_results(&input, typescript);
    for output in result {
        let output = output.unwrap();
        assert_eq!(format(&output, typescript, options).unwrap(), output);
    }

    let session = FormatSession::new(options.into());
    let producer = EcmaDocumentProducer::new(parser);
    let syntax = SyntaxOptions::from(options);
    let input = format!("{}1{}", "[".repeat(256), "]".repeat(256));
    let result = session.produce(&producer, &input, &syntax);
    assert!(is_unsupported(&result));

    let document = session
        .produce(&producer, "const value=1", &syntax)
        .unwrap();
    assert_eq!(
        document.print(session.print_options()),
        "const value = 1;\n"
    );
}

fn assert_available_round_trips(results: [Result<String, FormatError>; 3], parser: ParserOptions) {
    for result in results {
        match result {
            Ok(first) => {
                for second in formatting_results(&first, parser) {
                    assert_eq!(second.unwrap(), first);
                }
            }
            Err(error) => assert!(matches!(error.kind(), FormatErrorKind::Unsupported { .. })),
        }
    }
}

#[test]
fn nesting_round_trips() {
    let parser = ParserOptions::default();

    let input = "!function(){return/*#__PURE__*/f(),a}";
    let result = formatting_results(input, parser);
    assert!(result.iter().all(Result::is_ok));
    assert_available_round_trips(result, parser);

    let input = format!("{}function(){{return/*#__PURE__*/f(),a}}", "!".repeat(28));
    let result = formatting_results(&input, parser);
    assert_available_round_trips(result, parser);

    let input = format!("{}function(){{return/*#__PURE__*/f(),a}}", "!".repeat(124));
    let result = formatting_results(&input, parser);
    assert_available_round_trips(result, parser);
}

#[test]
fn host_documents() {
    let layout = PrintOptions {
        indent_width: IndentWidth::try_from(4).unwrap(),
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    let session = FormatSession::new(layout);
    let source = String::from("function f():string{return 'λ'}");
    let document = {
        let parser_options = ParserOptions {
            lang: Lang::Ts,
            ..ParserOptions::default()
        };
        let producer = EcmaDocumentProducer::new(parser_options);
        let syntax = SyntaxOptions {
            semicolons: Semicolons::AsNeeded,
            quote_style: QuoteStyle::Single,
            ..SyntaxOptions::default()
        };
        session.produce(&producer, &source, &syntax).unwrap()
    };
    assert_eq!(
        document.print(layout),
        "function f(): string {\r\n    return 'λ'\r\n}\r\n"
    );

    let producer = EcmaDocumentProducer::default();
    let syntax = SyntaxOptions::default();
    let invalid = session.produce(&producer, "const = ;", &syntax);
    assert!(invalid.is_err_and(|error| matches!(error.kind(), FormatErrorKind::Parse(_))));

    let next = session
        .produce(&producer, "const value=1", &syntax)
        .unwrap();
    assert_eq!(next.print(layout), "const value = 1;\r\n");
}

fn assert_layout_independent_document(source: &str) {
    let parser = ParserOptions::default();
    let standard = FormatOptions::prettier();
    let indented = FormatOptions {
        indent_width: IndentWidth::try_from(4).unwrap(),
        ..standard
    };
    let bytes =
        format_to_doc_buffer(source, parser, standard.into(), standard.line_ending).unwrap();
    for base in [standard, indented] {
        let narrow = FormatOptions {
            line_width: 20,
            ..base
        };
        let wide = FormatOptions {
            line_width: 120,
            ..base
        };
        let tabs = FormatOptions {
            indent_style: IndentStyle::Tab,
            ..narrow
        };
        for options in [narrow, wide, tabs] {
            let session = FormatSession::new(options.into());
            let rebuilt = session
                .produce(&EcmaDocumentProducer::new(parser), source, &options.into())
                .unwrap();
            assert_eq!(rebuilt.encode(), bytes);
            let reprinted = session
                .decode(&bytes)
                .unwrap()
                .print(session.print_options());
            assert_eq!(reprinted, format(source, parser, options).unwrap());
        }
    }
}

#[test]
fn chain_documents() {
    assert_layout_independent_document("app.use(router).configure([{ cache: value }]);");

    assert_layout_independent_document("app.use(router).listen(3000).close();");

    assert_layout_independent_document(
        "service.get(key).set({ cache: value, retry: retryCount });",
    );

    assert_layout_independent_document(
        "config.plugin(name).use(Plugin, [{ cache: options('use-it') }]);",
    );

    assert_layout_independent_document("config.plugin(name).use({ value: enabled ? on : off });");
}

#[test]
fn embedded_chain_documents() {
    use swc_next_formatter::{markdown, markup};

    let layout = PrintOptions {
        line_width: 24,
        indent_width: 4.try_into().unwrap(),
        ..PrintOptions::default()
    };
    let markdown = markdown::FormatOptions {
        layout,
        ..Default::default()
    };
    let markup = markup::FormatOptions {
        layout,
        ..Default::default()
    };

    let source = "> ```js\n> app.use(router).listen(3000).close();\n> ```";
    let output = markdown::format(source, markdown).unwrap();
    assert_eq!(
        output,
        "> ```js\n> app.use(router)\n>     .listen(3000)\n>     .close();\n> ```\n"
    );

    let source = "<script>app.use(router).listen(3000).close();</script>";
    let output = markup::format(source, markup).unwrap();
    assert_eq!(
        output,
        "<script>\n    app.use(router)\n        .listen(3000)\n        .close();\n</script>\n"
    );
}

struct EcmaDispatcher {
    producer: EcmaDocumentProducer,
    syntax: SyntaxOptions,
}

impl EmbeddedDispatcher for EcmaDispatcher {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        if request.language != "typescript" || context.input_kind() != InputKind::Document {
            return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
        }
        match context
            .produce(&self.producer, request.source, &self.syntax)
            .map_err(FormatError::into_kind)
        {
            Ok(document) => Ok(DispatchOutcome::Formatted(document)),
            Err(FormatErrorKind::Embedded(error)) => Err(error),
            Err(FormatErrorKind::Parse(_) | FormatErrorKind::Unsupported { .. }) => {
                Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported))
            }
        }
    }
}

fn embed_ecma<'a>(
    context: FormatContext<'a, '_>,
    source: impl Into<Cow<'a, str>>,
    input_kind: InputKind,
) -> DispatchOutcome<Doc<'a>> {
    context
        .embed_text("typescript", input_kind, source)
        .unwrap()
}

#[test]
fn host_embedding() {
    let layout = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    let session = FormatSession::new(layout);
    let dispatcher = EcmaDispatcher {
        producer: EcmaDocumentProducer::new(ParserOptions {
            lang: Lang::Ts,
            ..ParserOptions::default()
        }),
        syntax: SyntaxOptions {
            semicolons: Semicolons::AsNeeded,
            ..SyntaxOptions::default()
        },
    };
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let source = String::from("const value:number=1");
    let result = embed_ecma(context, source, InputKind::Document);
    let DispatchOutcome::Formatted(document) = result else {
        panic!("expected a formatted document")
    };
    let mut writer = Writer::new(context.allocator());
    writer.text("```ts");
    writer.hard_line();
    writer.write_doc(&document);
    writer.hard_line();
    writer.text("```");
    assert_eq!(
        writer.finish().print(layout),
        "```ts\r\nconst value: number = 1\r\n```"
    );

    let invalid = embed_ecma(context, "const = ;", InputKind::Document);
    assert!(matches!(
        invalid,
        DispatchOutcome::Fallback(FallbackReason::Unsupported)
    ));

    let fragment = embed_ecma(context, "value: number", InputKind::Fragment);
    assert!(matches!(
        fragment,
        DispatchOutcome::Fallback(FallbackReason::Unsupported)
    ));
}

#[test]
fn javascript_template_dispatch() {
    use swc_next_formatter::{BuiltinFormatters, js::format_with_dispatcher};
    use swc_next_formatter_host::EmbeddedErrorKind;

    let parser = ParserOptions {
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..Default::default()
    };
    let options = FormatOptions::prettier();
    let builtins = BuiltinFormatters::default();

    let source = "markdown`\n    \\`code\\` and \\${literal}\n\n    * one\n`";
    let output = format_checked(source, parser, options);
    assert_eq!(
        output,
        "markdown`\n  \\`code\\` and \\${literal}\n\n  - one\n`;\n"
    );

    let source = "md`\n    \\`\\`\\`js\n    const n=1\n    \\`\\`\\`\n`";
    let output = format_checked(source, parser, options);
    assert_eq!(output, "md`\n  ~~~js\n  const n = 1;\n  ~~~\n`;\n");

    let nested = "const B = `${p => p.active && md`# hi`}`;";
    let output = format_checked(nested, parser, options);
    assert_eq!(
        output,
        "const B = `${(p) =>\n  p.active &&\n  md`\n# hi\n  `}`;\n"
    );

    let narrow = FormatOptions {
        line_width: 30,
        ..options
    };
    let nested = "const B = `${aVeryLongName && md``}`;";
    let output = format_checked(nested, parser, narrow);
    assert_eq!(output, "const B = `${aVeryLongName && md``}`;\n");

    let limited = EmbeddedOptions {
        max_depth: 1,
        ..Default::default()
    };
    let result = format_with_dispatcher(source, parser, options, &builtins, limited);
    assert!(
        matches!(result.map_err(FormatError::into_kind), Err(FormatErrorKind::Embedded(e)) if e.kind() == EmbeddedErrorKind::DepthLimit { max_depth: 1 })
    );

    let disabled = EmbeddedOptions {
        enabled: false,
        ..limited
    };
    let output = format_with_dispatcher(source, parser, options, &builtins, disabled).unwrap();
    assert_eq!(output, format!("{source};\n"));

    let source = "const a=md`* before`;\nfunction f(){\n  return md`\n    * after\n  `;\n}\n";
    let start = source.find("after").unwrap() as u32;
    let edit = range_edit(source, start..start + 1, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        source.replace("* after", "- after")
    );

    let edit = range_edit(source, 0..source.len() as u32, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        format(source, parser, options).unwrap()
    );

    let single = FormatOptions {
        quote_style: QuoteStyle::Single,
        ..options
    };
    let source = "md`\n  [link](https://example.com \"title\")\n`";
    let output = format_checked(source, parser, single);
    assert_eq!(output, "md`\n  [link](https://example.com 'title')\n`;\n");
    let edit = range_edit(source, 0..source.len() as u32, single).unwrap();
    assert_eq!(apply_edit(source, edit), output);
}

#[test]
fn css_templates() {
    let parser = ParserOptions::default();
    let options = FormatOptions::prettier();

    let narrow = FormatOptions {
        line_width: 25,
        ..options
    };
    let output = format_checked("css`transform:${translate}(30px)`", parser, narrow);
    assert!(output.contains("${translate}("));

    let output = format_checked("css`transform:${translate} (30px)`", parser, narrow);
    assert!(!output.contains("${translate}("));

    let source = "css`color:${a+b};`";
    let output = format_checked(source, parser, options);
    assert_eq!(output, "css`\n  color: ${a + b};\n`;\n");

    let output = format_checked("css`:host(.${name}:hover){color:red}`", parser, options);
    assert!(output.contains(":host(.${name}:hover) {"));

    let source = "css`@supports (selector(.${name}:hover)){color:red}`";
    let output = format_checked(source, parser, options);
    assert!(output.contains("@supports (selector(.${name}:hover)) {"));

    let output = format_checked(
        "styled.button`width:${n}px;color:${p=>p.fg}`",
        parser,
        options,
    );
    assert_eq!(
        output,
        "styled.button`\n  width: ${n}px;\n  color: ${(p) => p.fg};\n`;\n"
    );

    let output = format_checked("css`.${name}{content:'${left}-${right}'}`", parser, options);
    assert_eq!(
        output,
        "css`\n  .${name} {\n    content: '${left}-${right}';\n  }\n`;\n"
    );

    let single = FormatOptions {
        quote_style: QuoteStyle::Single,
        ..options
    };
    let source = "css`content:\"size: ${text}\";font-family:\"label\"`";
    let output = format_checked(source, parser, single);
    assert!(output.contains("content: \"size: ${text}\";"));
    assert!(output.contains("font-family: 'label';"));

    let output = format_checked("css`--x: ${a // note\n};`", parser, options);
    assert_eq!(output, "css`\n  --x: ${\n    a // note\n  };\n`;\n");

    let output = format_checked(
        "css`${base}\n${shared}\n@media (width:${n}px){color:red}`",
        parser,
        options,
    );
    assert_eq!(
        output,
        "css`\n  ${base}\n  ${shared}\n  @media (width: ${n}px) {\n    color: red;\n  }\n`;\n"
    );

    let output = format_checked("css`/*${note}*/color:${theme}`", parser, options);
    assert_eq!(output, "css`\n  /*${note}*/\n  color: ${theme};\n`;\n");

    let output = format_checked("css`font: ${weight} ${size} ${family}\n`", parser, options);
    assert_eq!(output, "css`\n  font: ${weight} ${size} ${family};\n`;\n");

    let output = format_checked("css`${base};${extra};color:red`", parser, options);
    assert_eq!(output, "css`\n  ${base};\n  ${extra};\n  color: red;\n`;\n");

    let output = format_checked("css`a{${reset};/*note*/color:red}`", parser, options);
    assert_eq!(
        output,
        "css`\n  a {\n    ${reset}; /*note*/\n    color: red;\n  }\n`;\n"
    );

    let output = format_checked(
        "css`/* prettier-ignore */ ${reset};color:red`",
        parser,
        options,
    );
    assert_eq!(
        output,
        "css`\n  /* prettier-ignore */\n  ${reset};\n  color: red;\n`;\n"
    );

    let output = format_checked("css`prefix-${name};color:red`", parser, options);
    assert_eq!(output, "css`prefix-${name};color:red`;\n");

    let output = format_checked("css`${prop}:\n${value}`", parser, options);
    assert_eq!(output, "css`\n  ${prop}: ${value}\n`;\n");

    let output = format_checked("css`${prop}:${value};`", parser, options);
    assert_eq!(output, "css`\n  ${prop}: ${value};\n`;\n");

    let output = format_checked("css`${prefix}\ncolor:${value}`", parser, options);
    assert_eq!(output, "css`\n  ${prefix}\n  color: ${value}\n`;\n");

    let output = format_checked("css`${prefix}\ncolor:red;width:${n}px`", parser, options);
    assert_eq!(
        output,
        "css`\n  ${prefix}\n  color: red;\n  width: ${n}px;\n`;\n"
    );

    let output = format_checked(
        "css`.${name}:hover,.${name}:focus{color:red}`",
        parser,
        options,
    );
    assert_eq!(
        output,
        "css`\n  .${name}:hover,.${name}:focus {\n    color: red;\n  }\n`;\n"
    );

    let output = format_checked("css`.x .${name}, .y .${name}{color:red}`", parser, options);
    assert!(output.contains(".x .${name}, .y .${name} {"));

    let output = format_checked("css`.x,.${name}{color:red}`", parser, options);
    assert!(output.contains(".x,\n  .${name} {"));

    let source = "const B=styled.button`${p=>p.active && css`color:red;`}`;";
    let output = format_checked(source, parser, options);
    assert!(output.contains("css`\n    color: red;\n  `"));

    let output = format_checked("css`a{color:${x+y}`", parser, options);
    assert_eq!(output, "css`a{color:${x + y}`;\n");

    let output = format_checked(r#"css`content:"\\f00e";`"#, parser, options);
    assert_eq!(output, "css`content:\"\\\\f00e\";`;\n");

    let source = "css`content:'\u{e000}0\u{e001}';color:${x}`";
    let output = format_checked(source, parser, options);
    assert_eq!(output, format!("{source};\n"));
}

#[test]
fn markup_templates() {
    let parser = ParserOptions::default();
    let options = FormatOptions::prettier();

    let output = format_checked("html` <p   >${a+b}</p>`", parser, options);
    assert_eq!(output, "html` <p>${a + b}</p>`;\n");

    let output = format_checked("html`<span   >ok</span> `", parser, options);
    assert_eq!(output, "html`<span>ok</span> `;\n");

    let source = "html`<script>f((${expr}) / 2);</script>`";
    let output = format_checked(source, parser, options);
    assert_eq!(output, "html`<script>\n  f((${expr}) / 2);\n</script>`;\n");

    let source = "html`<script>const x='${name}'</script>`";
    let output = format_checked(source, parser, options);
    assert!(output.contains("const x = \"${name}\";"));

    let source = r"html`<script>const t=html\`<i   >${outer}\${inner}</i>\`;</script>`";
    let output = format_checked(source, parser, options);
    assert!(output.contains(r"html\`<i>${outer}\${inner}</i>\`"));

    let source = r#"html`<i class="  a   ${b}  " style="color : red"></i>`"#;
    let output = format_checked(source, parser, options);
    assert!(output.contains(r#"class="  a   ${b}  " style="color: red""#));

    let source = r#"html`<i class="  a   b  " style="color : ${c}"></i>`"#;
    let output = format_checked(source, parser, options);
    assert!(output.contains(r#"class="a b" style="color : ${c}""#));

    let source = "@Component({template:`<p  >{{x+1}}</p>`}) class Card {}";
    let output = format_checked(
        source,
        ParserOptions {
            lang: Lang::Ts,
            ..parser
        },
        options,
    );
    assert!(output.contains("template: `<p>{{ x + 1 }}</p>`"));
}

#[test]
fn graphql_templates() {
    let parser = ParserOptions::default();
    let options = FormatOptions::prettier();

    let output = format_checked("gql`query{a} ${fragment}`", parser, options);
    assert_eq!(output, "gql`\n  query {\n    a\n  }\n  ${fragment}\n`;\n");

    let output = format_checked("graphql(schema, `query{one two}`)", parser, options);
    assert_eq!(
        output,
        "graphql(\n  schema,\n  `\n    query {\n      one\n      two\n    }\n  `,\n);\n"
    );

    let compact = FormatOptions {
        bracket_spacing: false,
        ..options
    };
    let output = format_checked("gql`{ f(x:{a:1 b:2}) }`", parser, compact);
    assert_eq!(output, "gql`\n  {\n    f(x: {a: 1, b: 2})\n  }\n`;\n");

    let output = format_checked(r#"gql`{ f(x:"\\n") }`"#, parser, options);
    assert_eq!(output, "gql`\n  {\n    f(x: \"\\\\n\")\n  }\n`;\n");

    let output = format_checked("gql`{ f(x:${user}) }`", parser, options);
    assert_eq!(output, "gql`{ f(x:${user}) }`;\n");

    let output = format_checked("gql`# ${user}`", parser, options);
    assert_eq!(output, "gql`# ${user}`;\n");
}

#[test]
fn markdown_template_syntax() {
    use swc_next_formatter::{BuiltinFormatters, js, markdown};

    let options = FormatOptions::prettier();
    let parser = ParserOptions::default();
    let embedded = EmbeddedOptions::default();
    let check = |host: &BuiltinFormatters, source: &str, expected: &str| {
        let format =
            |text| js::format_with_dispatcher(text, parser, options, host, embedded).unwrap();
        assert_eq!(format(source), expected);
        assert_eq!(format(expected), expected);
    };

    let mut host = BuiltinFormatters::from(options);
    host.markdown.extensions_mut().inline_math = markdown::InlineMath::SingleOrMore;
    check(&host, "md`$a *b* c$`;", "md`\n$a *b* c$\n`;\n");

    // With math fences disabled the fifth column is part of the code.
    host.markdown.extensions_mut().block_math = markdown::BlockMath::Off;
    check(
        &host,
        "md`\n $$\n\n     x\n\n $$\n`;",
        "md`\n$$\n\n     x\n\n$$\n`;\n",
    );

    let mut mdx = BuiltinFormatters::for_markdown(mdx_options().syntax);
    mdx.markdown.extensions_mut().alerts = true;
    check(&mdx, "md`$a *b* c$`;", "md`\n$a _b_ c$\n`;\n");
}

#[test]
fn markdown_template_layout() {
    let parser = ParserOptions {
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..Default::default()
    };
    let options = FormatOptions::prettier();
    let tabs = FormatOptions::default();
    let four_spaces = FormatOptions {
        indent_width: IndentWidth::try_from(4).unwrap(),
        ..options
    };
    for layout in [options, tabs, four_spaces] {
        let source = "md`\n    const x = 1;\n    const y = 2;\n`;\n";
        assert_eq!(format_checked(source, parser, layout), source);

        let source = "md`\n    # Setup\n    npm  ci\n    # Build\n    npm  run build\n`;\n";
        assert_eq!(format_checked(source, parser, layout), source);

        let output = format_checked("md`  Example:\n\n    npm install\n`;", parser, layout);
        assert_eq!(output, "md`\nExample:\n\n    npm install\n`;\n");

        let output = format_checked("md`\n  # Title\n`;", parser, layout);
        assert_eq!(output, "md`\n  # Title\n`;\n");

        let output = format_checked("markdown`\n  Hello world\n`;", parser, layout);
        assert_eq!(output, "markdown`\n  Hello world\n`;\n");

        let output = format_checked("md`\n # Title\n\n * one\n`;", parser, layout);
        assert_eq!(output, "md`\n # Title\n\n - one\n`;\n");

        let source = "md`\n   ~~~\n     x\n   ~~~\n`;\n";
        assert_eq!(format_checked(source, parser, layout), source);
    }

    let output = format_checked("md`# Title`.toString().trim();", parser, options);
    assert_eq!(output, "md`\n# Title\n`\n  .toString()\n  .trim();\n");

    let output = format_checked("md`\n`.toString().trim();", parser, options);
    assert_eq!(output, "md``.toString().trim();\n");

    let output = format_checked("a.d(md`\n`).e(md`Title`);", parser, options);
    assert_eq!(output, "a.d(md``).e(md`\nTitle\n`);\n");

    let source = "const x=1;\nrender(html`\n<b>Hi</b>\n`, {name});\n";
    let edit = range_edit(source, text_range(source, "Hi"), options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "const x=1;\nrender(html` <b>Hi</b> `, { name });\n"
    );

    let output = format_checked("render(1, md`Hi`, {name});", parser, options);
    assert_eq!(output, "render(\n  1,\n  md`\nHi\n  `,\n  { name },\n);\n");

    let source = "render([md`Hi`], {name});";
    let output = format_checked(source, parser, options);
    assert_eq!(
        output,
        "render(\n  [\n    md`\nHi\n    `,\n  ],\n  { name },\n);\n"
    );

    let source = "const x=1;\nrender([md`Hi`], {name});\n";
    let edit = range_edit(source, text_range(source, "Hi"), options).unwrap();
    assert_eq!(apply_edit(source, edit), format!("const x=1;\n{output}"));

    let output = format_checked("render(md``, {name});", parser, options);
    assert_eq!(output, "render(md``, { name });\n");

    let source = "function f() { return md`\n  # Title\n`; }";
    let output = format_checked(source, parser, options);
    assert_eq!(output, "function f() {\n  return md`\n  # Title\n  `;\n}\n");

    let source = "md`---\ntitle: Example\n---\n\n# Heading\n`;";
    let output = format_checked(source, parser, options);
    assert_eq!(output, format!("{source}\n"));

    let source = "const doc = md`  ---\n  title: A\n  ---\n  # Title\n`;\n";
    assert_eq!(format_checked(source, parser, options), source);

    let source = "const doc = md`\u{feff}---\ntitle: A\n---\n`;\n";
    assert_eq!(format_checked(source, parser, options), source);

    let source = "md`+++\ntitle = \"Home\"\n+++\n\n# Welcome`;";
    let output = format_checked(source, parser, options);
    assert_eq!(output, format!("{source}\n"));

    let source = "const doc = md`\n    \tnpm install\n        npm test\n`;\n";
    assert_eq!(format_checked(source, parser, options), source);

    let source = "md`\n\tconst input = read();\n    const output = parse(input);\n`;";
    let output = format_checked(source, parser, options);
    assert_eq!(output, format!("{source}\n"));

    let source = "md`~~~jsx\nconst el = <A>\\${1}</A>;\n~~~`;\n";
    let output = format_checked(source, parser, options);
    assert_eq!(output, source);
}

#[test]
fn javascript_template_host_errors() {
    use std::{error::Error, io};
    use swc_next_formatter::js::{format_range_with_dispatcher, format_with_dispatcher};
    use swc_next_formatter_host::{EmbeddedError, TemplateDocument, TemplateRequest};

    struct FailingGuest;
    impl EmbeddedDispatcher for FailingGuest {
        fn dispatch_template<'a>(
            &self,
            _: FormatContext<'a, '_>,
            _: TemplateRequest<'a, '_>,
        ) -> DispatchResult<TemplateDocument<'a>> {
            Err(EmbeddedError::new(io::Error::from_raw_os_error(42)))
        }
    }

    fn assert_provider_error(error: FormatError) {
        assert!(error.source().unwrap().is::<EmbeddedError>());
        let FormatErrorKind::Embedded(host) = error.into_kind() else {
            panic!("expected a host error")
        };
        let cause = host.source().unwrap().downcast_ref::<io::Error>().unwrap();
        assert_eq!(cause.raw_os_error(), Some(42));
    }

    let parser = ParserOptions::default();
    let options = FormatOptions::prettier();
    let embedded = EmbeddedOptions::default();
    let source = "function f() { return graphql(`query{x}`); }";
    let error =
        format_with_dispatcher(source, parser, options, &FailingGuest, embedded).unwrap_err();
    assert_provider_error(error);

    let start = source.find("query").unwrap() as u32;
    let error = format_range_with_dispatcher(
        source,
        start..start + 1,
        parser,
        options,
        &FailingGuest,
        embedded,
    )
    .unwrap_err();
    let FormatRangeError::Format(error) = error else {
        panic!("expected a formatter error")
    };
    assert_provider_error(error);
}

#[test]
fn native_template_fallback() {
    use std::cell::RefCell;
    use swc_next_formatter::BuiltinFormatters;
    use swc_next_formatter_host::{TemplateDocument, TemplateRequest};

    #[derive(Default)]
    struct Guest(RefCell<Vec<u32>>);
    impl EmbeddedDispatcher for Guest {
        fn dispatch_template<'a>(
            &self,
            context: FormatContext<'a, '_>,
            request: TemplateRequest<'a, '_>,
        ) -> DispatchResult<TemplateDocument<'a>> {
            self.0.borrow_mut().push(request.start);
            BuiltinFormatters::default().dispatch_template(context, request)
        }
    }

    let session = FormatSession::default();
    let guest = Guest::default();
    let context = session.context_with_dispatcher(&guest, EmbeddedOptions::default());
    let producer = EcmaDocumentProducer::default();
    let options = FormatOptions::prettier();
    let syntax = SyntaxOptions::from(options);
    let select = |source: &'static str, needle: &str| {
        let offset = source.find(needle).unwrap() as u32;
        context
            .produce_range(&producer, source, offset..offset + 1, &syntax)
            .unwrap()
            .unwrap()
            .into_document()
    };
    let has_labels = |doc: &_| {
        Writer::new(session.allocator())
            .import_doc(doc)
            .has_labels()
    };

    let source = "const B = styled.button`${p => p.active && css`color:{`}`;";
    let fallback = session
        .produce(&producer, source, &syntax)
        .unwrap()
        .print(options.into());
    let doc = context.produce(&producer, source, &syntax).unwrap();
    assert!(!has_labels(&doc));
    assert_eq!(doc.print(options.into()), fallback);
    assert_eq!(guest.0.take().len(), 2);

    let doc = select(source, "color");
    assert!(!has_labels(&doc));
    assert_eq!(doc.print(options.into()), fallback.trim_end());
    assert_eq!(guest.0.take().len(), 2);

    let source = "const before = md`before`;\nfunction f() { return css`color:${md`* one`}`; }";
    let edit = select(source, "one");
    assert!(edit.print(options.into()).contains("- one"));
    assert_eq!(
        guest.0.take(),
        [
            source.find("`* one").unwrap() as u32,
            source.find("`color").unwrap() as u32
        ]
    );

    let source = "const chain = a.d(css`\n  color: red;\n`).e(md`\n  * one\n`);";
    let doc = context.produce(&producer, source, &syntax).unwrap();
    assert!(doc.print(options.into()).contains("- one"));
    let mut calls = guest.0.take();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            source.find('`').unwrap() as u32,
            source.find("md`").unwrap() as u32 + 2
        ]
    );
}

fn format_checked(input: &str, parser: ParserOptions, options: FormatOptions) -> String {
    let allocator = Allocator::new();
    let parsed = Parser::init(&allocator, input, parser, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    let output = format(input, parser, options).unwrap();
    assert_eq!(format_ast(&parsed.ast, options).unwrap(), output);
    assert_eq!(format(&output, parser, options).unwrap(), output);
    output
}

fn format_ts_as_needed(source: &str) -> String {
    let ts = ParserOptions {
        lang: Lang::Ts,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let as_needed = FormatOptions {
        semicolons: Semicolons::AsNeeded,
        ..FormatOptions::prettier()
    };
    format_checked(source, ts, as_needed)
}

#[test]
fn delimited_ignore_comments() {
    let parser = ParserOptions {
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    for semicolons in [Semicolons::Always, Semicolons::AsNeeded] {
        let options = FormatOptions {
            semicolons,
            ..FormatOptions::prettier()
        };
        let check = |input| {
            let output = format_checked(input, parser, options);
            assert_eq!(output.matches("// prettier-ignore").count(), 1);
            output
        };

        let output = check("const value = import(resolve(  id ), // prettier-ignore  \n options);");
        assert!(output.contains("resolve(  id ), // prettier-ignore\n"));

        let output = check("send([ left, right ], // prettier-ignore\t\n [ next, value ]);");
        assert!(output.contains("[ left, right ], // prettier-ignore\n  [next, value]"));

        let output = check("send([ left, right ], // prettier-ignore\n [ next, value ]);");
        assert!(output.contains("[ left, right ], // prettier-ignore\n  [next, value]"));

        let output = check("send([ left, right ],\n // prettier-ignore  \n [ next, value ]);");
        assert!(output.contains("[left, right],\n  // prettier-ignore\n  [ next, value ]"));

        let source = "f( 1 ); /* prettier-ignore */ /* note */ /** @type {Fn} */ (g)( 2 );";
        let output = format_checked(source, parser, options);
        let (end, guard) = match semicolons {
            Semicolons::Always => (";", ""),
            Semicolons::AsNeeded => ("", ";"),
        };
        assert_eq!(
            output,
            format!(
                "f( 1 ){end} /* prettier-ignore */ /* note */\n{guard}/** @type {{Fn}} */ (g)(2){end}\n"
            )
        );

        let output = check("if (ok) f( 1 )\n; // prettier-ignore\ng( 2 );");
        assert!(output.contains("if (ok) f( 1 )"));
        assert!(output.contains("g(2)"));

        let output = check("do f( 1 ); while (ok)\n// prettier-ignore\n; // note\ng( 2 );");
        assert!(output.contains("f(1)"));
        assert!(output.contains("g( 2 )"));

        let output = check("send(f( 1 ) // note\n, // prettier-ignore\ng( 2 ));");
        assert!(output.contains("f( 1 ) // note\n  , // prettier-ignore\n  g(2)"));

        let output = check("const x=f( 1 ) // note\n, // prettier-ignore\ny=g( 2 );");
        assert!(output.contains("f( 1 )"));
        assert!(output.contains("g(2)"));

        let output = check("const o={ x:f( 1 )\n, // prettier-ignore\ny:g( 2 ) };");
        assert!(output.contains("x:f( 1 )"));
        assert!(output.contains("y: g(2)"));

        let source = "do {} while (ok)\n; /* prettier-ignore */ [  2 ].map(g);";
        let output = format_checked(source, parser, options);
        assert!(output.contains("/* prettier-ignore */ [  2 ].map(g)"));

        let output = check("class C { x=1+2 // note\n; // prettier-ignore\ny=3+4; }");
        assert!(output.contains("x=1+2 // note\n  ; // prettier-ignore\n  y = 3 + 4"));

        let output = check("class C { x=1+2;\n/* note */; // prettier-ignore\ny=3+4; }");
        assert!(output.contains("x=1+2\n  /* note */\n  ; // prettier-ignore\n  y = 3 + 4"));

        let output = check("class C { x=1+2;; // prettier-ignore\ny=3+4; }");
        assert!(!output.contains(";;"));
        assert!(output.contains("x=1+2"));
        assert!(output.contains("y = 3 + 4"));

        let output = check("class C { x=1+2;; // prettier-ignore\n[key]=3+4; }");
        assert!(output.contains("x=1+2; // prettier-ignore\n  [key] = 3 + 4"));
    }
}

#[test]
fn ignored_tuple_elements() {
    let ts = ParserOptions {
        lang: Lang::Ts,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    for semicolons in [Semicolons::Always, Semicolons::AsNeeded] {
        let options = FormatOptions {
            line_width: 20,
            semicolons,
            ..FormatOptions::prettier()
        };
        let output = format_checked(
            "type Items = [Other, /* prettier-ignore */ (N . T | U), End];",
            ts,
            options,
        );
        assert!(output.contains("Other, /* prettier-ignore */ N . T | U,"));
    }
}

#[test]
fn union_annotations() {
    let check = format_ts_as_needed;

    let output = check("interface Options { mode?:\n/** fast */\n| Fast\n/** safe */\n| Safe; }");
    assert_eq!(
        output,
        "interface Options {\n  mode?:\n    /** fast */\n    | Fast\n    /** safe */\n    | Safe\n}\n"
    );

    let output = check("declare function f(x?:\n/**\n * modes\n */\n| A\n/** safe */\n| B): void;");
    assert_eq!(
        output,
        "declare function f(\n  x?:\n    /**\n     * modes\n     */\n    | A\n    /** safe */\n    | B,\n): void\n"
    );

    let output = check("declare function f(x:X):\n/** modes */\n(// kind\n| A\n/** safe */\n| B);");
    assert_eq!(
        output,
        "declare function f(x: X):\n  /** modes */\n  // kind\n  | A\n  /** safe */\n  | B\n"
    );

    let output = check("interface T { k:\n/** doc */\n/* prettier-ignore */\nN  . T | U; }");
    assert!(output.contains("/** doc */\n    /* prettier-ignore */\n    N  . T | U"));
}

#[test]
fn arrow_return_types() {
    let check = format_ts_as_needed;

    let output = check("const f=():((/** item */ {}))=>0;");
    assert_eq!(output, "const f = (): ((/** item */ {})) => 0\n");

    let output = check("const f=():(0 | (/** item */ {}))=>0;");
    assert_eq!(output, "const f = (): (0 | (/** item */ {})) => 0\n");

    let output = check("const f=():(A & (/* prettier-ignore */ { a:   T }))=>0;");
    assert_eq!(
        output,
        "const f = (): (A & (/* prettier-ignore */ { a:   T })) => 0\n"
    );

    let output = check("const f=():(A extends B ? C : (/** item */ D))=>0;");
    assert_eq!(
        output,
        "const f = (): (A extends B ? C : (/** item */ D)) => 0\n"
    );

    let output = check("const f=(x:X):x is (() => (/** result */ T))=>true;");
    assert_eq!(
        output,
        "const f = (x: X): x is () => ((/** result */ T)) => true\n"
    );

    let output = check("const f=():new () => ((/** slot */ [T]))=>0;");
    assert_eq!(output, "const f = (): new () => ((/** slot */ [T])) => 0\n");

    let output = check("const f=():(0 | (/** item */ T)[])=>0;");
    assert_eq!(output, "const f = (): 0 | (/** item */ T)[] => 0\n");
}

#[test]
fn callable_return_comments() {
    let check = format_ts_as_needed;

    let output = check("const make=():\n/** @deprecated */\n(new () => D)=>{throw 0;};");
    assert!(output.contains("/** @deprecated */\n(new () => D) =>"));

    let output = check("const make=():\n/** @deprecated */\n() => D=>{throw 0;};");
    assert!(output.contains("/** @deprecated */\n() => D =>"));

    let output = check("declare function guard(x:X):x is\n/** docs */\n(new () => D);");
    assert!(output.contains("x is\n/** docs */\n(new () => D)"));

    let output = check("declare function f():\n/* docs */\n(new () => D);");
    assert_eq!(output, "declare function f(): /* docs */ new () => D\n");

    let output = check("const f=():\n/** docs */\n/* prettier-ignore */\n(x:T)=> D=>0;");
    assert!(output.contains("/* prettier-ignore */\n(x:T)=> D =>"));
}

#[test]
fn tuple_union_boundaries() {
    let ts = ParserOptions {
        lang: Lang::Ts,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let check = |source, line_width| {
        format_checked(
            source,
            ts,
            FormatOptions {
                line_width,
                ..FormatOptions::prettier()
            },
        )
    };

    let source = "type X = [A,\n\n  | A | B extends C ? [D,\n\n  | F | G extends H ? I : J] : E];";
    let output = check(source, 60);
    assert_eq!(
        output,
        "type X = [\n  A,\n\n  A | B extends C ? [D, F | G extends H ? I : J] : E,\n];\n"
    );

    let source = "type X = [A, /* Input. */ A |\n  // Fallback.\n  B extends C ? D : E,\n\n  | C | D extends E ? F : G];";
    let output = check(source, 40);
    assert!(
        output.starts_with("type X = [\n  A,\n  /* Input. */\n    | A\n    // Fallback.\n    | B")
    );
    assert!(output.contains(": E,\n\n  C | D extends E"));

    let source = "type X = [A,\n  // eslint-disable-next-line @typescript-eslint/no-explicit-any\n  any | B extends C ? D : E];";
    let output = check(source, 18);
    assert!(output.contains(
        "// eslint-disable-next-line @typescript-eslint/no-explicit-any\n    | any\n    | B"
    ));

    let source = "type X = [A,\n  // eslint-disable-next-line @typescript-eslint/no-explicit-any\n\n  any | B extends C ? D : E];";
    let output = check(source, 18);
    assert!(output.contains(
        "// eslint-disable-next-line @typescript-eslint/no-explicit-any\n\n    | any\n    | B"
    ));
}

#[test]
fn member_assignment_layout() {
    let js = ParserOptions {
        lang: Lang::Js,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let ts = ParserOptions {
        lang: Lang::Ts,
        ..js
    };
    let options = FormatOptions::prettier();
    let check = |parser, suffix: &str| {
        let predicate = "(blocker) => blocker.identity?.stepId";
        let input = format!("this.blockedBy = blockers.find({predicate}){suffix};");
        let output = format_checked(&input, parser, options);
        let expected = format!("this.blockedBy = blockers.find(\n  {predicate},\n){suffix};\n");
        assert_eq!(output, expected);

        let receiver = "this.blockedBy = blockerStore";
        let input = format!("{receiver}.getState().getBlockerById(blockerId){suffix};");
        let output = format_checked(&input, parser, options);
        let expected =
            format!("{receiver}\n  .getState()\n  .getBlockerById(blockerId){suffix};\n");
        assert_eq!(output, expected);
    };

    // The form of the lookup must not change where the preceding calls wrap.
    for parser in [js, ts] {
        check(parser, ".identity.stepId");
        check(parser, "?.identity?.stepId");
        check(parser, ".identity?.stepId");
    }
    check(ts, "!.identity!.stepId");
}

#[test]
fn member_statement_boundaries() {
    let check = format_ts_as_needed;

    let output = check("setup();\nclient\n  // prettier-ignore\n  .request();");
    assert_eq!(
        output,
        "setup()\nclient\n  // prettier-ignore\n  .request()\n"
    );

    let output = check("setup();\nclient\n  // prettier-ignore\n  ?.[key]();");
    assert_eq!(
        output,
        "setup()\nclient\n  // prettier-ignore\n  ?.[key]()\n"
    );

    let output = check("import alias = require;\n(client)\n  // prettier-ignore\n  [key];");
    assert_eq!(
        output,
        "import alias = require;\n(client)\n  // prettier-ignore\n  [key]\n"
    );

    let output = check("import alias = require;\n(client).field;");
    assert_eq!(output, "import alias = require\nclient.field\n");

    let output = check("import alias = require;\n(new Box()).x /* prettier-ignore */ = 1;");
    assert_eq!(
        output,
        "import alias = require;\n(new Box()).x /* prettier-ignore */ = 1\n"
    );

    let output = check("import alias = require;\n(v /* @__PURE__ */) /* prettier-ignore */.x=1;");
    assert_eq!(
        output,
        "import alias = require;\n(v /* @__PURE__ */) /* prettier-ignore */.x = 1\n"
    );

    let output = check("type T = abstract;\nnew Service().value;");
    assert_eq!(output, "type T = abstract;\nnew Service().value\n");

    let output = check("type T = abstract;\nnew Service().value = 1;");
    assert_eq!(output, "type T = abstract;\nnew Service().value = 1\n");

    let output = check("type T = abstract;\nnew Service().value++;");
    assert_eq!(output, "type T = abstract;\nnew Service().value++\n");

    let output = check("type T = abstract;\n++new Service().value;");
    assert_eq!(output, "type T = abstract\n++new Service().value\n");

    let output = check("function f() { type T = abstract;\nnew.target.name; }");
    assert_eq!(
        output,
        "function f() {\n  type T = abstract;\n  new.target.name\n}\n"
    );

    let output = check("type T = abstract;\n(new Box()) /* prettier-ignore */ .x;");
    assert_eq!(
        output,
        "type T = abstract\n(new Box()) /* prettier-ignore */.x\n"
    );

    let output = check("type T = abstract;\n(new Box() /* @__PURE__ */) /* prettier-ignore */ .x;");
    assert_eq!(
        output,
        "type T = abstract\n(new Box() /* @__PURE__ */) /* prettier-ignore */.x\n"
    );

    let output = check("type T = abstract;\n(new Box() /* @__PURE__ */) /* prettier-ignore */ ();");
    assert_eq!(
        output,
        "type T = abstract\n(new Box() /* @__PURE__ */) /* prettier-ignore */()\n"
    );

    let output = check("type Factory = abstract;\nnew Service()\n  // prettier-ignore\n  .field;");
    assert_eq!(
        output,
        "type Factory = abstract;\nnew Service()\n  // prettier-ignore\n  .field\n"
    );
}

#[test]
fn type_member_boundaries() {
    let check = format_ts_as_needed;

    let output = check("type S = { read(): N . T\n/* prettier-ignore */\n; next: N . Other; }");
    let (_, following) = output.split_once("/* prettier-ignore */").unwrap();
    assert!(following.trim_start().starts_with(';'));
    assert!(output.contains("read(): N . T"));
    assert!(output.contains("next: N.Other"));

    let output = check("interface S { name?: N . T\n// prettier-ignore\n,\nnext: N . Other; }");
    let (_, following) = output.split_once("// prettier-ignore").unwrap();
    assert!(following.trim_start().starts_with(';'));
    assert!(output.contains("name?: N . T"));

    let output = check("interface S { read(): N . T\n/* prettier-ignore */\n; }");
    assert!(output.contains("read(): N . T"));
    assert!(!output.contains(';'));

    let output = check("declare class S { [key: string]: N . T\n/* prettier-ignore */\n; }");
    let (_, following) = output.split_once("/* prettier-ignore */").unwrap();
    assert!(following.trim_start().starts_with(';'));
    assert!(output.contains("N . T"));

    let output = check("interface S { read(): N . T\n/* prettier-ignore extra */\n;\nnext: T; }");
    assert!(output.contains("read(): N.T"));
    assert!(!output.contains(';'));
}

#[test]
fn comparison_arguments() {
    let output = format_ts_as_needed("send((a < b), c > (// @ts-ignore\nx) + y);");
    assert!(output.contains("(a < b),"));

    let output = format_ts_as_needed("send((a < b), c > (// upper bound\nconfig).limit);");
    assert!(output.contains("(a < b),"));

    let output =
        format_ts_as_needed("send((a < b), c > `a` + suffix /* prettier-ignore */ + extra);");
    assert!(output.contains("send((a < b),"));

    let output = format_ts_as_needed(
        "send((a < b), c > /a/.test(name) + suffix /* prettier-ignore */ + extra);",
    );
    assert!(output.contains("send((a < b),"));

    let output = format_ts_as_needed("send((a < b), c > (/* prettier-ignore */ threshold));");
    assert_eq!(
        output,
        "send((a < b), c > (/* prettier-ignore */ threshold))\n"
    );

    let output = format_ts_as_needed("send((a < b), c > (value) // prettier-ignore\n);");
    assert!(output.contains("(a < b),"));
    assert!(output.contains("c > (value), // prettier-ignore"));

    let output =
        format_ts_as_needed("const values = [(a < b), /* prettier-ignore */ c > (value)];");
    assert!(output.contains("[(a < b), /* prettier-ignore */ c > (value)]"));

    let output = format_ts_as_needed("send((a < b), c > (value) // prettier-ignore\n && y);");
    assert!(output.contains("(a < b),"));

    let output = format_ts_as_needed("send((a < b), c > (// note\nvalue + n) + y);");
    assert!(output.contains("(a < b),"));

    let output = format_ts_as_needed("send((a < b), c > value // prettier-ignore\n);");
    assert!(!output.contains("(a < b)"));

    let output = format_ts_as_needed("send((a < b), typeof value > (x => x)(n));");
    assert!(output.contains("(a < b), typeof value >"));

    let output =
        format_ts_as_needed("const terms = [(a < typeof entry.name), c > /rx/.test(value)];");
    assert!(output.contains("(a < typeof entry.name), c >"));

    let output = format_ts_as_needed("send((a < flag!), c > `raw`);");
    assert!(output.contains("(a < flag!),"));

    let output = format_ts_as_needed("send((a < b), !flag > `raw`);");
    assert!(output.contains("(a < b), !flag >"));

    let output = format_ts_as_needed("send((a < b), typeof item[Key] > (x => x)(n));");
    assert!(output.contains("(a < b),"));

    let output = format_ts_as_needed("send((a < b), typeof item[key()] > (x => x)(n));");
    assert!(output.starts_with("send(a < b,"));

    let output = format_ts_as_needed("send((a < b), typeof lookup() > (x => x)(n));");
    assert!(output.starts_with("send(a < b,"));

    let output = format_ts_as_needed("send((a < b), c > fn<T>, /* prettier-ignore */ ...values);");
    assert!(output.contains("(a < b),"));

    let output =
        format_ts_as_needed("const arr = [(a < b), c > fn<T>, , /* prettier-ignore */ x];");
    assert_eq!(
        output,
        "const arr = [(a < b), c > (fn<T>), , /* prettier-ignore */ x]\n"
    );

    let output =
        format_ts_as_needed("const arr = [(a < b), c > await g(), , , /* prettier-ignore */ x];");
    assert_eq!(
        output,
        "const arr = [(a < b), c > (await g()), , , /* prettier-ignore */ x]\n"
    );

    let output = format_ts_as_needed(
        "async function f() { send(a < b, c > await limit(), ...rest,\n// prettier-ignore\nlookup(1,2)); }",
    );
    assert!(output.contains("(a < b),"));

    let output =
        format_ts_as_needed("collect((before < start), names[keyof(entry)] > `prefix-${id}`);");
    assert!(output.contains("collect((before < start),"));

    let output = format_ts_as_needed("collect((a < b), names[keyof()] > `value`);");
    assert!(output.contains("collect((a < b),"));

    let output = format_ts_as_needed("collect((a < b), names[keyof(...entries)] > `value`);");
    assert!(output.contains("collect(a < b,"));

    let output = format_ts_as_needed("collect((before < start), names[lookup(entry)] > `value`);");
    assert!(output.contains("collect(before < start,"));

    let output = format_ts_as_needed("send((a < b), c > config.limit);");
    assert_eq!(output, "send(a < b, c > config.limit)\n");
}

#[test]
fn shift_statement_boundaries() {
    let check = format_ts_as_needed;
    let output = check(
        "async function f() { const mask = 1 << index;\nconst overflow = used > (await max<T>()); }",
    );
    assert!(output.contains("1 << index;\n"));

    let output = check(
        "async function f() { mask = flags << shift;\nconst noop = () => 1;\nconst state = bits << typeof (await read<string>); }",
    );
    assert!(output.contains("() => 1;\n"));

    let output =
        check("function f() { const mask = 1 << index;\nconst overflow = used > max<T>(); }");
    assert!(output.contains("1 << index\n"));

    let output =
        check("async function* g() { yield 1 << index;\nconst kind = typeof (await read<T>()); }");
    assert!(output.contains("yield 1 << index;\n"));

    let output =
        check("const low = value << count;\nconst high = (typeof read</* prettier-ignore */ T>);");
    assert!(output.contains("value << count\n"));

    let output = check("const low = value << count;\nconst high = typeof read<string>;");
    assert!(output.contains("value << count\n"));

    let output =
        check("const low = value << count;\ncached = /* prettier-ignore */ typeof read<T>;");
    assert!(output.contains("value << count\n"));

    let output = check(
        "const low = value << count;\nconst high = cached /* prettier-ignore */ = typeof (read<T>);",
    );
    assert!(output.contains("value << count\n"));
    assert!(output.contains("typeof read<T>"));

    let output = check("const low = value << count;\nconst high = typeof (ns.read<string>);");
    assert!(output.contains("value << count\n"));

    let output = check(
        "const low = value << count;\nconst high = typeof (read<string>), other = /* prettier-ignore */ fallback;",
    );
    assert!(output.contains("value << count\n"));
    assert!(output.contains("typeof read<string>"));

    let output = check(
        "const low = value << count;\nconst high = (arg = /* prettier-ignore */ fallback) => typeof read<T>;",
    );
    assert!(output.contains("value << count\n"));

    let output = check(
        "const low = value << count;\nconst high = () => /* prettier-ignore */ typeof (read<T>);",
    );
    assert!(output.contains("value << count;\n"));

    let output = check(
        "const low = value << count;\nconst high = ((arg = /* prettier-ignore */ fallback) => typeof (read<T>));",
    );
    assert!(output.contains("value << count\n"));

    let output = check(
        "const low = value << count;\nconst high = () => (/* prettier-ignore */ typeof (read<T>));",
    );
    assert!(output.contains("value << count;\n"));

    let output = check(
        "const low = value << count;\nconst high = fallback, other = /* prettier-ignore */ typeof (read<string>);",
    );
    assert!(output.contains("value << count;\n"));
    assert!(output.contains("typeof (read<string>)"));

    let output = check(
        "const low = value << count;\nconst high: unknown = /* prettier-ignore */ typeof (read<string>);",
    );
    assert!(output.contains("value << count\n"));
    assert!(output.contains("typeof (read<string>)"));

    let output = check(
        "const low = value << count;\nlet high!: Value;\nconst end = /* prettier-ignore */ typeof (read<string>);",
    );
    assert!(output.contains("high!: Value\n"));

    let output = check(
        "const low = value << count;\nconst high = /* prettier-ignore */ typeof (read<string>);",
    );
    assert!(output.contains("value << count;\n"));

    let output =
        check("async function* g() { const mask = 1 << index;\nyield used < (await max<T>()); }");
    assert!(output.contains("1 << index;\n"));
}

#[test]
fn operand_statement_boundaries() {
    let check = format_ts_as_needed;

    let output = check("type T = abstract;\n(new Db().x /*#__PURE__*/) /* prettier-ignore */ + 1;");
    assert_eq!(
        output,
        "type T = abstract\n(new Db().x /*#__PURE__*/) /* prettier-ignore */ + 1\n"
    );

    let output = check("type T = abstract;\n(new Db().tag /*#__PURE__*/) // prettier-ignore\n`q`;");
    assert_eq!(
        output,
        "type T = abstract\n(new Db().tag /*#__PURE__*/) // prettier-ignore\n`q`\n"
    );

    let output = check("type T = abstract;\n(new Db().id /*#__PURE__*/) // prettier-ignore\n<T>;");
    assert_eq!(
        output,
        "type T = abstract\n(new Db().id /*#__PURE__*/) // prettier-ignore\n<T>\n"
    );

    let output = check("type T = abstract;\n(new Db().tag) // prettier-ignore\n`q`;");
    assert_eq!(
        output,
        "type T = abstract\n(new Db().tag) // prettier-ignore\n`q`\n"
    );

    let output = check("import alias = require;\n(// @ts-ignore\nvalue) && other;");
    assert_eq!(
        output,
        "import alias = require;\n(\n  // @ts-ignore\n  value\n) && other\n"
    );

    let output = check("import alias = require;\n(// @ts-expect-error\ntag)`q`;");
    assert_eq!(
        output,
        "import alias = require;\n(\n  // @ts-expect-error\n  tag\n)`q`\n"
    );

    let output = check("import alias = require;\n(// @ts-ignore\nfn)<T>;");
    assert_eq!(
        output,
        "import alias = require;\n(\n  // @ts-ignore\n  fn\n)<T>\n"
    );

    // Without the separator, TypeScript parses require("pkg") followed by unary +suffix.
    let output = check("import alias = require;\n(// @ts-ignore\n\"pkg\") // note\n+ suffix;");
    assert_eq!(
        output,
        "import alias = require;\n(\n  // @ts-ignore\n  \"pkg\"\n) // note\n  +\n  suffix\n"
    );

    let output = check("import alias = require;\n(fn)<T>;");
    assert_eq!(output, "import alias = require\nfn<T>\n");
}

#[test]
fn instantiation_expression_parents() {
    let check = format_ts_as_needed;

    let output = check("x = ((/* c */ fn)<X>)();");
    assert_eq!(output, "x = ((/* c */ fn)<X>)()\n");

    let output = check("new ((/* c */ Fn)<X>)();");
    assert_eq!(output, "new ((/* c */ Fn)<X>)()\n");

    let output = check("class A extends ((/* c */ B)<X>) {}");
    assert_eq!(output, "class A extends ((/* c */ B)<X>) {}\n");

    let ts = ParserOptions {
        lang: Lang::Ts,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let narrow = FormatOptions {
        line_width: 20,
        ..FormatOptions::prettier()
    };
    let output = format_checked("const z = (fn<T> // c\n)();", ts, narrow);
    assert_eq!(output, "const z = (\n  fn<T> // c\n)();\n");

    let output = check("// @ts-expect-error\nconst result = (foo<number>)();");
    assert_eq!(
        output,
        "// @ts-expect-error\nconst result = (foo<number>)()\n"
    );

    let output = check("// @ts-expect-error\nconst result = new (Generic<number>)();");
    assert_eq!(
        output,
        "// @ts-expect-error\nconst result = new (Generic<number>)()\n"
    );

    let output = check("// @ts-expect-error\nclass D<T> extends (db?.read<T>) {}");
    assert_eq!(
        output,
        "// @ts-expect-error\nclass D<T> extends (db?.read<T>) {}\n"
    );

    let output = check("const result = foo<number>();");
    assert_eq!(output, "const result = foo<number>()\n");

    let output = check("const result = new Generic<number>();");
    assert_eq!(output, "const result = new Generic<number>()\n");

    let output = check("class D<T> extends db.read<T> {}");
    assert_eq!(output, "class D<T> extends db.read<T> {}\n");
}

#[test]
fn instantiation_operand_comments() {
    let ts = ParserOptions {
        lang: Lang::Ts,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    for semicolons in [Semicolons::Always, Semicolons::AsNeeded] {
        let options = FormatOptions {
            line_width: 20,
            semicolons,
            ..FormatOptions::prettier()
        };
        let check = |source| format_checked(source, ts, options);

        let output = check("const ok = name < (<string>typeof decode<T>);");
        assert!(output.contains(">typeof decode<T>"));

        let output = check("send((a < b), c > (// note\nfn)<X>);");
        assert!(output.contains("((\n      // note\n      fn\n    )<X>)"));

        let output = check("c > (// @ts-expect-error\nfn) // prettier-ignore\n<X>;");
        assert!(output.contains("((// @ts-expect-error\nfn) // prettier-ignore\n<X>)"));

        let output = check("const r = (// note\nfn)<X>;");
        assert!(output.contains("(\n  // note\n  fn\n)<X>"));
    }
}

#[test]
fn suppressed_function_receivers() {
    let check = format_ts_as_needed;

    let output =
        check("import alias = require;\n(/* prettier-ignore */ (function() { return  7 }))`q`;");
    assert!(output.starts_with("import alias = require;\n("));
    assert!(output.contains("/* prettier-ignore */ (function() { return  7 })"));

    let output = check("const r = (/* prettier-ignore */ ((x: number) =>  x))(1);");
    assert_eq!(
        output,
        "const r = (/* prettier-ignore */ ((x: number) =>  x))(1)\n"
    );

    let output = check("const r = (/* prettier-ignore */ (fn))(1);");
    assert_eq!(output, "const r = (/* prettier-ignore */ (fn))(1)\n");
}

#[test]
fn export_default_expressions() {
    let fmt = format_ts_as_needed;

    let output = fmt("export default (// @ts-ignore\nclass {}) // prettier-ignore\n`q`;");
    assert_eq!(
        output,
        "export default (// @ts-ignore\nclass {}) // prettier-ignore\n`q`\n"
    );

    let output = fmt("export default ((class {}) /*#__PURE__*/) // prettier-ignore\n`q`;");
    assert_eq!(
        output,
        "export default ((class {}) /*#__PURE__*/) // prettier-ignore\n`q`\n"
    );

    let output =
        fmt("export default (// @ts-ignore\nfunction(){}.bind()) // prettier-ignore\n`q`;");
    assert_eq!(
        output,
        "export default (// @ts-ignore\nfunction(){}.bind()) // prettier-ignore\n`q`\n"
    );

    let output = fmt("export default class Named {}");
    assert_eq!(output, "export default class Named {}\n");

    let output = fmt("export default function named() {}");
    assert_eq!(output, "export default function named() {}\n");
}

#[test]
fn trailing_comment_layout() {
    use swc_next_formatter_js::TrailingCommas;

    let parser = ParserOptions {
        comments: CommentMode::Flat,
        ..ParserOptions::default()
    };
    let source = "load(\n  first,\n  // eslint-disable-next-line comma-dangle\n  last,);";
    let renamed = source.replace("eslint-disable-next-line", "ordinary comment follows");
    for trailing_commas in [TrailingCommas::All, TrailingCommas::None] {
        let options = FormatOptions {
            trailing_commas,
            ..FormatOptions::prettier()
        };
        let output = format_checked(source, parser, options);
        let control = format_checked(&renamed, parser, options);
        assert_eq!(
            output.replace("eslint-disable-next-line", "ordinary comment follows"),
            control
        );
        let tail = if trailing_commas == TrailingCommas::All {
            "  last,\n);\n"
        } else {
            "  last\n);\n"
        };
        assert!(output.ends_with(tail));

        let output = format_checked(
            "load(value /* eslint-disable-next-line */\n);",
            parser,
            options,
        );
        let control = format_checked(
            "load(value /* ordinary comment follows */\n);",
            parser,
            options,
        );
        assert_eq!(
            output.replace("eslint-disable-next-line", "ordinary comment follows"),
            control
        );
    }
}

#[test]
fn empty_call_comments() {
    let output = format_ts_as_needed("fn /* prettier-ignore */ ();");
    assert_eq!(output, "fn /* prettier-ignore */()\n");
}

#[test]
fn ignored_operand_optimizer_comments() {
    let check = format_ts_as_needed;

    let output = check(
        "import alias = require;\n((class {}) /* @__PURE__ */) // prettier-ignore\n + value;",
    );
    assert_eq!(
        output,
        "import alias = require;\n((class {}) /* @__PURE__ */) // prettier-ignore\n  + value\n"
    );

    let output =
        check("type T = abstract;\n((function () {}) /* #__PURE__ */) // prettier-ignore\n<Kind>;");
    assert_eq!(
        output,
        "type T = abstract\n((function () {}) /* #__PURE__ */) // prettier-ignore\n<Kind>\n"
    );

    let output = check("const v = (fn /* @__PURE__ */) // prettier-ignore\n<Kind>;");
    assert_eq!(
        output,
        "const v = (fn /* @__PURE__ */) // prettier-ignore\n<Kind>\n"
    );
}

#[test]
fn binary_receiver_line_comments() {
    let check = format_ts_as_needed;

    let output = check("send((a < b), c > (value + n // note\n)());");
    assert!(output.contains("value + n // note\n    )()"));

    let output = check("send((a < b), c > (value + n // note\n)`q`);");
    assert!(output.contains("value + n // note\n    )`q`"));

    let output = check("const x = (a + b) // outside\n ();");
    assert_eq!(output, "const x = (a + b) // outside\n()\n");
}

#[test]
fn type_assertion_operand_comments() {
    use swc_next_ecma_ast::NodeKind;

    let ts = ParserOptions {
        lang: Lang::Ts,
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let narrow = FormatOptions {
        line_width: 20,
        semicolons: Semicolons::AsNeeded,
        ..FormatOptions::prettier()
    };
    for options in [FormatOptions::prettier(), narrow] {
        let check = |source| {
            let output = format_checked(source, ts, options);
            let allocator = Allocator::new();
            let parsed = Parser::init(&allocator, &output, ts, NoTokenParserConfig).parse();
            assert!(parsed.diagnostics.is_empty());
            let comments = parsed.ast.comments();
            assert_eq!(comments.len(), 1);
            assert_eq!(comments[0].text(&output), Some(" tail"));
            parsed.ast.with(|ast| {
                // A leading ASI guard parses as an empty statement.
                let last = ast.root_program().body(ast).last().unwrap();
                let statement = ast
                    .get_node_in_sub_range(last)
                    .as_expression_statement(ast)
                    .unwrap();
                ast.node_kind(statement.expression(ast).node_id())
            })
        };

        let kind = check("a + (b\n// tail\n) as T;");
        assert_eq!(kind, NodeKind::TsAsExpression);

        let kind = check("(a + (b\n// tail\n)) as T;");
        assert_eq!(kind, NodeKind::TsAsExpression);

        let kind = check("a * (b\n// tail\n) satisfies number;");
        assert_eq!(kind, NodeKind::TsSatisfiesExpression);

        let kind = check("a + (b // tail\n) as T;");
        assert_eq!(kind, NodeKind::TsAsExpression);
    }
}

#[test]
fn restricted_operand_comments() {
    let check = format_ts_as_needed;

    let output = check("function* total() { yield (\n// subtotal\n1 + 2\n) + 3; }");
    assert_eq!(
        output,
        "function* total() {\n  yield (\n    (\n      // subtotal\n      1 + 2\n    ) + 3\n  )\n}\n"
    );

    let output = check("function f() { return (\n// fallback\na || b\n) || c; }");
    assert_eq!(
        output,
        "function f() {\n  return (\n    (\n      // fallback\n      a || b\n    ) || c\n  )\n}\n"
    );

    let output = check("function f() { throw (\n// fallback\na || b\n) || c; }");
    assert_eq!(
        output,
        "function f() {\n  throw (\n    (\n      // fallback\n      a || b\n    ) || c\n  )\n}\n"
    );

    let output = check("function f() { return (// @ts-ignore\ntag) // prettier-ignore\n`q`; }");
    assert_eq!(
        output,
        "function f() {\n  return (// @ts-ignore\ntag) // prettier-ignore\n`q`\n}\n"
    );

    let output = check("function f() { throw (// @ts-ignore\nx) /* prettier-ignore */ ? a : b; }");
    assert_eq!(
        output,
        "function f() {\n  throw (// @ts-ignore\nx) /* prettier-ignore */\n    ? a\n    : b\n}\n"
    );

    let output = check("function* f() { yield (// @ts-ignore\nx) /* prettier-ignore */ + 1; }");
    assert_eq!(
        output,
        "function* f() {\n  yield (\n    (// @ts-ignore\nx) /* prettier-ignore */ + 1\n  )\n}\n"
    );

    let output = check("function f() { return (// @ts-ignore\ntag)`q`; }");
    assert_eq!(
        output,
        "function f() {\n  return (\n    // @ts-ignore\n    tag\n  )`q`\n}\n"
    );

    let output = check("function* f() { yield* (// @ts-ignore\ntag) // prettier-ignore\n`q`; }");
    assert_eq!(
        output,
        "function* f() {\n  yield* (// @ts-ignore\ntag) // prettier-ignore\n`q`\n}\n"
    );

    let output = check("function f() { return (get() // tail\n) /* lookup */ .name; }");
    assert_eq!(
        output,
        "function f() {\n  return (\n    get() // tail\n  ) /* lookup */.name\n}\n"
    );

    let output = check("function f() { throw (x // tail\n) // lookup\n.name; }");
    assert_eq!(
        output,
        "function f() {\n  throw (\n    x // tail\n  ) // lookup\n  .name\n}\n"
    );

    let output = check("function f() { return (x /* tail */) /* lookup */ .name; }");
    assert_eq!(
        output,
        "function f() {\n  return (x /* tail */) /* lookup */.name\n}\n"
    );
}

#[test]
fn comment_token_boundaries() {
    fn assert_order(output: &str, fragments: &[&str]) {
        let mut remaining = output;
        for fragment in fragments {
            assert_eq!(output.matches(fragment).count(), 1);
            remaining = remaining.split_once(fragment).unwrap().1;
        }
    }

    let parser = ParserOptions {
        comments: CommentMode::Flat,
        preserve_parens: true,
        ..ParserOptions::default()
    };
    let always = FormatOptions::prettier();
    let as_needed = FormatOptions {
        semicolons: Semicolons::AsNeeded,
        ..always
    };
    for options in [always, as_needed] {
        for line in ["\n", "\u{2028}", "\u{2029}"] {
            let input = format!("(a /* operand{line} */)++;");
            let output = format_checked(&input, parser, options);
            let comment = format!("/* operand{line}");
            assert_order(&output, &["(", &comment, ")++"]);

            let input = format!("let a // initializer{line}= [1] // declarator{line}, b;");
            let output = format_checked(&input, parser, options);
            assert_order(&output, &["// initializer", "=", "// declarator", ","]);

            let input = format!("a // before{line} /* block */\n&& b;");
            let output = format_checked(&input, parser, options);
            assert_order(&output, &["// before", "/* block */", "&&"]);

            let input = format!("a{line}// note\n&& b;");
            let output = format_checked(&input, parser, options);
            if line == "\n" {
                assert_order(&output, &["a", "&&", "// note", "b"]);
            } else {
                // Unicode line separators do not start a new visual line.
                assert_order(&output, &["a", "// note", "&&", "b"]);
            }

            let input = format!("a{line}< // after\nb;");
            let output = format_checked(&input, parser, options);
            assert_order(&output, &["<", "// after"]);

            let input = format!("a < // after{line} /* block */\nb;");
            let output = format_checked(&input, parser, options);
            assert_order(&output, &["<", "// after", "/* block */"]);

            let input = format!("a // before{line}, // after\nb;");
            let output = format_checked(&input, parser, options);
            assert_order(&output, &["// before", ",", "// after"]);

            let input = format!("const a // @ts-expect-error{line}= [missing];");
            let output = format_checked(&input, parser, options);
            assert_order(&output, &["// @ts-expect-error", "= [missing]"]);
        }
    }

    let script = ParserOptions {
        source_type: SourceType::Script,
        ..parser
    };
    let input = "function f() { return a.b\n--> (1 + 2)\n().join(); }";
    let output = format_checked(input, script, always);
    assert!(
        output
            .lines()
            .any(|line| line.trim_start().starts_with("-->"))
    );

    for line in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
        let input = format!("import 'x'{line}// prettier-ignore{line}with {{ type :'json' }};");
        let output = format_checked(&input, parser, always);
        assert!(output.contains("\n// prettier-ignore\nwith { type :'json' }"));

        let input = format!("import 'x' with{line}// prettier-ignore{line}{{ type :'json' }};");
        let output = format_checked(&input, parser, always);
        assert!(output.contains("with\n// prettier-ignore\n{ type :'json' }"));
    }
}

#[test]
fn ambient_module_attribute_recovery() {
    let allocator = Allocator::new();
    let parser_options = ParserOptions {
        lang: Lang::Dts,
        source_type: SourceType::Unambiguous,
        ..ParserOptions::default()
    };
    let source = "declare module '*.data' /* before */ with /* after */ { readonly type:'json'|'json5'; 'resolution-mode':'import' };\n";
    let parsed = Parser::init(&allocator, source, parser_options, NoTokenParserConfig).parse();
    assert_eq!(parsed.diagnostics.len(), 1);
    let result = format(source, parser_options, FormatOptions::prettier());
    assert!(
        matches!(result.map_err(FormatError::into_kind), Err(FormatErrorKind::Parse(errors)) if errors.len() == 1)
    );

    for (line_width, semicolons, expected) in [
        (
            20,
            Semicolons::Always,
            "declare module \"*.data\" /* before */ with /* after */ {\n  readonly type:\n    | \"json\"\n    | \"json5\";\n  \"resolution-mode\": \"import\";\n};\n",
        ),
        (
            80,
            Semicolons::Always,
            "declare module \"*.data\" /* before */ with /* after */ {\n  readonly type: \"json\" | \"json5\";\n  \"resolution-mode\": \"import\";\n};\n",
        ),
        (
            20,
            Semicolons::AsNeeded,
            "declare module \"*.data\" /* before */ with /* after */ {\n  readonly type:\n    \"json\" | \"json5\"\n  \"resolution-mode\": \"import\"\n}\n",
        ),
        (
            80,
            Semicolons::AsNeeded,
            "declare module \"*.data\" /* before */ with /* after */ {\n  readonly type: \"json\" | \"json5\"\n  \"resolution-mode\": \"import\"\n}\n",
        ),
    ] {
        let options = FormatOptions {
            line_width,
            semicolons,
            ..FormatOptions::prettier()
        };
        let output = format_ast(&parsed.ast, options).unwrap();
        assert_eq!(output, expected);
        let reparsed =
            Parser::init(&allocator, &output, parser_options, NoTokenParserConfig).parse();
        assert_eq!(reparsed.diagnostics.len(), 1);
        assert_eq!(reparsed.ast.comments().len(), parsed.ast.comments().len());
        assert_eq!(format_ast(&reparsed.ast, options).unwrap(), output);
    }
}

fn format_json(
    source: &str,
    kind: swc_next_formatter::json::SourceKind,
    layout: PrintOptions,
) -> String {
    let options = swc_next_formatter::json::FormatOptions {
        layout,
        ..Default::default()
    };
    format_json_with_options(source, kind, options)
}

fn format_json_with_options(
    source: &str,
    kind: swc_next_formatter::json::SourceKind,
    options: swc_next_formatter::json::FormatOptions,
) -> String {
    use swc_next_formatter::json::{JsonDocumentProducer, format};

    let layout = options.layout;
    let output = format(source, kind, options).unwrap();
    assert_eq!(format(&output, kind, options).unwrap(), output);
    let producer = JsonDocumentProducer::new(kind);
    let encode = |layout| {
        FormatSession::new(layout)
            .produce(&producer, source, &options.syntax)
            .unwrap()
            .encode()
    };
    let narrow = PrintOptions {
        line_width: 1,
        ..layout
    };
    let bytes = encode(narrow);
    assert_eq!(bytes, encode(layout));
    let session = FormatSession::new(layout);
    let printed = session.decode(&bytes).unwrap().print(layout);
    assert_eq!(printed, output.trim_start_matches('\u{feff}'));
    output
}

#[test]
fn json_source_kinds() {
    use swc_next_formatter::json::SourceKind;

    assert_eq!(
        SourceKind::from_path("app/PACKAGE.json"),
        Some(SourceKind::PackageJson)
    );
    assert_eq!(
        SourceKind::from_path("package-lock.json"),
        Some(SourceKind::JsonStringify)
    );
    assert_eq!(
        SourceKind::from_path("composer.json"),
        Some(SourceKind::JsonStringify)
    );
    assert_eq!(
        SourceKind::from_path("app.importmap"),
        Some(SourceKind::JsonStringify)
    );
    assert_eq!(
        SourceKind::from_path("my-package.json"),
        Some(SourceKind::Json)
    );
    assert_eq!(
        SourceKind::from_path("package.jsonc"),
        Some(SourceKind::Jsonc)
    );
    assert_eq!(SourceKind::from_path("package.json.bak"), None);
}

#[test]
fn json_stringify() {
    use swc_next_formatter::json::{SourceKind, format};
    use swc_next_formatter_core::IndentStyle;

    let kind = SourceKind::JsonStringify;
    let layout = PrintOptions {
        indent_style: IndentStyle::Tab,
        line_ending: LineEnding::CrLf,
        ..Default::default()
    };
    let output = format_json("\u{feff}{\"x\":[-0,1.00e+02,{},[]]}", kind, layout);
    assert_eq!(
        output,
        "\u{feff}{\r\n\t\"x\": [\r\n\t\t-0,\r\n\t\t1.00e+02,\r\n\t\t{},\r\n\t\t[]\r\n\t]\r\n}\r\n"
    );

    assert!(format("[1,]", kind, Default::default()).is_err());
    assert!(
        format(
            "/* comment */ {}",
            SourceKind::PackageJson,
            Default::default()
        )
        .is_err()
    );
}

#[test]
fn package_json_sorting() {
    use swc_next_formatter::json::{FormatOptions, SourceKind, SyntaxOptions};

    let package = SourceKind::PackageJson;
    let options = FormatOptions {
        syntax: SyntaxOptions {
            sort_package_json: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let sorted = |source| format_json_with_options(source, package, options);
    let source = r#"{"version":1,"name":"pkg"}"#;
    let unsorted = "{\n  \"version\": 1,\n  \"name\": \"pkg\"\n}\n";
    assert_eq!(
        format_json_with_options(source, package, Default::default()),
        unsorted
    );
    assert_eq!(
        format_json_with_options(source, SourceKind::JsonStringify, options),
        unsorted
    );

    for kind in [SourceKind::Json, SourceKind::Jsonc] {
        let output = format_json_with_options(source, kind, options);
        assert_eq!(output, "{ \"version\": 1, \"name\": \"pkg\" }\n");
    }

    let output = sorted(r#"{"dependencies":{"z":"2","a":"1"},"name":"pkg"}"#);
    assert_eq!(
        output,
        "{\n  \"name\": \"pkg\",\n  \"dependencies\": {\n    \"a\": \"1\",\n    \"z\": \"2\"\n  }\n}\n"
    );

    let output =
        sorted(r#"{"_a":1,"z":1.00,"name":"first","na\u006de":"last","a":9007199254740993}"#);
    assert_eq!(
        output,
        "{\n  \"name\": \"first\",\n  \"na\\u006de\": \"last\",\n  \"a\": 9007199254740993,\n  \"z\": 1.00,\n  \"_a\": 1\n}\n"
    );

    let output = sorted(r#"{"\ud800":1,"\uD800":2}"#);
    assert_eq!(output, "{\n  \"\\ud800\": 1,\n  \"\\uD800\": 2\n}\n");

    let check = |source, expected| {
        let output = sorted(source);
        let expected =
            swc_next_formatter::json::format(expected, package, Default::default()).unwrap();
        assert_eq!(output, expected);
    };

    let source = r#"{"\ue000":1,"😀":2,"\ud83d\ude00":3}"#;
    check(source, r#"{"😀":2,"\ud83d\ude00":3,"\ue000":1}"#);

    let source = r#"{"files":["z","a","z"],"main":"./m","exports":"./x","type":"module"}"#;
    check(
        source,
        r#"{"type":"module","exports":"./x","main":"./m","files":["z","a","z"]}"#,
    );

    let source = r#"{"engines":{},"dependencies":{},"allowScripts":{},"packageManager":"npm@11"}"#;
    check(
        source,
        r#"{"allowScripts":{},"dependencies":{},"packageManager":"npm@11","engines":{}}"#,
    );

    let source =
        r#"{"scripts":{"build:generate":"x","build:bundle":"y","build":"npm-run-all build:*"}}"#;
    check(source, source);

    let source = r#"{"scripts":{"z":"z","pretest":"p","te\u0073t":"a","test":"b"}}"#;
    check(source, source);

    let source = r#"{"betterScripts":{"z":"z","a":"a"},"name":"pkg","scripts":{"b":"b","a":"a"}}"#;
    check(
        source,
        r#"{"name":"pkg","scripts":{"b":"b","a":"a"},"betterScripts":{"z":"z","a":"a"}}"#,
    );

    let source = r#"{"exports":{".":{"default":"d","node":"n","import":"i","def\u0061ult":"e"}}}"#;
    check(
        source,
        r#"{"exports":{".":{"node":"n","import":"i","default":"d","def\u0061ult":"e"}}}"#,
    );

    let source = r##"{"imports":{"#x":{"default":"d","node":"n"}}}"##;
    check(source, source);
}

#[test]
fn json_stringify_ranges() {
    use swc_next_formatter::json::{FormatOptions, SourceKind};

    let source = r#"{"version":1,"name":"pkg"}"#;
    let mut options = FormatOptions::default();
    options.syntax.sort_package_json = true;
    let edit = json_edit(source, "1", SourceKind::PackageJson, options).unwrap();
    assert_eq!(edit.source_range, (0..source.len() as u32).into());
    assert_eq!(
        edit.replacement,
        "{\n  \"name\": \"pkg\",\n  \"version\": 1\n}\n"
    );

    let edit = json_edit(source, "pkg", SourceKind::JsonStringify, options).unwrap();
    assert_eq!(edit.source_range, (0..source.len() as u32).into());
    assert_eq!(
        edit.replacement,
        "{\n  \"version\": 1,\n  \"name\": \"pkg\"\n}\n"
    );
    assert_eq!(
        json_edit(source, "", SourceKind::PackageJson, options),
        None
    );
}

#[test]
fn json_documents() {
    use swc_next_formatter::json::{SourceKind, format};

    let json = SourceKind::Json;
    let layout = PrintOptions::default();
    let output = format_json("\u{feff}{\"n\":-0.50E+2,\"n\":\"\\u0061\"}", json, layout);
    assert_eq!(output, "\u{feff}{ \"n\": -0.5e2, \"n\": \"\\u0061\" }\n");

    let output = format_json("[{}, [],true,null]", json, layout);
    assert_eq!(output, "[{}, [], true, null]\n");

    let narrow = PrintOptions {
        line_width: 16,
        line_ending: LineEnding::CrLf,
        ..layout
    };
    let output = format_json("{\"a\":[1,2],\"b\":{}}", json, narrow);
    assert_eq!(output, "{\r\n  \"a\": [1, 2],\r\n  \"b\": {}\r\n}\r\n");

    let output = format_json("{\"name\": \"abcdefghij\", \"ok\": true}", json, narrow);
    assert_eq!(
        output,
        "{\r\n  \"name\": \"abcdefghij\",\r\n  \"ok\": true\r\n}\r\n"
    );

    let output = format_json("// header\n{\n\"a\":1, /* end */\n}", json, layout);
    assert_eq!(output, "// header\n{\n  \"a\": 1 /* end */\n}\n");

    assert!(format("// header\n{unquoted:1}", json, Default::default()).is_err());
    assert!(format("{\"a\":", SourceKind::Jsonc, Default::default()).is_err());
}

#[test]
fn json_empty_documents() {
    use swc_next_formatter::json::{SourceKind, format};

    let json = SourceKind::Json;
    let jsonc = SourceKind::Jsonc;
    let layout = PrintOptions::default();
    for kind in [json, jsonc] {
        let output = format_json("", kind, layout);
        assert_eq!(output, "");

        let output = format_json(" \t\r\n", kind, layout);
        assert_eq!(output, "");

        let output = format_json("\u{feff}\n", kind, layout);
        assert_eq!(output, "\u{feff}");
    }

    let output = format_json("/* a */ // b", jsonc, layout);
    assert_eq!(output, "/* a */\n// b\n");

    assert!(format("// only\n", json, Default::default()).is_err());
    assert!(format("[// unfinished\n", jsonc, Default::default()).is_err());
    assert!(format("/* unfinished", jsonc, Default::default()).is_err());
}

#[test]
fn json_line_breaks() {
    let json = swc_next_formatter::json::SourceKind::Json;
    let layout = PrintOptions::default();
    let output = format_json("{\n\"a\":1}", json, layout);
    assert_eq!(output, "{\n  \"a\": 1\n}\n");

    let output = format_json("{\"a\":1,\n\"b\":2}", json, layout);
    assert_eq!(output, "{ \"a\": 1, \"b\": 2 }\n");

    let output = format_json("{\"a\":1\n\n,\"b\":2}", json, layout);
    assert_eq!(output, "{\n  \"a\": 1,\n\n  \"b\": 2\n}\n");

    let output = format_json("{\"a\":1\n,\n\"b\":2}", json, layout);
    assert_eq!(output, "{ \"a\": 1, \"b\": 2 }\n");

    let output = format_json("[\n1,\n2\n]", json, layout);
    assert_eq!(output, "[1, 2]\n");

    let output = format_json("[1,\r\n\r\n\r\n2]", json, layout);
    assert_eq!(output, "[\n  1,\n\n  2\n]\n");
}

#[test]
fn json_numeric_arrays() {
    use swc_next_formatter::json::SourceKind;

    let json = SourceKind::Json;
    let jsonc = SourceKind::Jsonc;
    let layout = PrintOptions {
        line_width: 12,
        ..Default::default()
    };
    let source = "[1,2,3,4,5,6,7]";
    let output = format_json(source, json, layout);
    assert_eq!(output, "[\n  1, 2, 3,\n  4, 5, 6, 7\n]\n");

    let output = format_json(source, jsonc, layout);
    assert_eq!(output, "[\n  1, 2, 3,\n  4, 5, 6,\n  7,\n]\n");

    let output = format_json("[1,2,-3.00,4.500E+2,6]", json, layout);
    assert_eq!(output, "[\n  1, 2,\n  -3.0,\n  4.5e2, 6\n]\n");

    let output = format_json("[1\n,\n2,3]", json, layout);
    assert_eq!(output, "[1, 2, 3]\n");

    let output = format_json("[1,2,3,true,4]", json, layout);
    assert_eq!(output, "[\n  1,\n  2,\n  3,\n  true,\n  4\n]\n");

    let wide = PrintOptions::default();
    let output = format_json("[1,2,\n\n3,false]", json, wide);
    assert_eq!(output, "[1, 2, 3, false]\n");

    let output = format_json("[[1,2],[3,4]]", jsonc, wide);
    assert_eq!(output, "[\n  [1, 2],\n  [3, 4],\n]\n");

    let output = format_json("[[1,2],[3]]", jsonc, wide);
    assert_eq!(output, "[[1, 2], [3]]\n");

    let output = format_json("[1,2,\n// next\n3,4,5,]", jsonc, layout);
    assert_eq!(output, "[\n  1, 2,\n  // next\n  3, 4, 5,\n]\n");

    let output = format_json("[1,2, // note\n3,4]", jsonc, layout);
    assert_eq!(output, "[\n  1,\n  2, // note\n  3,\n  4,\n]\n");

    let output = format_json("[1,2,\n/* next */\n3,4]", jsonc, wide);
    assert_eq!(output, "[\n  1, 2,\n  /* next */\n  3, 4,\n]\n");

    let output = format_json("[1,2,3,4, /* units */]", jsonc, layout);
    assert_eq!(output, "[\n  1, 2, 3,\n  4 /* units */,\n]\n");
}

#[test]
fn json_trailing_commas() {
    use swc_next_formatter::json::{SourceKind, format};

    let jsonc = SourceKind::Jsonc;
    let layout = PrintOptions {
        line_width: 14,
        ..Default::default()
    };
    let source = "[true,[0,1,],]";
    let output = format_json(source, jsonc, layout);
    assert_eq!(output, "[true, [0, 1]]\n");

    let narrow = PrintOptions {
        line_width: 13,
        ..layout
    };
    let output = format_json(source, SourceKind::Json, narrow);
    assert_eq!(output, "[\n  true,\n  [0, 1]\n]\n");

    let output = format_json(source, jsonc, narrow);
    assert_eq!(output, "[\n  true,\n  [0, 1],\n]\n");

    let output = format_json("[[true,] // last\n]", jsonc, narrow);
    assert_eq!(output, "[\n  [true], // last\n]\n");

    let output = format_json("[1 // last\n]", SourceKind::Json, layout);
    assert_eq!(output, "[\n  1 // last\n]\n");

    let mut options = swc_next_formatter::json::FormatOptions::default();
    options.syntax.trailing_commas = false;
    let output = format("{\n\"key\":1,}", jsonc, options).unwrap();
    assert_eq!(output, "{\n  \"key\": 1\n}\n");
}

#[test]
fn json_comments() {
    let jsonc = swc_next_formatter::json::SourceKind::Jsonc;
    let layout = PrintOptions::default();
    let output = format_json("{\"url\":\"https://example.com\"}", jsonc, layout);
    assert_eq!(output, "{ \"url\": \"https://example.com\" }\n");

    let source = "// file\n{\n// workers\n\"pool\":[1,2],\n\n// enable\n\"on\":true}";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "// file\n{\n  // workers\n  \"pool\": [1, 2],\n\n  // enable\n  \"on\": true,\n}\n"
    );

    let source = "{\n// workers\n\"pool\":[1,2],\n// wait\n\"delay\":/* ms */10}";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "{\n  // workers\n  \"pool\": [1, 2],\n  // wait\n  \"delay\": /* ms */ 10,\n}\n"
    );

    let source = "// file\n{\"n\":/* units */1,// n\n\"a\":[true,],}";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "// file\n{\n  \"n\": /* units */ 1, // n\n  \"a\": [true],\n}\n"
    );

    let source = "[// first\n{\"n\":1,\n// inside\n},\n// outside\n]";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "[\n  // first\n  {\n    \"n\": 1,\n    // inside\n  },\n  // outside\n]\n"
    );

    let narrow = PrintOptions {
        line_width: 6,
        indent_style: IndentStyle::Tab,
        ..layout
    };
    let output = format_json("[// a\n1,2,3]", jsonc, narrow);
    assert_eq!(output, "[\n\t// a\n\t1, 2,\n\t3,\n]\n");

    let output = format_json("[// empty\n]", jsonc, layout);
    assert_eq!(output, "[\n  // empty\n]\n");

    let output = format_json("{\"k\"/* name */:\"//\",/* end */} // done", jsonc, layout);
    assert_eq!(output, "{ \"k\" /* name */: \"//\" /* end */ } // done\n");

    let output = format_json("{\"a\":[1,2],\"b\":/* note */true}", jsonc, layout);
    assert_eq!(output, "{ \"a\": [1, 2], \"b\": /* note */ true }\n");

    let output = format_json("{\"a\": // note\ntrue}", jsonc, layout);
    assert_eq!(output, "{\n  // note\n  \"a\": true,\n}\n");

    let output = format_json("{\"a\":\n// note\ntrue}", jsonc, layout);
    assert_eq!(output, "{\n  \"a\":\n    // note\n    true,\n}\n");

    let output = format_json("{\"a\":\n// note\n{\n\"b\":1},\"c\":2}", jsonc, layout);
    assert_eq!(
        output,
        "{\n  \"a\":\n    // note\n    {\n      \"b\": 1,\n    },\n  \"c\": 2,\n}\n"
    );

    let output = format_json("{\n/**\r\n\t* note  \r\n*/\n\"a\":1}", jsonc, layout);
    assert_eq!(output, "{\n  /**\n   * note  \n   */\n  \"a\": 1,\n}\n");

    let output = format_json("{\n/*\n  note\n*/\n\"a\":1}", jsonc, layout);
    assert_eq!(output, "{\n  /*\n  note\n*/\n  \"a\": 1,\n}\n");

    let output = format_json("{\"a\":1,/*\n* note\n*/\n\"b\":2}", jsonc, layout);
    assert_eq!(
        output,
        "{\n  \"a\": 1 /*\n   * note\n   */,\n  \"b\": 2,\n}\n"
    );

    let output = format_json("{\"a\":1 // last\n}", jsonc, layout);
    assert_eq!(output, "{\n  \"a\": 1, // last\n}\n");

    let output = format_json("[1, /* units */ // last\n]", jsonc, layout);
    assert_eq!(output, "[\n  1 /* units */, // last\n]\n");

    let output = format_json("[1, /* units */\n]", jsonc, layout);
    assert_eq!(output, "[1 /* units */]\n");

    let output = format_json("[1,\n\n/* end */\n]", jsonc, layout);
    assert_eq!(output, "[\n  1,\n\n  /* end */\n]\n");

    let output = format_json("{\"files\":[\n  /* main */ \"index.ts\"\n]}", jsonc, layout);
    assert_eq!(output, "{ \"files\": [/* main */ \"index.ts\"] }\n");

    let source = "{/* build */\n\"target\": \"es2022\" /* language */, \"strict\":true}";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "{\n  /* build */\n  \"target\": \"es2022\" /* language */,\n  \"strict\": true,\n}\n"
    );

    let output = format_json("{\"a\":1 /* c */\n,\"b\":2}", jsonc, layout);
    assert_eq!(output, "{ \"a\": 1 /* c */, \"b\": 2 }\n");

    let output = format_json("[1 // lc\r\n,\r\n2]", jsonc, layout);
    assert_eq!(output, "[\n  1, // lc\n  2,\n]\n");

    let output = format_json("{ /* none */ }", jsonc, layout);
    assert_eq!(output, "{/* none */}\n");

    let output = format_json("{ /* key */ \"a\":1 }", jsonc, layout);
    assert_eq!(output, "{ /* key */ \"a\": 1 }\n");
}

#[test]
fn json_ignore() {
    use swc_next_formatter::json::{SourceKind, format};

    let json = SourceKind::Json;
    let jsonc = SourceKind::Jsonc;
    let layout = PrintOptions::default();
    let source = "{\n// prettier-ignore\n\"ports\"  :[80,443],\"x\":[1,2]}";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "{\n  // prettier-ignore\n  \"ports\"  :[80,443],\n  \"x\": [1, 2],\n}\n"
    );

    let output = format_json("// prettier-ignore\n{\"x\": [1,2,]}", json, layout);
    assert_eq!(output, "// prettier-ignore\n{\"x\": [1,2,]}\n");

    let output = format_json(
        "[1, /* prettier-ignore */ {\"n\":[1,2]}, 3.00]",
        json,
        layout,
    );
    assert_eq!(output, "[1, /* prettier-ignore */ {\"n\":[1,2]}, 3.0]\n");

    let output = format_json("[1, /* prettier-ignore */ 2.00, 3.00]", jsonc, layout);
    assert_eq!(output, "[1, /* prettier-ignore */ 2.00, 3.0]\n");

    let output = format_json("[// prettier-ignore\n1.00,2.00,3.00]", jsonc, layout);
    assert_eq!(output, "[\n  // prettier-ignore\n  1.00, 2.0, 3.0,\n]\n");

    let output = format_json("[// prettier-ignore\n[1,2],[3,4]]", jsonc, layout);
    assert_eq!(output, "[\n  // prettier-ignore\n  [1,2],\n  [3, 4],\n]\n");

    let output = format_json("[1, // prettier-ignore\n [1,2]]", jsonc, layout);
    assert_eq!(output, "[\n  1, // prettier-ignore\n  [1, 2],\n]\n");

    let output = format_json("[1, /* prettier-ignore */\n [1,2]]", jsonc, layout);
    assert_eq!(output, "[1 /* prettier-ignore */, [1, 2]]\n");

    let output = format_json("{\"x\": // prettier-ignore\n [1,2]}", jsonc, layout);
    assert_eq!(output, "{ \"x\": // prettier-ignore\n [1,2] }\n");

    let output = format_json("{\"x\":\n// prettier-ignore\n[1,2]}", jsonc, layout);
    assert_eq!(
        output,
        "{\n  \"x\":\n    // prettier-ignore\n    [1,2],\n}\n"
    );

    let output = format_json("{\"x\": // prettier-ignore\n// note\n[1,2]}", jsonc, layout);
    assert_eq!(
        output,
        "{\n  \"x\":\n    // prettier-ignore\n    // note\n    [1,2],\n}\n"
    );

    let source = "{\"x\": /* prettier-ignore */ // note\n[1,2]}";
    let output = format_json(source, jsonc, layout);
    assert_eq!(
        output,
        "{\n  \"x\":\n    /* prettier-ignore */ // note\n    [1,2],\n}\n"
    );

    let output = format_json("{\"x\": // note\n// prettier-ignore\n[1,2]}", jsonc, layout);
    assert_eq!(
        output,
        "{\n  // note\n  \"x\":\n    // prettier-ignore\n    [1,2],\n}\n"
    );

    assert!(format("// prettier-ignore\n[", jsonc, Default::default()).is_err());
    assert!(format("// prettier-ignore\n[1,,2]", jsonc, Default::default()).is_err());
}

fn json_edit(
    source: &str,
    selected: &str,
    kind: swc_next_formatter::json::SourceKind,
    options: swc_next_formatter::json::FormatOptions,
) -> Option<FormatEdit> {
    use swc_next_formatter::json::{JsonDocumentProducer, format_range};

    let range = text_range(source, selected);
    let edit = format_range(source, range, kind, options).unwrap();
    let session = FormatSession::new(options.layout);
    let producer = JsonDocumentProducer::new(kind);
    let printed = session
        .produce_range(&producer, source, range, &options.syntax)
        .unwrap()
        .map(|doc| FormatEdit {
            source_range: doc.source_range(),
            replacement: doc.print(options.layout),
        })
        .filter(|edit| edit.original_text(source) != edit.replacement);
    assert_eq!(edit, printed);
    edit
}

#[test]
fn json_range_values() {
    use swc_next_formatter::json::{FormatOptions, SourceKind};

    let json = SourceKind::Json;
    let options = FormatOptions::default();
    let source = "{\"a\": [1,2]  ,\"b\":[3,4]}";
    let edit = json_edit(source, " [1,2]  ", json, options).unwrap();
    assert_eq!(edit.original_text(source), "[1,2]");
    assert_eq!(apply_edit(source, edit), "{\"a\": [1, 2]  ,\"b\":[3,4]}");

    let source = "// config\n{\"a\":[1,2,],}";
    let edit = json_edit(source, "[1,2,]", json, options).unwrap();
    assert_eq!(apply_edit(source, edit), "// config\n{\"a\":[1, 2],}");

    let source = "[{\"a\":1,\"b\":2},{\"c\":3}]";
    let edit = json_edit(source, "1,\"b\"", json, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "[{ \"a\": 1, \"b\": 2 },{\"c\":3}]"
    );

    let source = "[[1,  2],[3,4]]";
    let edit = json_edit(source, "  ", json, options).unwrap();
    assert_eq!(apply_edit(source, edit), "[[1, 2],[3,4]]");

    let source = "[1,  -0.500E+3,4]";
    let edit = json_edit(source, "500", json, options).unwrap();
    assert_eq!(apply_edit(source, edit), "[1,  -0.5e3,4]");

    let source = "{\"a\":[1, 2],\"b\":3}";
    assert_eq!(json_edit(source, "[1, 2]", json, options), None);

    let source = "{\n// prettier-ignore\n\"a\":[1,2],\"b\":[3,4]}";
    assert_eq!(json_edit(source, "1,2", json, options), None);

    let edit = json_edit(source, "3,4", json, options).unwrap();
    assert_eq!(edit.replacement, "[3, 4]");

    let edit = json_edit("\u{feff} \t\n", "\t", json, options).unwrap();
    assert_eq!(edit.replacement, "\u{feff}");
}

#[test]
fn json_range_layout() {
    use swc_next_formatter::json::{FormatOptions, SourceKind, format};

    let jsonc = SourceKind::Jsonc;
    let options = FormatOptions {
        layout: PrintOptions {
            line_width: 16,
            line_ending: LineEnding::CrLf,
            ..Default::default()
        },
        ..Default::default()
    };
    let source = "{\r\n  \"longKey\": [1,2], // keep\r\n\"b\":2,\r\n}\r\n";
    let edit = json_edit(source, "[1,2]", jsonc, options).unwrap();
    assert_eq!(edit.original_text(source), "[1,2]");
    assert_eq!(edit.replacement, "[\r\n    1, 2,\r\n  ]");

    let mut tabs = options;
    tabs.layout.indent_style = IndentStyle::Tab;
    let source = "{\r\n  \"longKey\":\t[1,2]\r\n}";
    let edit = json_edit(source, "[1,2]", jsonc, tabs).unwrap();
    assert_eq!(edit.replacement, "[\r\n  \t1, 2,\r\n  ]");

    let source = "{\"data\":\t\t[1,2]}";
    let edit = json_edit(source, "[1,2]", jsonc, options).unwrap();
    assert_eq!(edit.replacement, "[1, 2]");

    let source = "[  \r\n \t[1,2],\r\n3]";
    let edit = json_edit(source, "[1,2]", jsonc, options).unwrap();
    assert_eq!(edit.original_text(source), "\r\n \t[1,2]");
    assert_eq!(apply_edit(source, edit), "[  \r\n  [1, 2],\r\n3]");

    let source = "{\n\t\"key\": 1\n}";
    assert_eq!(json_edit(source, "key", jsonc, options), None);

    let source = "{\"a\":[1, // note\n2,],\"b\":3}";
    let edit = json_edit(source, "note", jsonc, options).unwrap();
    assert_eq!(edit.original_text(source), "[1, // note\n2,]");
    assert_eq!(edit.replacement, "[\r\n  1, // note\r\n  2,\r\n]");

    let source = "\u{feff}// info\n{\"x\":1}  \n\n";
    let edit = json_edit(source, "info", jsonc, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "\u{feff}// info\r\n{ \"x\": 1 }  \n\n"
    );

    let edit = json_edit(source, source, jsonc, options).unwrap();
    assert_eq!(edit.source_range, (0..source.len() as u32).into());
    assert_eq!(edit.replacement, format(source, jsonc, options).unwrap());
}

#[test]
fn json_range_validation() {
    use swc_next_formatter::json::{FormatOptions, FormatRangeError, SourceKind, format_range};

    let json = SourceKind::Json;
    let options = FormatOptions::default();
    let source = "[\"😀\",1]";
    assert_eq!(format_range(source, 1..1, json, options).unwrap(), None);

    let split = format_range(source, 2..3, json, options);
    assert!(matches!(split, Err(FormatRangeError::InvalidRange { .. })));

    let beyond = format_range(source, 0..source.len() as u32 + 1, json, options);
    assert!(matches!(beyond, Err(FormatRangeError::InvalidRange { .. })));

    let invalid = format_range("[[1,2],,]", 1..6, json, options);
    assert!(matches!(invalid, Err(FormatRangeError::Format(_))));

    let source = "[/* prettier-ignore */[1,2],,";
    let start = source.find('1').unwrap() as u32;
    let invalid = format_range(source, start..start + 1, SourceKind::Jsonc, options);
    assert!(matches!(invalid, Err(FormatRangeError::Format(_))));
}

fn css_events(source: &str) -> Vec<(swc_next_css_parser::EventKind, &str)> {
    stylesheet_events(source, swc_next_css_parser::Dialect::Css)
}

fn stylesheet_events(
    source: &str,
    dialect: swc_next_css_parser::Dialect,
) -> Vec<(swc_next_css_parser::EventKind, &str)> {
    use swc_next_css_parser::{
        EventKind as E, ParseOptions, SyntaxKind as S, TokenKind as K, parse, span_text,
    };

    // Compare ordered regions, token spelling and comment anchors. Ignore only
    // layout whitespace outside custom properties, optional terminators and
    // the choice of string delimiter. String contents still have to match.
    let mut events = Vec::new();
    let mut stack = Vec::new();
    parse(
        source,
        ParseOptions { dialect },
        swc_next_css_parser::events(|event| {
            match event.kind {
                E::Start(kind) => stack.push(kind),
                E::End(kind) => assert_eq!(stack.pop(), Some(kind)),
                E::Token(K::Whitespace) if !stack.contains(&S::CustomProperty) => return,
                E::Token(K::Semicolon)
                    if matches!(
                        stack.last(),
                        Some(
                            S::Declaration
                                | S::CustomProperty
                                | S::VariableDeclaration
                                | S::MixinCall
                                | S::AtRule(swc_next_css_parser::AtRuleKind::Scss)
                        )
                    ) =>
                {
                    return;
                }
                E::Error(_) => panic!("unexpected CSS diagnostic"),
                _ => {}
            }
            let text = span_text(source, event.span);
            let text = if event.kind == E::Token(K::String) {
                &text[1..text.len() - 1]
            } else {
                text
            };
            events.push((event.kind, text));
        }),
    );
    events
}

fn format_css(source: &str) -> String {
    format_stylesheet(source, swc_next_css_parser::Dialect::Css)
}

fn format_stylesheet(source: &str, dialect: swc_next_css_parser::Dialect) -> String {
    use swc_next_formatter::css::{FormatOptions, format};

    let mut options = FormatOptions::default();
    options.syntax.dialect = dialect;
    let output = format(source, options).unwrap();
    assert_eq!(format(&output, options).unwrap(), output);
    assert_eq!(
        stylesheet_events(source, dialect),
        stylesheet_events(&output, dialect)
    );
    output
}

#[test]
fn css_scss() {
    use swc_next_formatter::css::Dialect::Scss;

    let output = format_stylesheet("$theme:(fg:red,bg:blue,);", Scss);
    assert_eq!(output, "$theme: (\n  fg: red,\n  bg: blue,\n);\n");

    let output = format_stylesheet(".btn-#{$size}{font:{size:1rem}}", Scss);
    assert_eq!(
        output,
        ".btn-#{$size} {\n  font: {\n    size: 1rem;\n  }\n}\n"
    );

    let output = format_stylesheet("a{font:1em{weight:bold}}", Scss);
    assert!(output.contains("font: 1em {\n    weight: bold;"));

    let output = format_stylesheet("button:disabled{opacity:0.5}.off{@extend :disabled;}", Scss);
    assert!(output.contains("@extend :disabled;"));

    let output = format_stylesheet(".btn{@extend :hover,:focus !optional;}", Scss);
    assert!(output.contains("@extend :hover, :focus !optional;"));

    let output = format_stylesheet("@feature demo{}", Scss);
    assert_eq!(output, "@feature demo {\n}\n");

    let output = format_stylesheet("@feature demo{ /*keep*/ }", Scss);
    assert_eq!(output, "@feature demo{ /*keep*/ }\n");

    let output = format_stylesheet(r##"a{content:"#{url(//cdn/a)}";color:red}"##, Scss);
    assert!(output.contains("content: \"#{url(//cdn/a)}\";\n  color: red;"));

    let output = format_stylesheet(".icon-#{1X}{color:red}", Scss);
    assert!(output.starts_with(".icon-#{1X} {"));

    let output = format_stylesheet("$size:1X;.icon-#{$size}{color:red}", Scss);
    assert!(output.starts_with("$size: 1X;\n.icon-#{$size} {"));

    let output = format_stylesheet("@function tag(){@return #ABC}a{content:\"#{tag()}\"}", Scss);
    assert!(output.contains("@return #ABC;"));
    assert!(output.contains("content: \"#{tag()}\";"));

    let output = format_stylesheet("a{animation-name:spin-#{(2PX)}}", Scss);
    assert!(output.contains("spin-#{(2PX)};"));

    let output = format_stylesheet("$tag:#ABC;", Scss);
    assert_eq!(output, "$tag: #ABC;\n");

    let output = format_stylesheet("@include icon(1X);", Scss);
    assert_eq!(output, "@include icon(1X);\n");

    let output = format_stylesheet("a{content:\"v\" + 1X}", Scss);
    assert!(output.contains("\"v\" + 1X;"));

    let output = format_stylesheet(r#"a{content:"v#{".02"}-#{".3"}"}"#, Scss);
    assert!(output.contains(r#""v#{".02"}-#{".3"}""#));

    let output = format_stylesheet(
        "@mixin card($x:1){@if $x{color:red}@else{color:blue}}",
        Scss,
    );
    assert_eq!(
        output,
        "@mixin card($x: 1) {\n  @if $x {\n    color: red;\n  } @else {\n    color: blue;\n  }\n}\n"
    );

    let output = format_stylesheet("$sizes:2px, !default;", Scss);
    assert_eq!(output, "$sizes: 2px, !default;\n");

    let output = format_stylesheet("$sizes: // units\n1px,2px;", Scss);
    assert_eq!(output, "$sizes: // units\n  1px, 2px;\n");

    let output = format_stylesheet("$sizes:(2px,\n// units\n);", Scss);
    assert!(output.contains("2px, // units\n)"));

    let output = format_stylesheet("$sizes:[1,2] // units\n", Scss);
    assert!(output.ends_with("// units\n"));

    let output = format_stylesheet("a{width:#{/* size */$x}px}", Scss);
    assert!(output.contains("#{/* size */ $x}px"));

    let output = format_stylesheet("a{width:#{$x // size\n}px}", Scss);
    assert!(output.contains("// size\n}px"));

    let output = format_stylesheet("@supports selector(a, b // note\n){}", Scss);
    assert!(output.contains("a, b // note\n)"));

    let output = format_stylesheet("@each $i in a,b // end\n{a{order:$i}}", Scss);
    assert!(output.contains("// end\n{"));

    let output = format_stylesheet("@function f(){@return (red blue,);}", Scss);
    assert!(output.contains("@return (red blue,);"));

    let output = format_stylesheet("@each $i in (one,){.a{x:$i}}", Scss);
    assert!(output.starts_with("@each $i in (one,) {"));

    let output = format_stylesheet("$map:(a:($x + $y),b:(red blue),);", Scss);
    assert_eq!(output, "$map: (\n  a: ($x + $y),\n  b: (red blue),\n);\n");

    let output = format_stylesheet("a{src:url(\"#{$path}\" /* keep */)}", Scss);
    assert!(output.contains("url(\"#{$path}\"/* keep */)"));

    let output = format_stylesheet("$list: f(1 // first\n,2);", Scss);
    assert!(output.contains("1 // first\n,2"));

    let output = format_stylesheet("@include icon(\\31 )", Scss);
    assert_eq!(output, "@include icon(\\31 )\n");

    let output = format_stylesheet("a{--raw:  #{$x}  ;width:($x/2);font:12px/1.5 serif}", Scss);
    assert_eq!(
        output,
        "a {\n  --raw:  #{$x}  ;\n  width: ($x/2);\n  font: 12px/1.5 serif;\n}\n"
    );
}

#[test]
fn css_less() {
    use swc_next_formatter::css::Dialect::Less;

    let output = format_stylesheet("a{src:url(~ 'font.woff')}", Less);
    assert!(output.contains("url(~\"font.woff\")"));

    let output = format_stylesheet("a{content:~ // escape\n'x'}", Less);
    assert!(output.contains("~// escape\n    \"x\""));

    let output = format_stylesheet("@size:1X;.icon-@{size}{color:red}", Less);
    assert!(output.starts_with("@size: 1X;\n.icon-@{size} {"));

    let output = format_stylesheet("@name:INITIAL;.theme-@{name}{color:red}", Less);
    assert!(output.starts_with("@name: INITIAL;\n.theme-@{name} {"));

    let output = format_stylesheet(r#"@size:'12"';a::before{content:'Size: @{size}'}"#, Less);
    assert!(output.contains("content: 'Size: @{size}';"));

    let output = format_stylesheet(r#"a{font-family:'"demo"';content:'${font-family}'}"#, Less);
    assert!(output.contains("content: '${font-family}';"));

    let output = format_stylesheet(r#"@logo:url('a.svg');a{content:"@{logo}"}"#, Less);
    assert!(output.starts_with("@logo: url('a.svg');"));

    let output = format_stylesheet(
        r#"a{font-family:'A',serif;@name:$font-family;content:"@{name}"}"#,
        Less,
    );
    assert!(output.contains("font-family: 'A', serif;"));

    let output = format_stylesheet(r#".label(url('a.svg'),1);"#, Less);
    assert!(output.contains("url('a.svg')"));

    let output = format_stylesheet(".label('A' serif);", Less);
    assert_eq!(output, ".label('A' serif);\n");

    let output = format_stylesheet(".label('A',serif;1);", Less);
    assert_eq!(output, ".label('A',serif;1);\n");

    let output = format_stylesheet("@size:'small';.label(~'@{size}', 'large');", Less);
    assert_eq!(
        output,
        "@size: \"small\";\n.label(~\"@{size}\", \"large\");\n"
    );

    let output = format_stylesheet(r#".label('@{size}',"12\"");"#, Less);
    assert_eq!(output.trim_end(), r#".label('@{size}',"12\"");"#);

    let output = format_stylesheet(".theme(InHeRiT);", Less);
    assert_eq!(output, ".theme(InHeRiT);\n");

    let output = format_stylesheet("@cfg /* key */ :1X;", Less);
    assert_eq!(output, "@cfg /* key */ :1X;\n");

    let output = format_stylesheet("@map // key\n:{brandName:1X}", Less);
    assert_eq!(output, "@map // key\n:{brandName:1X}\n");

    let output = format_stylesheet("@selector: .a:hover .b;", Less);
    assert_eq!(output, "@selector: .a:hover .b;\n");

    let output = format_stylesheet("@media:{color:red};a{@media()}", Less);
    assert!(output.contains("a {\n  @media();\n}"));

    let output = format_stylesheet("each(@x, {}) /* note */; .b{}", Less);
    assert!(output.starts_with("each(@x, {}) /* note */;\n.b"));

    let output = format_stylesheet(".icon(2X;3PX);", Less);
    assert_eq!(output, ".icon(2X; 3PX);\n");

    let output = format_stylesheet("@rules:{color:red};a{@rules();.m(1;2)}", Less);
    assert_eq!(
        output,
        "@rules: {\n  color: red;\n};\na {\n  @rules();\n  .m(1; 2);\n}\n"
    );

    let output = format_stylesheet(
        ".m(@n:1) when (@n > 0){.@{name}{box-shadow+_:0 0 @n}}",
        Less,
    );
    assert_eq!(
        output,
        ".m(@n:1) when (@n > 0) {\n  .@{name} {\n    box-shadow+_: 0 0 @n;\n  }\n}\n"
    );

    let output = format_stylesheet("a{&:extend(.link:hover);width:~\"calc(100% - 1px)\"}", Less);
    assert_eq!(
        output,
        "a {\n  &:extend(.link:hover);\n  width: ~\"calc(100% - 1px)\";\n}\n"
    );
}

#[test]
fn css_layout() {
    use swc_next_formatter::css::{Dialect, FormatOptions, format};

    fn at_width(source: &str, dialect: Dialect, width: u16) -> String {
        let mut options = FormatOptions::default();
        options.syntax.dialect = dialect;
        options.layout.line_width = width;
        let output = format(source, options).unwrap();
        assert_eq!(format(&output, options).unwrap(), output);
        output
    }

    let output = at_width("$map:(a:(b:c)\n// end\n);", Dialect::Scss, 80);
    assert!(output.ends_with("  ),\n  // end\n);\n"));

    let output = at_width("$x:f((a:b\n// end\n));", Dialect::Scss, 80);
    assert!(output.contains("a: b,\n    // end\n"));

    for dialect in [Dialect::Scss, Dialect::Less] {
        let source = "a{transition-duration:.1s,.2s}";
        let output = at_width(source, dialect, 34);
        assert_eq!(output, "a {\n  transition-duration: 0.1s, 0.2s;\n}\n");

        let output = at_width(source, dialect, 33);
        assert_eq!(
            output,
            "a {\n  transition-duration:\n    0.1s,\n    0.2s;\n}\n"
        );

        let output = at_width("a{width:calc(.2em + .2em + .2em)}", dialect, 24);
        assert!(output.contains("0.2em + 0.2em +\n      0.2em"));

        let output = at_width("a{transition-duration:1s, // wait\n0.5s;}", dialect, 24);
        assert!(output.contains("1s,\n    // wait\n    0.5s;"));
    }

    let output = at_width("$sizes:.2s,.2s,.2s;", Dialect::Scss, 16);
    assert_eq!(output, "$sizes:\n  0.2s,\n  0.2s,\n  0.2s;\n");

    let output = at_width("@sizes:.2s,.2s,.2s;", Dialect::Less, 16);
    assert_eq!(output, "@sizes: 0.2s,\n  0.2s, 0.2s;\n");

    let output = at_width("a{v:@config   [   option2];}", Dialect::Less, 16);
    assert!(output.contains("v: @config[option2];"));

    let output = at_width("a{content:~   \"x/* y */z\";}", Dialect::Less, 16);
    assert!(output.contains("content: ~\"x/* y */z\";"));
}

#[test]
fn css_dialects() {
    use swc_next_formatter::css::{CssDocumentProducer, Dialect, FormatOptions, format};

    let output = format_stylesheet("width:1px;", Dialect::PostCss);
    assert_eq!(output, "width: 1px;\n");

    for dialect in [Dialect::Scss, Dialect::Less] {
        let output = format_stylesheet("@future (width > 0){a{top:0}}b{}", dialect);
        assert_eq!(output, "@future (width > 0){a{top:0}}\nb {\n}\n");

        let output = format_stylesheet("a{x:1/* offset */-2;y:1/* offset */ -2}", dialect);
        assert!(output.contains("x: 1 /* offset */-2;"));
        assert!(output.contains("y: 1 /* offset */ -2;"));

        let output = format_stylesheet("a{src:url(//cdn/x); // keep\nwidth:0 // tail\n}", dialect);
        assert_eq!(
            output,
            "a {\n  src: url(//cdn/x); // keep\n  width: 0 // tail\n}\n"
        );

        let output = format_stylesheet("a{ // prettier-ignore\ncolor:    red; top:0}", dialect);
        assert!(output.contains("  // prettier-ignore\n  color:    red;\n  top: 0;"));

        let mut options = FormatOptions::default();
        options.syntax.dialect = dialect;
        options.syntax.single_quote = true;
        let source = "// 😀\na{content:\"x\"}";
        let session = FormatSession::new(options.layout);
        let doc = session
            .produce(&CssDocumentProducer, source, &options.syntax)
            .unwrap();
        let output = doc.print(options.layout);
        assert_eq!(output, "// 😀\na {\n  content: 'x';\n}\n");
        assert_eq!(format(source, options).unwrap(), output);

        let error = format("a{color:red}\n@media (", options).unwrap_err();
        assert_eq!(error.span, (21..21).into());

        let source = "@import fn(//note);";
        let error = format(source, options).unwrap_err();
        assert_eq!(error.span, (19..19).into());
    }

    let mut options = FormatOptions::default();
    options.syntax.dialect = Dialect::Scss;
    assert!(format("@mixin x;", options).is_err());
    assert!(format(".#{}{}", options).is_err());

    options.syntax.dialect = Dialect::Less;
    assert!(format(".@{name", options).is_err());
}

#[test]
fn css_selectors() {
    use swc_next_formatter::css::Dialect;

    for dialect in [Dialect::Css, Dialect::Scss, Dialect::Less] {
        let output = format_stylesheet(":host(.active:hover){color:red}", dialect);
        assert!(output.starts_with(":host(.active:hover) {"));

        let output = format_stylesheet(":host-context(*.theme:focus){}", dialect);
        assert!(output.starts_with(":host-context(*.theme:focus) {"));

        let output = format_stylesheet("::slotted(#ABC:not(.INITIAL)){}", dialect);
        assert!(output.starts_with("::slotted(#ABC:not(.INITIAL)) {"));
    }

    let output = format_css("svg|a:nth-child(2n-1){}");
    assert!(output.starts_with("svg|a:nth-child(2n-1) {"));

    let output = format_css(".a.b,.a .b,.a :hover,.a:hover{}");
    assert_eq!(output, ".a.b,\n.a .b,\n.a :hover,\n.a:hover {\n}\n");

    let output = format_css("a/**/.b,a /*x*/ .b,[title~='x']+.b{}");
    assert_eq!(output, "a/**/.b,a /*x*/ .b,[title~='x']+.b {\n}\n");

    let output = format_css(".card{a:is(.x,.y){color:red}&>.item{width:0}display:grid}");
    assert_eq!(
        output,
        ".card {\n  a:is(.x, .y) {\n    color: red;\n  }\n  & > .item {\n    width: 0;\n  }\n  display: grid;\n}\n"
    );

    let output = format_css(".图\\31  .icon{content:'😀'}");
    assert_eq!(output, ".图\\31  .icon{\n  content: \"😀\";\n}\n");
}

#[test]
fn css_modules() {
    use swc_next_formatter::css::{Dialect, FormatOptions, format_range};

    let output = format_stylesheet("@keyframes :global(FadeIn){to{opacity:1}}", Dialect::Scss);
    assert!(output.starts_with("@keyframes :global(FadeIn) {"));

    for dialect in [Dialect::Css, Dialect::Scss, Dialect::Less] {
        let mut options = FormatOptions::default();
        options.syntax.dialect = dialect;

        let source = ":global(.INITIAL:hover){color:red}";
        let output = format_stylesheet(source, dialect);
        assert!(output.starts_with(":global(.INITIAL:hover) {"));
        let edit = format_range(source, text_range(source, "hover"), options)
            .unwrap()
            .unwrap();
        assert!(edit.replacement.starts_with(":global(.INITIAL:hover) {"));

        let output = format_stylesheet(":local(#ABC :focus){}", dialect);
        assert!(output.starts_with(":local(#ABC :focus) {"));

        let output = format_stylesheet(":GLOBAL(.Card:hover){}", dialect);
        assert!(output.starts_with(":GLOBAL(.Card:hover) {"));

        let output = format_stylesheet(":global(.Card :LOCAL .icon){}", dialect);
        assert!(output.starts_with(":global(.Card :LOCAL .icon) {"));

        let source = ":export{themeColor:red;}";
        let output = format_stylesheet(source, dialect);
        assert_eq!(output, ":export {\n  themeColor: red;\n}\n");
        let edit = format_range(source, text_range(source, "red"), options)
            .unwrap()
            .unwrap();
        assert_eq!(edit.replacement, "themeColor: red;");

        let source = ":export{iconScale:1X  2X;}";
        let output = format_stylesheet(source, dialect);
        assert!(output.contains("iconScale: 1X  2X;"));
        let edit = format_range(source, text_range(source, "1X"), options)
            .unwrap()
            .unwrap();
        assert_eq!(edit.replacement, "iconScale: 1X  2X;");

        let output = format_stylesheet(":export /* api */ {colorCode:'#ABC';}", dialect);
        assert!(output.contains("colorCode: '#ABC';"));

        let source = r#":import("./colors.css"){brandRed:primary;}a{color:brandRed}"#;
        let output = format_stylesheet(source, dialect);
        assert!(output.contains("brandRed: primary;"));
        assert!(output.contains("color: brandRed;"));
        let edit = format_range(source, text_range(source, "primary"), options)
            .unwrap()
            .unwrap();
        assert_eq!(edit.replacement, "brandRed: primary;");
    }
}

#[test]
fn css_nesting() {
    use swc_next_formatter::css;

    let output = format_css("div { .a {} --x:hover {} .b {} }");
    assert!(output.contains("--x:hover {} .b {} "));

    let output = format_css("div { .a {} --x:hover {}; .b {} }");
    assert!(output.contains("--x:hover {};\n  .b {\n  }"));

    let output = format_css("div{color:red;a:hover{}color:blue;&>.b{}color:green}");
    assert_eq!(
        output,
        "div {\n  color: red;\n  a:hover {\n  }\n  color: blue;\n  & > .b {\n  }\n  color: green;\n}\n"
    );

    let source = ".a {} --x:hover {} .b {}";
    let error = css::format(source, Default::default()).unwrap_err();
    assert_eq!(error.span, text_range(source, "--x"));
}

#[test]
fn css_at_rules() {
    use swc_next_formatter::css::{Dialect, format};

    let output = format_css(r"@m\65 dia screen{a{color:red}}");
    assert!(output.starts_with("@m\\65 dia screen {\n  a {\n    color: red;"));

    let output = format("@PAGE :left{margin:1cm}", Default::default()).unwrap();
    assert!(output.starts_with("@page :left {"));
    assert_eq!(format(&output, Default::default()).unwrap(), output);

    let output = format("@PaGe Invoice:right{margin:0}", Default::default()).unwrap();
    assert!(output.starts_with("@page Invoice:right {"));

    let output = format_css(r"@p\61 ge :first{margin:0}");
    assert!(output.starts_with(r"@p\61 ge :first {"));

    let output = format_stylesheet("@PAGE :left{margin:0}", Dialect::Scss);
    assert_eq!(output, "@PAGE :left{margin:0}\n");

    let output = format_stylesheet("@PAGE:red;", Dialect::Less);
    assert_eq!(output, "@PAGE: red;\n");

    let source = "@font-feature-values Demo{@styleset{Fancy:1;fancy:2;}}a{font-variant-alternates:styleset(Fancy);}";
    for dialect in [Dialect::Css, Dialect::PostCss, Dialect::Scss, Dialect::Less] {
        let output = format_stylesheet(source, dialect);
        assert!(output.contains("styleset(Fancy)"));
        assert!(output.contains("Fancy:"));
        assert!(output.contains("fancy:"));
    }

    let source = "@font-feature-values Demo{FoNt-DiSpLaY:swap;@character-variant{Raised:2  3;}}";
    let output = format(source, Default::default()).unwrap();
    assert!(output.contains("font-display: swap;"));
    assert!(output.contains("Raised: 2 3;"));

    let output = format_css("@container style(--tag: #ABC){a{color:red}}");
    assert!(output.starts_with("@container style(--tag: #ABC) {"));

    let output = format_css("@utility tab-*{tab-size:--value(--size-*);}");
    assert_eq!(
        output,
        "@utility tab-* {\n  tab-size: --value(--size-*);\n}\n"
    );

    let output = format_css("@media print /* :( */ { .x { color: red; } }");
    assert_eq!(
        output,
        "@media print /* :( */ {\n  .x {\n    color: red;\n  }\n}\n"
    );

    let error = swc_next_formatter::css::format("@media (", Default::default()).unwrap_err();
    assert_eq!(error.span, (8..8).into());

    let source = "@media (width > 0 {a{top:0}}b{left:1px}";
    let error = swc_next_formatter::css::format(source, Default::default()).unwrap_err();
    assert_eq!(error.span, text_range(source, "{"));

    let output = format_css("@media (30em<=width<60em){@supports(display:grid){a{display:grid}}}");
    assert_eq!(
        output,
        "@media (30em <= width < 60em) {\n  @supports (display: grid) {\n    a {\n      display: grid;\n    }\n  }\n}\n"
    );

    let output = format_css("@supports selector(.a:has(>.b)){.a{color:red}}");
    assert!(output.starts_with("@supports selector(.a:has(> .b)) {"));

    let output = format_stylesheet("@supports (width:SeLeCtOr(2)){}", Dialect::Scss);
    assert!(output.starts_with("@supports (width: SeLeCtOr(2)) {"));

    for dialect in [Dialect::Css, Dialect::Scss, Dialect::Less] {
        let output = format_stylesheet("@supports (selector(.card:hover)){}", dialect);
        assert!(output.starts_with("@supports (selector(.card:hover)) {"));

        let output = format_stylesheet("@supports (/* test */ SeLeCtOr(.a:hover)){}", dialect);
        assert!(output.starts_with("@supports (/* test */ SeLeCtOr(.a:hover)) {"));

        let output = format_stylesheet("@supports (not (selector(*.card :focus))){}", dialect);
        assert!(output.starts_with("@supports (not (selector(*.card :focus))) {"));

        let output = format_stylesheet("@supports (selector(.card: hover)){}", dialect);
        assert!(output.starts_with("@supports (selector(.card: hover)) {"));

        let source = r#"@import "a.css" supports((display: grid) and selector(.a:hover));"#;
        assert_eq!(format_stylesheet(source, dialect), format!("{source}\n"));

        let source = r#"@import "a.css" SuPpOrTs(not (selector(.a:focus)));"#;
        assert_eq!(format_stylesheet(source, dialect), format!("{source}\n"));

        let source = r#"@import "a.css" supports(display:grid);"#;
        let output = format_stylesheet(source, dialect);
        assert!(output.contains("supports(display: grid)"));

        let output = format_stylesheet("@supports (--tag:INITIAL){}", dialect);
        assert!(output.starts_with("@supports (--tag: INITIAL) {"));

        let output = format_stylesheet("@supports (--list: ,){}", dialect);
        assert!(output.starts_with("@supports (--list: ,) {"));

        let output = format_stylesheet("@supports (--test: selector(.a:hover)){}", dialect);
        assert!(output.starts_with("@supports (--test: selector(.a:hover)) {"));

        let source = r#"@import "a.css" supports(--token: );"#;
        assert_eq!(format_stylesheet(source, dialect), format!("{source}\n"));

        let output = format_stylesheet("@scope (*.a:hover .b) to (#ABC:focus){a{}}", dialect);
        assert!(output.starts_with("@scope (*.a:hover .b) to (#ABC:focus) {"));

        let output = format_stylesheet("@scope to (:is(.a,.b)>.end){a{}}", dialect);
        assert!(output.starts_with("@scope to (:is(.a, .b) > .end) {"));
    }

    let output = format_css("@keyframes fade{from{opacity:0}to{opacity:1}}");
    assert_eq!(
        output,
        "@keyframes fade {\n  from {\n    opacity: 0;\n  }\n  to {\n    opacity: 1;\n  }\n}\n"
    );

    let output = format_css("@font-face{src:url(font.woff2) format('woff2')}");
    assert_eq!(
        output,
        "@font-face {\n  src: url(font.woff2) format(\"woff2\");\n}\n"
    );

    let source = "@future  foo(a,b) { weird   : foo  ; }\n";
    assert_eq!(format_css(source), source);
}

#[test]
fn css_values() {
    use swc_next_formatter::css::{Dialect, format};

    for dialect in [Dialect::Css, Dialect::Scss, Dialect::Less] {
        let output = format_stylesheet("a{--tag: #ABC;--scale: 1.00X !important;}", dialect);
        assert!(output.contains("--tag: #ABC;"));
        assert!(output.contains("--scale: 1.00X !important;"));
    }

    let output = format_css("a{--pair: f(1X,#ABC);}");
    assert!(output.contains("--pair: f(1X,#ABC);"));

    let source = "@utility brand{--tag: #ABC;}@container style(--tag: #abc){.icon{color:red}}";
    let output = format_css(source);
    assert!(output.contains("--tag: #ABC;"));
    assert!(output.contains("style(--tag: #abc)"));

    let output = format("a{--ratio: 1.00;opacity:1.00}", Default::default()).unwrap();
    assert_eq!(output, "a {\n  --ratio: 1.00;\n  opacity: 1;\n}\n");
    assert_eq!(format(&output, Default::default()).unwrap(), output);

    let output = format_stylesheet("a{--pair: f(1X, #ABC);}", Dialect::Less);
    assert!(output.contains("--pair: f(1X, #ABC);"));

    let output = format_css("a{background-position-x:10px,20px,-3px}");
    assert!(output.contains("background-position-x:\n    10px,\n    20px,\n    -3px;"));

    let output = format_css("a{color:red !/* keep */important}");
    assert!(output.contains("red !/* keep */important;"));

    let output = format_css("a{v:1.20.3;w:lookup(path[0.50])}");
    assert!(output.contains("1.20.3"));
    assert!(output.contains("lookup(path[0.50])"));

    let output = format_css("a{--raw: */;--items:[ x,  y ];}");
    assert_eq!(output, "a {\n  --raw: */;\n  --items:[ x,  y ];\n}\n");

    let output = format_css("a{grid-template-rows:token.10 auto}");
    assert!(output.contains("token.10 auto"));

    let output = format_css("a{@apply dark:flex;}");
    assert!(output.contains("@apply dark:flex;"));

    let output = format_css("a{width:calc(100% - 2px*3);left:calc(1px+2px)}");
    assert_eq!(
        output,
        "a {\n  width: calc(100% - 2px * 3);\n  left: calc(1px+2px);\n}\n"
    );

    let output = format_css("a{--x:  { a;b }/**/c  ;--empty:;color:var(--x,  red)}");
    assert_eq!(
        output,
        "a {\n  --x:  { a;b }/**/c  ;\n  --empty:;\n  color: var(--x,  red);\n}\n"
    );

    let output = format_css("a{--tokens:  a  b  ;color:var(--x,  red)}");
    assert_eq!(
        output,
        "a {\n  --tokens:  a  b  ;\n  color: var(--x,  red);\n}\n"
    );

    let output = format_css("a{background:url(data:image/svg+xml;utf8,<svg/>)}");
    assert_eq!(
        output,
        "a {\n  background: url(data:image/svg+xml;utf8,<svg/>);\n}\n"
    );

    let output = format_css("a{color/*a*/:/**/red/*b*/;/*c*/top:0}");
    assert_eq!(
        output,
        "a {\n  color/*a*/:/**/ red /*b*/; /*c*/\n  top: 0;\n}\n"
    );

    let output = format_css("a{color:red\nwidth:0\n}");
    assert!(output.contains("color:red\nwidth:0\n}"));

    let output = format_css("a{/* prettier-ignore */color:   red ;top:0}");
    assert_eq!(
        output,
        "a {\n  /* prettier-ignore */\n  color:   red ;\n  top: 0;\n}\n"
    );
}

#[test]
fn css_documents() {
    use swc_next_formatter::css::{CssDocumentProducer, FormatOptions, format};
    use swc_next_formatter_core::IndentStyle;

    let mut options = FormatOptions::default();
    options.layout.indent_style = IndentStyle::Tab;
    options.layout.line_ending = LineEnding::CrLf;
    options.syntax.single_quote = true;
    let output = format("\u{feff}a{content:\"x\";--y:\"y\"}", options).unwrap();
    assert_eq!(
        output,
        "\u{feff}a {\r\n\tcontent: 'x';\r\n\t--y:\"y\";\r\n}\r\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    let mut narrow = FormatOptions::default();
    narrow.layout.line_width = 24;
    let session = FormatSession::new(narrow.layout);
    let source = "a{width:calc(100% - 20px);font-family:Arial,Helvetica,sans-serif}";
    let output = format(source, narrow).unwrap();
    assert!(output.contains("calc(\n    100% - 20px\n  )"));
    assert_eq!(format(&output, narrow).unwrap(), output);
    assert_eq!(css_events(&output), css_events(source));
    let doc = session
        .produce(&CssDocumentProducer, source, &narrow.syntax)
        .unwrap();
    let buffer = doc.encode();
    assert_eq!(
        session.decode(&buffer).unwrap().print(narrow.layout),
        output
    );

    let source = "a{color:light-dark(var(--fg),var(--bg))}";
    let output = format(source, narrow).unwrap();
    assert_eq!(
        output,
        "a {\n  color: light-dark(\n    var(--fg),\n    var(--bg)\n  );\n}\n"
    );
    assert_eq!(css_events(&output), css_events(source));
    assert_eq!(format(&output, narrow).unwrap(), output);

    let source = "a{font-family:var(--family,\\31 ),\\31!important}";
    let output = format(source, narrow).unwrap();
    assert_eq!(css_events(&output), css_events(source));
    assert_eq!(format(&output, narrow).unwrap(), output);

    let source = "é{color:rgb(1}";
    let error = format(source, narrow).unwrap_err();
    assert_eq!(error.span, text_range(source, "}"));

    let source = "a{width:0";
    let error = format(source, narrow).unwrap_err();
    assert_eq!(error.span, (9..9).into());
}

#[test]
fn css_front_matter() {
    use swc_next_formatter::css::{FormatOptions, format};

    let mut options = FormatOptions::default();
    let source = "\u{feff}---\nlabel:    图\n---\na{color:red}";
    let output = format(source, options).unwrap();
    assert_eq!(
        output,
        "\u{feff}---\nlabel: 图\n---\n\na {\n  color: red;\n}\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    let mut limited = options;
    limited.embedded.max_depth = 0;
    let error = format(source, limited).unwrap_err();
    assert_eq!(error.span, text_range(source, "---\nlabel:    图\n---"));

    let quoted = "---\n- name:    \"---\"\n---\n";
    let output = format(quoted, options).unwrap();
    assert_eq!(output, quoted);
    assert_eq!(format(&output, options).unwrap(), output);

    let dots = "---\ntitle:    \"Loading...\"\n---\na{color:red}";
    let output = format(dots, options).unwrap();
    assert_eq!(
        output,
        "---\ntitle:    \"Loading...\"\n---\n\na {\n  color: red;\n}\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    let toml = "\u{feff}+++\ntitle  = '图'\n+++\na{color:red}";
    let output = format(toml, options).unwrap();
    assert_eq!(
        output,
        "\u{feff}+++\ntitle = '图'\n+++\n\na {\n  color: red;\n}\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    options.embedded.enabled = false;
    let output = format(source, options).unwrap();
    assert_eq!(
        output,
        "\u{feff}---\nlabel:    图\n---\n\na {\n  color: red;\n}\n"
    );

    let source = "\u{feff}---\ntitle: 图\n---\na{width:rgb(1}";
    let error = format(source, options).unwrap_err();
    assert_eq!(error.span, text_range(source, "}"));
}

#[test]
fn css_ranges() {
    use swc_next_formatter::css::{Dialect, FormatOptions, format, format_range};

    let options = FormatOptions::default();
    let source = "/*😀*/@media print{.x{width:0; color:red  }}.y{display:flex}";
    let edit = format_range(source, text_range(source, "red"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "color:red");
    assert_eq!(
        apply_edit(source, edit),
        "/*😀*/@media print{.x{width:0; color: red;  }}.y{display:flex}"
    );

    let result = format_range(source, 3..4, options);
    assert!(result.is_err());

    let edit = format_range(source, 0..0, options).unwrap();
    assert!(edit.is_none());

    let source = "a { color: red;  display:block }";
    let edit = format_range(source, text_range(source, "  "), options).unwrap();
    assert!(edit.is_none());

    let edit = format_range(source, text_range(source, "red"), options).unwrap();
    assert!(edit.is_none());

    let source = "@font-feature-values Demo{@styleset{Fancy:1;fancy:2;}}";
    for dialect in [Dialect::Css, Dialect::PostCss] {
        let mut options = options;
        options.syntax.dialect = dialect;
        let edit = format_range(source, text_range(source, "Fancy"), options)
            .unwrap()
            .unwrap();
        let output = apply_edit(source, edit);
        assert_eq!(
            output,
            "@font-feature-values Demo{@styleset{Fancy: 1;fancy:2;}}"
        );
        let edit = format_range(&output, text_range(&output, "Fancy"), options).unwrap();
        assert!(edit.is_none());
    }

    let source = r#"@import   "a.css" supports(selector(.a:hover));b{color:red}"#;
    let edit = format_range(source, text_range(source, "hover"), options)
        .unwrap()
        .unwrap();
    assert_eq!(
        apply_edit(source, edit),
        r#"@import "a.css" supports(selector(.a:hover));b{color:red}"#
    );

    let source = "a{before:1;\n  x:1;/* c */y:2;after:0}";
    let edit = format_range(source, text_range(source, "1;/* c */y"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "x:1;/* c */y:2;");
    assert_eq!(edit.replacement, "x: 1; /* c */\n  y: 2;");

    let source = "/* prettier-ignore */a{color:red}b{display:flex}";
    let edit = format_range(source, text_range(source, "red"), options).unwrap();
    assert!(edit.is_none());

    let source = "a{/* prettier-ignore */ color:red; background:black}";
    let edit = format_range(source, text_range(source, "red"), options).unwrap();
    assert!(edit.is_none());

    let edit = format_range(source, text_range(source, "black"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "background: black;");

    let source = "a{--x:hover {} .b {}}";
    let edit = format_range(source, text_range(source, ".b"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "--x:hover {} .b {}");
    assert_eq!(edit.replacement, "--x:hover {} .b {};");

    let source = "a{color:red}";
    let edit = format_range(source, 0..1, options).unwrap().unwrap();
    let output = apply_edit(source, edit);
    assert_eq!(output, format(source, options).unwrap());
    let edit = format_range(&output, 0..output.len() as u32, options).unwrap();
    assert!(edit.is_none());

    let source = "+++\ntitle  = '图'\n+++\na{color:red}";
    let edit = format_range(source, text_range(source, "title"), options).unwrap();
    assert!(edit.is_none());

    let edit = format_range(source, text_range(source, "red"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "color:red");
    assert_eq!(edit.replacement, "color: red;");

    let source = "\u{feff}---\nfoo: [1,2]\n---\na{x:y}";
    let edit = format_range(source, text_range(source, "x:y"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "x:y");
    assert_eq!(edit.replacement, "x: y;");

    let edit = format_range(source, 0..source.len() as u32, options)
        .unwrap()
        .unwrap();
    assert_eq!(apply_edit(source, edit), format(source, options).unwrap());

    let source = "a{x:y}b{";
    let result = format_range(source, text_range(source, "x:y"), options);
    assert!(result.is_err());

    let mut scss = options;
    scss.syntax.dialect = Dialect::Scss;
    let source = "$n:1;.a{&:hover{color:$fg}}";
    let edit = format_range(source, text_range(source, "$fg"), scss)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "color: $fg;");

    let mut less = options;
    less.syntax.dialect = Dialect::Less;
    let source = "@n:1;.a{color:@fg}";
    let edit = format_range(source, text_range(source, "@fg"), less)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "color: @fg;");

    let source = r"@text:'it\'s';a::before{content:'@{text}'}";
    let edit = format_range(source, text_range(source, "@text"), less)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, r"@text: 'it\'s';");

    let edit = format_range(source, text_range(source, "@{text}"), less)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "content: '@{text}';");

    let source = r#".font(){font-family:'A',serif}a{.font();content:"${font-family}"}"#;
    let edit = format_range(source, text_range(source, "serif"), less)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "font-family: 'A', serif;");

    less.syntax.single_quote = true;
    let source = r#"@text:"it's";a::before{content:"@{text}"}"#;
    let edit = format_range(source, text_range(source, "@{text}"), less)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, r#"content: "@{text}";"#);
}

#[test]
fn markup_documents() {
    use swc_next_formatter::markup::{FormatOptions, format};

    let source = "\u{feff}<script>let x=1</script>";
    let mut options = FormatOptions::default();
    options.layout.line_ending = LineEnding::CrLf;
    let output = format(source, options).unwrap();
    assert_eq!(output, "\u{feff}<script>\r\n  let x = 1;\r\n</script>\r\n");
    assert_eq!(format(&output, options).unwrap(), output);

    options.embedded.enabled = false;
    let output = format(source, options).unwrap();
    assert_eq!(output, "\u{feff}<script>let x=1</script>\r\n");
}

#[test]
fn markup_front_matter() {
    use swc_next_formatter::markup::{FormatOptions, format};

    let mut options = FormatOptions::default();
    let source = "\u{feff}---\rtitle:   Hi\r...\r<p>x</p>";
    let output = format(source, options).unwrap();
    assert_eq!(output, "\u{feff}---\ntitle: Hi\n...\n\n<p>x</p>\n");

    let source = "+++\ndescription = '''\n---\n...\n'''\n+++\n<p   >x</p>";
    let output = format(source, options).unwrap();
    assert_eq!(
        output,
        "+++\ndescription = '''\n---\n...\n'''\n+++\n\n<p>x</p>\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    options.embedded.max_depth = 1;
    let source = "<style>---\ra:  1\r---\ra{x:y}</style>";
    let output = format(source, options).unwrap();
    assert_eq!(
        output,
        "<style>\n  ---\n  a:  1\n  ---\n  a{x:y}\n</style>\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    let source = "<style>+++\ntitle  = 'Hi'\n+++\na{x:y}</style>";
    let output = format(source, options).unwrap();
    assert_eq!(
        output,
        "<style>\n  +++\n  title  = 'Hi'\n  +++\n  a{x:y}\n</style>\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);
}

#[test]
fn svelte_whitespace() {
    use swc_next_formatter::markup::{Dialect, FormatOptions, HtmlWhitespaceSensitivity, format};

    fn checked(source: &str, options: FormatOptions) -> String {
        let output = format(source, options).unwrap();
        assert_eq!(format(&output, options).unwrap(), output);
        output
    }

    let mut options = FormatOptions::default();
    options.syntax.dialect = Dialect::Svelte;
    options.syntax.bracket_same_line = true;
    options.layout.line_width = 20;

    let output = checked("<pre class='code-sample'> </pre>", options);
    assert_eq!(output, "<pre\n  class=\"code-sample\"> </pre>\n");

    let output = checked("<listing class='code-sample'>\n</listing>", options);
    assert_eq!(output, "<listing\n  class=\"code-sample\">\n</listing>\n");

    let output = checked("<script lang='ts' module> </script>", options);
    assert!(output.contains(">\n</script>"));

    options.syntax.html_whitespace_sensitivity = HtmlWhitespaceSensitivity::Ignore;
    let output = checked("<textarea value='initial'></textarea>", options);
    assert!(output.contains("></textarea"));

    let output = checked("<div class='code-sample'></div>", options);
    assert_eq!(output, "<div\n  class=\"code-sample\">\n</div>\n");
}

#[test]
fn markdown_markup() {
    use swc_next_formatter::markdown::{FormatOptions, format};

    let options = FormatOptions::default();
    let output = format("```angular-html\n<p   >{{x+1}}</p>\n```\n", options).unwrap();
    assert_eq!(output, "```angular-html\n<p>{{ x + 1 }}</p>\n```\n");

    let output = format("```html\n<p   >hello</p>\n```\n", options).unwrap();
    assert_eq!(output, "```html\n<p>hello</p>\n```\n");

    let output = format("```html\n---\na:   3\n---\n```\n", options).unwrap();
    assert_eq!(output, "```html\n---\na: 3\n---\n```\n");

    let source = "```html\n<plaintext>example\n```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "```html\n<span attr=\n```\n";
    assert_eq!(format(source, options).unwrap(), source);
}

#[test]
fn markup_ranges() {
    use swc_next_formatter::markup::{Dialect, FormatOptions, format, format_range};

    let html = FormatOptions::default();
    let source = "<main  >😀<p   id='a'>one</p><p   id='b'>two</p></main>";
    let edit = format_range(source, text_range(source, "id='a'"), html)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "<p   id='a'>one</p>");
    assert_eq!(
        apply_edit(source, edit),
        "<main  >😀<p id=\"a\">one</p><p   id='b'>two</p></main>"
    );

    let edit = format_range(source, text_range(source, "one</p><p"), html)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<p id=\"a\">one</p>\n<p id=\"b\">two</p>");

    let result = format_range(source, 9..10, html);
    assert!(result.is_err());

    let source = "<!-- prettier-ignore -->\n<p   >x</p>  <p>y</p>";
    let edit = format_range(source, text_range(source, "x"), html).unwrap();
    assert!(edit.is_none());

    let source = "<p>x</p>  <p   >y</p>";
    let edit = format_range(source, text_range(source, "  "), html).unwrap();
    assert!(edit.is_none());

    let source = "\u{feff}<p    >ok</p>";
    let edit = format_range(source, 0..source.len() as u32, html)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, format(source, html).unwrap());

    let mut xml = html;
    xml.syntax.dialect = Dialect::Xml;
    let source = "<r xml:space=\"preserve\">\n\t<b   id=\"x\"/>\n</r>";
    let edit = format_range(source, text_range(source, "id"), xml)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "<b   id=\"x\"/>");

    let source = "<r xml:space=\"preserve\"> a<json   id=\"1\">{\"a\":1}</json> b</r>";
    let edit = format_range(source, text_range(source, "id"), xml)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<json id=\"1\">{\"a\":1}</json>");

    let source = "<r><a/>text<b/></r>";
    let edit = format_range(source, text_range(source, "text"), xml).unwrap();
    assert!(edit.is_none());

    let source = "<r><!-- prettier-ignore --><!-- reason --><a  /><b  /></r>";
    let edit = format_range(source, text_range(source, "<a"), xml).unwrap();
    assert!(edit.is_none());

    let edit = format_range(source, text_range(source, "<b"), xml)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<b />");

    let source = "<svg xml:space=\"preserve\"><text  x=\"1\">a   b</text><text  >c</text></svg>";
    let edit = format_range(source, text_range(source, "x="), html)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<text x=\"1\">a   b</text>");
}

#[test]
fn markup_range_embedding() {
    use swc_next_formatter::markup::{MarkupDocumentProducer, SyntaxOptions};

    struct Guest(Range<u32>);

    impl EmbeddedDispatcher for Guest {
        fn dispatch_text<'a>(
            &self,
            context: FormatContext<'a, '_>,
            request: TextRequest<'a, '_>,
        ) -> DispatchResult<Doc<'a>> {
            let syntax = SyntaxOptions::default();
            let selected =
                context.produce_range(&MarkupDocumentProducer, request.source, self.0, &syntax);
            let selected = selected.unwrap().unwrap();
            assert_eq!(
                selected.source_range(),
                (0..request.source.len() as u32).into()
            );
            Ok(DispatchOutcome::Formatted(selected.into_document()))
        }
    }

    let session = FormatSession::default();
    let source = "<p  >x</p>";
    let syntax = SyntaxOptions::default();
    let selected = text_range(source, "p");
    let root = session.produce_range(&MarkupDocumentProducer, source, selected, &syntax);
    assert_eq!(
        root.unwrap().unwrap().print(session.print_options()),
        "<p>x</p>\n"
    );

    for range in [selected, (0..source.len() as u32).into()] {
        let guest = Guest(range);
        let context = session.context_with_dispatcher(&guest, EmbeddedOptions::default());
        for kind in [InputKind::Document, InputKind::Fragment] {
            let outcome = context.embed_text("html", kind, source).unwrap();
            let DispatchOutcome::Formatted(body) = outcome else {
                panic!("expected an embedded document")
            };
            assert_eq!(body.print(session.print_options()), "<p>x</p>");
        }
    }
}

#[test]
fn component_ranges() {
    use swc_next_formatter::markup::{Dialect, FormatOptions, format_range};

    let mut options = FormatOptions::default();
    options.syntax.dialect = Dialect::Vue;
    let source =
        "<script lang=\"ts\">let v=1</script>\n<template><p  >{{v as number+1}}</p></template>";
    let edit = format_range(source, text_range(source, "as number"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "{{ (v as number) + 1 }}");

    options.syntax.dialect = Dialect::Angular;
    let source = "@if(ready){<p   >{{name|uppercase}}</p>}";
    let edit = format_range(source, text_range(source, "uppercase"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "{{ name | uppercase }}");

    options.syntax.dialect = Dialect::Astro;
    let source = "---\nconst a=1\n---\n<Card   value={a+1} /><footer  >end</footer>";
    let edit = format_range(source, text_range(source, "a+1"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<Card value={a + 1} />");

    options.syntax.dialect = Dialect::Svelte;
    let source = "<svelte:options preserveWhitespace /><span    id='a'>  a   b  </span><script>let a=1</script>";
    let edit = format_range(source, text_range(source, "id="), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<span id=\"a\">  a   b  </span>");

    let source = "<template lang=\"pug\">\nh1 Title\np Body\n</template>";
    let edit = format_range(source, text_range(source, "Title"), options).unwrap();
    assert!(edit.is_none());
}

#[test]
fn markdown_css() {
    use swc_next_formatter::markdown::{FormatOptions, format};

    let options = FormatOptions::default();
    let output = format("~~~css\na{color:red}\n~~~\n", options).unwrap();
    assert!(output.contains("a {\n  color: red;\n}"));
    assert_eq!(format(&output, options).unwrap(), output);

    let source = "~~~css\na{color:red\n~~~\n";
    assert!(format(source, options).unwrap().contains("a{color:red\n"));

    for language in ["wxss", "pcss", "postcss"] {
        let source = format!("~~~{language}\na{{color:red}}\n~~~\n");
        let output = format(&source, options).unwrap();
        assert!(output.contains("a {\n  color: red;\n}"));
    }

    let output = format("~~~scss\n$x:1;\n~~~\n", options).unwrap();
    assert!(output.contains("$x: 1;\n"));

    for language in ["less", "less-css"] {
        let source = format!("~~~{language}\n@x:1;\n~~~\n");
        let output = format(&source, options).unwrap();
        assert!(output.contains("@x: 1;\n"));
    }

    let source = "~~~sass\n$x:1\n~~~\n";
    assert!(format(source, options).unwrap().contains("sass\n$x:1\n"));

    let source = "~~~scss\n@mixin x {\n~~~\n";
    assert!(
        format(source, options)
            .unwrap()
            .contains("scss\n@mixin x {\n")
    );
}

#[test]
fn graphql_documents() {
    use swc_next_formatter::graphql::{FormatOptions, format};

    let mut options = FormatOptions::default();
    options.layout.line_ending = LineEnding::CrLf;
    let output = format("\u{feff}{a}", options).unwrap();
    assert_eq!(output, "\u{feff}{\r\n  a\r\n}\r\n");
    assert_eq!(format(&output, options).unwrap(), output);

    let output = format("# @prettier\nquery{a}", options).unwrap();
    assert_eq!(output, "# @prettier\r\nquery {\r\n  a\r\n}\r\n");

    let output = format("\"\"\" a\n\"\"\" type T{f:Int}", options).unwrap();
    assert_eq!(
        output,
        "\"\"\" a\r\n\"\"\"\r\ntype T {\r\n  f: Int\r\n}\r\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    let output = format("{f(x:\"\"\"\n  a \n   \n  b\t\n\"\"\")}", options).unwrap();
    assert_eq!(
        output,
        "{\r\n  f(\r\n    x: \"\"\"\r\n    a \r\n     \r\n    b\t\r\n    \"\"\"\r\n  )\r\n}\r\n"
    );
    assert_eq!(format(&output, options).unwrap(), output);

    let source = "query { f(x: \"😀\") ? }";
    let error = format(source, FormatOptions::default()).unwrap_err();
    assert_eq!(error.span, text_range(source, "?"));

    let source = "query { f(a:3# comment\n}";
    let error = format(source, FormatOptions::default()).unwrap_err();
    assert_eq!(error.span, (13..13).into());

    let source = "query { f(a: 1e+) }";
    let error = format(source, FormatOptions::default()).unwrap_err();
    assert_eq!(error.span, text_range(source, "1e+"));
}

#[test]
fn graphql_ranges() {
    use swc_next_formatter::graphql::{FormatOptions, format_range};

    let options = FormatOptions::default();
    let source = "# 😀\nquery A{a}\nquery B{b}\n";
    let edit = format_range(source, text_range(source, "b"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.source_range, text_range(source, "query B{b}"));
    assert_eq!(
        apply_edit(source, edit),
        "# 😀\nquery A{a}\nquery B {\n  b\n}\n"
    );

    let result = format_range(source, 3..4, options);
    assert!(result.is_err());

    let source = "# prettier-ignore\nquery A{a}\nquery B{b}\n";
    let edit = format_range(source, text_range(source, "a"), options).unwrap();
    assert!(edit.is_none());

    let source = "query A{a} # prettier-ignore\nquery B{b}\n";
    let edit = format_range(source, text_range(source, "a"), options).unwrap();
    assert!(edit.is_none());

    let edit = format_range(source, text_range(source, "b"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.source_range, text_range(source, "query B{b}"));
    assert_eq!(
        apply_edit(source, edit),
        "query A{a} # prettier-ignore\nquery B {\n  b\n}\n"
    );

    let source = "query A{a} # prettier-ignore\n# prettier-ignore\nquery B{b}\n";
    let edit = format_range(source, 0..source.len() as u32 - 1, options).unwrap();
    assert!(edit.is_none());
}

#[test]
fn markdown_graphql() {
    use swc_next_formatter::markdown::{FormatOptions, format};

    let options = FormatOptions::default();
    let output = format("```gql\nquery{a}\n```\n", options).unwrap();
    assert_eq!(output, "```gql\nquery {\n  a\n}\n```\n");

    let output = format("```graphql\nquery{a} # tail\n```\n", options).unwrap();
    assert_eq!(output, "```graphql\nquery {\n  a\n} # tail\n```\n");

    let source = "```graphql\nquery{  a\n```\n";
    assert_eq!(format(source, options).unwrap(), source);
}

fn format_toml(source: &str, options: swc_next_formatter::toml::FormatOptions) -> String {
    use swc_next_formatter::toml::format;

    let output = format(source, options).unwrap();
    assert_eq!(format(&output, options).unwrap(), output);
    output
}

#[test]
fn toml_documents() {
    use swc_next_formatter::toml::{FormatOptions, SyntaxOptions, TomlDocumentProducer, format};

    let mut options = FormatOptions::default();
    let source = "\u{feff}[[ pkg . 'a.b' ]] # item\n\n\nn=0xFF_00\nd=1979-05-27 07:30Z";
    let output = format_toml(source, options);
    assert_eq!(
        output,
        "\u{feff}[[pkg.'a.b']] # item\n\nn = 0xFF_00\nd = 1979-05-27 07:30Z\n"
    );

    let source = "items=['first','second']";
    let syntax = SyntaxOptions::default();
    let encode = |layout| {
        FormatSession::new(layout)
            .produce(&TomlDocumentProducer, source, &syntax)
            .unwrap()
            .encode()
    };
    let bytes = encode(options.layout);
    let compact = PrintOptions {
        line_width: 12,
        indent_style: IndentStyle::Tab,
        indent_width: 4.try_into().unwrap(),
        ..Default::default()
    };
    assert_eq!(bytes, encode(compact));
    let session = FormatSession::default();
    let output = session.decode(&bytes).unwrap().print(compact);
    assert_eq!(output, "items = [\n\t'first',\n\t'second',\n]\n");

    let output = format_toml("# prettier-ignore\nraw= [ 1,2 ]\na=2", options);
    assert_eq!(output, "# prettier-ignore\nraw= [ 1,2 ]\na = 2\n");

    options.layout.line_ending = LineEnding::CrLf;
    let output = format_toml("a=[\"\"\"\n  text  \nmore\"\"\"]", options);
    assert_eq!(
        output,
        "a = [\r\n  \"\"\"\r\n  text  \r\nmore\"\"\",\r\n]\r\n"
    );

    options.layout.line_ending = LineEnding::Cr;
    assert!(format("x=1", options).is_err());
}

#[test]
fn toml_collections() {
    use swc_next_formatter::toml::{FormatOptions, Target, format};

    let mut options = FormatOptions::default();
    let output = format_toml(
        "dep={features=[\"a\" # keep\n,\"b\"],optional=true}",
        options,
    );
    assert_eq!(
        output,
        "dep = { features = [\n  \"a\", # keep\n  \"b\",\n], optional = true }\n"
    );

    let output = format_toml(
        "dep={features=[\"a\",\"b\"], # keep\noptional=true}",
        options,
    );
    assert_eq!(
        output,
        "dep = {\n  features = [\"a\", \"b\"], # keep\n  optional = true,\n}\n"
    );

    let output = format_toml("x=[1 # A\n, # B\n2]", options);
    assert_eq!(output, "x = [\n  1, # A\n  # B\n  2,\n]\n");

    let output = format_toml("x=[ # start\n1,\n\n2 # end\n]", options);
    assert_eq!(output, "x = [ # start\n  1,\n\n  2, # end\n]\n");

    let output = format_toml("x=[\n# empty\n]", options);
    assert_eq!(output, "x = [\n  # empty\n]\n");

    let source = "x={first=1,second=2}";
    options.layout.line_width = 12;
    let output = format_toml(source, options);
    assert_eq!(output, "x = { first = 1, second = 2 }\n");

    options.syntax.target = Target::V1_1;
    let output = format_toml(source, options);
    assert_eq!(output, "x = {\n  first = 1,\n  second = 2,\n}\n");

    options.syntax.target = Target::V1_0;
    assert!(format(&output, options).is_err());

    let output = format_toml("x=[{first=1,second=2}]", options);
    assert_eq!(output, "x = [\n  { first = 1, second = 2 },\n]\n");
}

#[test]
fn toml_syntax_options() {
    use swc_next_formatter::toml::{
        CollectionLayout, CommentStyle, DateTimeDelimiter, FormatOptions, QuoteStyle,
    };

    let mut options = FormatOptions::default();
    let source = "k=['text','C:\\new','say \"hi\"']";
    let output = format_toml(source, options);
    assert_eq!(output, "k = ['text', 'C:\\new', 'say \"hi\"']\n");

    options.syntax.quote_style = QuoteStyle::Double;
    let output = format_toml(source, options);
    assert_eq!(output, "k = [\"text\", 'C:\\new', 'say \"hi\"']\n");

    options.syntax.quote_style = QuoteStyle::Single;
    let output = format_toml("\"k\"=[\"text\",\"line\\nbreak\",\"I'm\"]", options);
    assert_eq!(output, "'k' = ['text', \"line\\nbreak\", \"I'm\"]\n");

    options.syntax.collection_layout = CollectionLayout::Auto;
    options.syntax.bracket_spacing = false;
    let output = format_toml("x=[\n{a=1,b=2},\n3\n]", options);
    assert_eq!(output, "x = [{a = 1, b = 2}, 3]\n");

    let output = format_toml("x=[[1,2],]", options);
    assert_eq!(output, "x = [\n  [1, 2],\n]\n");

    options.syntax.comment_style = CommentStyle::Spaced;
    options.syntax.trailing_comment_spaces = 2;
    let output = format_toml("#:schema example\nx=[1,#one\n2]", options);
    assert_eq!(output, "#:schema example\nx = [\n  1,  # one\n  2\n]\n");

    options.syntax.date_time_delimiter = DateTimeDelimiter::T;
    let output = format_toml("d=1979-05-27 07:32:00.12-07:00", options);
    assert_eq!(output, "d = 1979-05-27T07:32:00.12-07:00\n");

    options.syntax.separate_tables = true;
    let output = format_toml("[a]\n[a.b]\n['a.b']\n# title\n[b]", options);
    assert_eq!(output, "[a]\n[a.b]\n\n['a.b']\n\n# title\n[b]\n");
}

#[test]
fn toml_table_comments() {
    use swc_next_formatter::toml::FormatOptions;

    let mut options = FormatOptions::default();
    let source = "x=1\n# first\n  # second\n[[items]]";
    let output = format_toml(source, options);
    assert_eq!(output, "x = 1\n# first\n# second\n[[items]]\n");

    options.syntax.separate_tables = true;
    let output = format_toml(source, options);
    assert_eq!(output, "x = 1\n\n# first\n# second\n[[items]]\n");

    let output = format_toml("[a]\n# child\n[a.b]", options);
    assert_eq!(output, "[a]\n\n# child\n[a.b]\n");

    let output = format_toml("x=1\n# previous\n\n[b]", options);
    assert_eq!(output, "x = 1\n# previous\n\n[b]\n");

    let output = format_toml("# title\n[a]\n# key\nx=1\n# end", options);
    assert_eq!(output, "# title\n[a]\n# key\nx = 1\n# end\n");

    let output = format_toml("x=1\n# prettier-ignore\n[ raw ]", options);
    assert_eq!(output, "x = 1\n\n# prettier-ignore\n[ raw ]\n");
}

#[test]
fn toml_ranges() {
    use swc_next_formatter::toml::{FormatOptions, format_range};

    let mut options = FormatOptions::default();
    let source = "[ pkg ]\n  name={key='图'} # tail\nnext=1";
    let edit = format_range(source, text_range(source, "图"), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.original_text(source), "  name={key='图'} # tail");
    assert_eq!(
        apply_edit(source, edit),
        "[ pkg ]\nname = { key = '图' } # tail\nnext=1"
    );

    let at = text_range(source, "图").start;
    assert!(format_range(source, at..at + 1, options).is_err());
    assert!(format_range(source, at..at, options).unwrap().is_none());

    let source = "x=1\n\nz=3";
    let edit = format_range(source, 3..5, options).unwrap();
    assert!(edit.is_none());

    let source = "a=2\ntext='''a\n  b'''\nz=3";
    let edit = format_range(source, text_range(source, "  "), options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "text = '''a\n  b'''");

    let source = "\u{feff}a=1\nb=2";
    let edit = format_range(source, 0..source.len() as u32, options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, format_toml(source, options));

    options.syntax.separate_tables = true;
    let source = "x=1\n  # title\n[ pkg ]\ny=2";
    let range = text_range(source, "x=1\n  # title\n[ pkg ]");
    let edit = format_range(source, range, options).unwrap().unwrap();
    assert_eq!(apply_edit(source, edit), "x = 1\n\n# title\n[pkg]\ny=2");

    let range = text_range(source, "# title");
    let edit = format_range(source, range, options).unwrap().unwrap();
    assert_eq!(edit.original_text(source), "  # title");
    assert_eq!(apply_edit(source, edit), "x=1\n# title\n[ pkg ]\ny=2");
}

#[test]
fn toml_errors() {
    use swc_next_formatter::toml::{FormatOptions, format, format_range};

    let options = FormatOptions::default();
    let source = "ok=1\nbad=[1 2]";
    let error = format(source, options).unwrap_err();
    let at = text_range(source, "2").start;
    assert_eq!(error.span, (at..at).into());
    assert!(format_range(source, 0..2, options).is_err());

    let error = format("k=\"\\q\"", options).unwrap_err();
    assert_eq!(error.span, (3..5).into());

    let error = format("x=[1", options).unwrap_err();
    assert_eq!(error.span, (4..4).into());

    let output = format_toml("a=1\n\"a\"=2", options);
    assert_eq!(output, "a = 1\n\"a\" = 2\n");
}

#[test]
fn embedded_toml() {
    use swc_next_formatter::{markdown, markup};

    let mut options = markdown::FormatOptions::default();
    let source = "+++\ntitle='Home'\n+++\n\n```toml\nx=[1,2] # tail\n```\n";
    let output = markdown::format(source, options).unwrap();
    assert_eq!(
        output,
        "+++\ntitle = 'Home'\n+++\n\n```toml\nx = [1, 2] # tail\n```\n"
    );

    options.embedded.enabled = false;
    assert_eq!(markdown::format(source, options).unwrap(), source);

    let source = "```toml\nx= [\n```\n";
    let output = markdown::format(source, Default::default()).unwrap();
    assert_eq!(output, source);

    let source = "+++\ntitle='Home'\n+++\n<p>x</p>";
    let output = markup::format(source, Default::default()).unwrap();
    assert_eq!(output, "+++\ntitle = 'Home'\n+++\n\n<p>x</p>\n");
}

fn format_yaml(source: &str, options: swc_next_formatter::yaml::FormatOptions) -> String {
    use swc_next_formatter::yaml::format;

    let output = format(source, options).unwrap();
    assert_eq!(format(&output, options).unwrap(), output);
    output
}

#[test]
fn yaml_documents() {
    use swc_next_formatter::yaml::{SyntaxOptions, YamlDocumentProducer};

    let source = "items:\n  - key: |2\n      text\n  - |\n    note\n";
    let syntax = SyntaxOptions::default();
    let encode = |layout| {
        FormatSession::new(layout)
            .produce(&YamlDocumentProducer, source, &syntax)
            .unwrap()
            .encode()
    };
    let bytes = encode(PrintOptions::default());
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: 4.try_into().unwrap(),
        ..PrintOptions::default()
    };
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..PrintOptions::default()
    };
    for layout in [tabs, zero] {
        assert!(encode(layout) == bytes);
    }
    let session = FormatSession::default();
    let output = session.decode(&bytes).unwrap().print(tabs);
    assert_eq!(
        output,
        "items:\n    - key: |2\n        text\n    - |\n        note\n"
    );

    let output = session.decode(&bytes).unwrap().print(zero);
    assert_eq!(output, "items:\n - key: |2\n     text\n - |\n  note\n");
}

#[test]
fn yaml_flow_collections() {
    let mut options = swc_next_formatter::yaml::FormatOptions::default();
    let output = format_yaml("{? : default, named: override}\n", options);
    assert_eq!(output, "{ ? : default, named: override }\n");

    let output = format_yaml("[!!str , other, !!str ]\n", options);
    assert_eq!(output, "[!!str , other, !!str ]\n");

    options.syntax.bracket_spacing = false;
    let output = format_yaml("{ !!str : }\n", options);
    assert_eq!(output, "{!!str }\n");

    options.layout.line_width = 10;
    let output = format_yaml("[item, !!str ]\n", options);
    assert_eq!(output, "[\n  item,\n  !!str ,\n]\n");
}

#[test]
fn yaml_ignore() {
    let mut options = swc_next_formatter::yaml::FormatOptions::default();
    let source = "a:\n    # prettier-ignore\n    - x:   1\n      y: 2\n";
    let output = format_yaml(source, options);
    assert_eq!(output, "a:\n  # prettier-ignore\n  - x:   1\n    y: 2\n");

    options.layout.indent_width = 4.try_into().unwrap();
    let source = "a:\n  # prettier-ignore\n  x: |\n    a\n\n    b\n";
    let output = format_yaml(source, options);
    assert_eq!(
        output,
        "a:\n    # prettier-ignore\n    x: |\n      a\n\n      b\n"
    );
}

#[test]
fn yaml_scalars() {
    use swc_next_formatter::yaml::{FormatOptions, ProseWrap, format};

    let mut options = FormatOptions::default();
    let output = format_yaml("\t%YAML\t1.1\n---\non\n", options);
    assert_eq!(output, " %YAML\t1.1\n---\non\n");

    let output = format_yaml("? |\n  hello  \n: value\n", options);
    assert_eq!(output, "? |\n  hello  \n: value\n");

    let output = format_yaml("? |-\n  hello  \n# note\n: value\n", options);
    assert_eq!(output, "? |-\n  hello  \n# note\n: value\n");

    let error = format("x: 'abc''", options).unwrap_err();
    assert_eq!(error.span, (3..9).into());

    let error = format("x: \"abc\\\"", options).unwrap_err();
    assert_eq!(error.span, (3..9).into());

    let output = format_yaml("x: ''''", options);
    assert_eq!(output, "x: \"'\"\n");

    let output = format_yaml("x: \"abc\\\\\"", options);
    assert_eq!(output, "x: \"abc\\\\\"\n");

    let output = format_yaml("x: \"hello\\   \n  world\"\n", options);
    assert_eq!(output, "x: \"hello\\ \n  world\"\n");

    let output = format_yaml("x: \"hello\\\\ \n  world\"\n", options);
    assert_eq!(output, "x: \"hello\\\\\n  world\"\n");

    options.syntax.prose_wrap = ProseWrap::Always;
    options.layout.line_width = 15;
    let output = format_yaml("x: \"hello\\ wonderful world\"\n", options);
    assert_eq!(output, "x:\n  \"hello\\ wonderful\n  world\"\n");

    let source = "x: >-\n  first\n    more indented long content\n  last\n";
    let output = format_yaml(source, options);
    assert_eq!(output, source);

    options.layout.line_width = 12;
    let output = format_yaml("x: \"hello \t world\"\n", options);
    assert_eq!(output, "x:\n  \"hello \t world\"\n");

    let output = format_yaml("x: >-\n  hello \t world\n", options);
    assert_eq!(output, "x: >-\n  hello \t world\n");
}

fn yaml_edit(
    source: &str,
    selected: &str,
    options: swc_next_formatter::yaml::FormatOptions,
) -> Option<FormatEdit> {
    swc_next_formatter::yaml::format_range(source, text_range(source, selected), options).unwrap()
}

#[test]
fn yaml_ranges() {
    use swc_next_formatter::yaml::FormatOptions;

    let options = FormatOptions::default();
    let source = "root:\n    a:  1\n    b:   [2,3]  # note\n    c:  4\n";
    let edit = yaml_edit(source, "2,3", options).unwrap();
    assert_eq!(edit.original_text(source), "b:   [2,3]  # note");
    assert_eq!(
        apply_edit(source, edit),
        "root:\n    a:  1\n    b: [2, 3] # note\n    c:  4\n"
    );

    let source = "items:\n  -  a\n  -   b\n  -  c\n  -   d\n";
    let edit = yaml_edit(source, "  -   b\n  -  c\n", options).unwrap();
    assert_eq!(edit.original_text(source), "-   b\n  -  c");
    assert_eq!(
        apply_edit(source, edit),
        "items:\n  -  a\n  - b\n  - c\n  -   d\n"
    );

    let source = "# config\nfirst:   1\nsecond:   2\n";
    let edit = yaml_edit(source, "# config\nfirst", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "# config\nfirst: 1\nsecond:   2\n"
    );

    let source = "---\n  a:   1\n---\nb:   2\n---\nc:   3\n";
    let edit = yaml_edit(source, "1\n---\nb", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "---\na: 1\n---\nb: 2\n---\nc:   3\n"
    );

    let source = "---\n{a: 1,b: 2}\n...\n";
    let edit = yaml_edit(source, "a", options).unwrap();
    assert_eq!(edit.original_text(source), "{a: 1,b: 2}");
    assert_eq!(edit.replacement, "{ a: 1, b: 2 }");

    let source = "!!set\n?   apple\n?   pear\n";
    let edit = yaml_edit(source, "apple", options).unwrap();
    assert_eq!(apply_edit(source, edit), "!!set\n? apple\n?   pear\n");
}

#[test]
fn yaml_range_layout() {
    use swc_next_formatter::yaml::{FormatOptions, YamlDocumentProducer, format};

    let mut options = FormatOptions::default();
    options.layout.line_ending = LineEnding::CrLf;
    let source = "\u{feff}# 茶\r\nroot:\r\n  text:   |+\r\n    abc  \r\n\r\n  keep:   1\r\n";
    let edit = yaml_edit(source, "abc", options).unwrap();
    assert_eq!(edit.original_text(source), "text:   |+\r\n    abc  \r\n");
    assert_eq!(edit.replacement, "text: |+\r\n    abc  \r\n");

    let session = FormatSession::new(options.layout);
    let range = 0..source.len() as u32;
    let doc = session.produce_range(&YamlDocumentProducer, source, range, &options.syntax);
    let doc = doc.unwrap().unwrap();
    assert_eq!(doc.source_range(), text_range(source, source));
    assert_eq!(doc.print(options.layout), format(source, options).unwrap());

    let source = "message:   |+\r\n  value\r\n  ";
    let edit = yaml_edit(source, "value", options).unwrap();
    assert_eq!(apply_edit(source, edit), "message: |+\r\n  value\r\n  ");

    options.layout.line_width = 12;
    let source = "items:\r\n  - key:   [a,b,c]\r\n    other:  2\n";
    let edit = yaml_edit(source, "b,c", options).unwrap();
    assert_eq!(edit.original_text(source), "key:   [a,b,c]");
    assert_eq!(
        edit.replacement,
        "key:\r\n      [\r\n        a,\r\n        b,\r\n        c,\r\n      ]"
    );

    let source = "a:   1\rb:   2\rc:   3\r";
    let edit = yaml_edit(source, "b", options).unwrap();
    assert_eq!(apply_edit(source, edit), "a:   1\rb: 2\rc:   3\r");

    let source = "\u{feff}a:   1\nb:   2";
    let edit = yaml_edit(source, "b", options).unwrap();
    assert_eq!(edit.replacement, "b: 2");

    let edit = yaml_edit(source, source, options).unwrap();
    assert_eq!(edit.replacement, format(source, options).unwrap());
    assert!(edit.replacement.starts_with("\u{feff}a: 1\r\n"));
}

#[test]
fn yaml_range_selection() {
    use swc_next_formatter::yaml::{FormatOptions, FormatRangeError, format_range};

    let options = FormatOptions::default();
    let source = "a:   1\n# prettier-ignore\nb:  [2,3]\nc:   4\n";
    assert_eq!(yaml_edit(source, "2,3", options), None);

    let edit = yaml_edit(source, "1\n# prettier-ignore\nb:  [2,3]\nc", options).unwrap();
    assert_eq!(edit.replacement, "a: 1\n# prettier-ignore\nb:  [2,3]\nc: 4");

    let source = "items:\n  # prettier-ignore\n  - key:   1\n";
    assert_eq!(yaml_edit(source, "key", options), None);

    let source = "list: [a,\n  # prettier-ignore\n  {b:  2}, c]\n";
    assert_eq!(yaml_edit(source, "b:", options), None);

    let source = "名: 値\n\nx:   1\n";
    assert_eq!(yaml_edit(source, "値", options), None);
    assert_eq!(yaml_edit(source, "\n\n", options), None);
    assert_eq!(format_range(source, 0..0, options).unwrap(), None);

    let split = format_range(source, 1..1, options);
    assert!(matches!(split, Err(FormatRangeError::InvalidRange { .. })));

    let invalid = format_range(source, 0..source.len() as u32 + 1, options);
    assert!(matches!(
        invalid,
        Err(FormatRangeError::InvalidRange { .. })
    ));

    let source = "名:   値\r\nbad: [a}\r\n";
    let invalid = format_range(source, 0..3, options);
    assert!(
        matches!(invalid, Err(FormatRangeError::Format(e)) if e.span == text_range(source, "}"))
    );

    let source = "# @format\ra:   1\rb:   2\r";
    let edit = yaml_edit(source, "b", options).unwrap();
    assert_eq!(edit.replacement, "b: 2");
}

#[test]
fn yaml_line_endings() {
    let options = swc_next_formatter::yaml::FormatOptions::default();
    let source = "title: one\r\n  two\rtext: |\r  a\r\n  b  \r\n\r\nnext:   1\n";
    let output = format_yaml(source, options);
    assert_eq!(
        output,
        "title: one\n  two\ntext: |\n  a\n  b  \n\nnext: 1\n"
    );

    let source = "a:  1\r\n# prettier-ignore\r\nb:\r\n  x:  2\r  y:   3\r\n";
    let output = format_yaml(source, options);
    assert_eq!(output, "a: 1\n# prettier-ignore\nb:\n  x:  2\n  y:   3\n");
}

#[test]
fn markdown_json_fences() {
    use swc_next_formatter::markdown::{FormatOptions, format};

    let options = FormatOptions::default();
    let output = format("```json\n{\"a\":[1,2]}\n```\n", options).unwrap();
    assert_eq!(output, "```json\n{ \"a\": [1, 2] }\n```\n");

    let output = format("```jsonc\n{\"a\":1,}\n```\n", options).unwrap();
    assert_eq!(output, "```jsonc\n{ \"a\": 1 }\n```\n");

    let output = format("```json\n{\"a\":1,}\n```\n", options).unwrap();
    assert_eq!(output, "```json\n{ \"a\": 1 }\n```\n");

    let output = format("```jsonc\n{\"x\":1} // tail\n```\n", options).unwrap();
    assert_eq!(output, "```jsonc\n{ \"x\": 1 } // tail\n```\n");

    let output = format("```json.stringify\n[1,2]\n```\n", options).unwrap();
    assert_eq!(output, "```json.stringify\n[\n  1,\n  2\n]\n```\n");

    let source = "```json-stringify\n[1,2]\n```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "```json\n{\"a\":}\n```\n";
    assert_eq!(format(source, options).unwrap(), source);
}

#[test]
fn markdown_yaml() {
    use swc_next_formatter::markdown::{FormatOptions, format};

    let options = FormatOptions::default();
    let source = "```yaml\na: 1\n# comment\n\n```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "> ```yaml\n> a: 1\n> # comment\n>\n> ```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let output = format("```yaml\nmessage:   |+\n  value\n\n```\n", options).unwrap();
    assert_eq!(output, "```yaml\nmessage: |+\n  value\n\n```\n");
    assert_eq!(format(&output, options).unwrap(), output);

    let output = format("> ```yaml\n> m:   |+\n>   value  \n> ```\n", options).unwrap();
    assert_eq!(output, "> ```yaml\n> m: |+\n>   value  \n> ```\n");

    let source = "> ```yaml\n> |-\n>   hello\n> ```\n";
    let output = format(source, options).unwrap();
    assert_eq!(output, source);

    let source = "- ```yaml\n  >-\n    hello\n  ```\n";
    let output = format(source, options).unwrap();
    assert_eq!(output, source);

    let output = format("---\nmessage:   |+\n  value\n\n---\n", options).unwrap();
    assert_eq!(output, "---\nmessage: |+\n  value\n\n---\n");
}

fn mdx_options() -> swc_next_formatter::markdown::FormatOptions {
    use swc_next_formatter::markdown::{Dialect, FormatOptions};
    let mut options = FormatOptions::default();
    options.syntax.dialect = Dialect::Mdx;
    options
}

fn check_mdx(source: &str, expected: &str) {
    check_mdx_with_options(source, expected, mdx_options());
}

fn check_mdx_with_options(
    source: &str,
    expected: &str,
    options: swc_next_formatter::markdown::FormatOptions,
) {
    use swc_next_formatter::markdown::{format, format_ast};
    let doc = options.syntax.parse(source);
    assert_eq!(format(source, options).unwrap(), expected);
    assert_eq!(format_ast(&doc, options).unwrap(), expected);
    assert_eq!(format(expected, options).unwrap(), expected);
}

fn check_jsx_fence(lang: &str, source: &str, expected: &str) {
    use swc_next_formatter::{BuiltinFormatters, markdown};

    let source = format!("```{lang}\n{source}\n```\n");
    let expected = format!("```{lang}\n{expected}\n```\n");
    let markdown = markdown::FormatOptions::default();
    for options in [markdown, mdx_options()] {
        let mut guests = BuiltinFormatters::for_markdown(options.syntax);
        for semicolons in [Semicolons::Always, Semicolons::AsNeeded] {
            guests.js.semicolons = semicolons;
            let format =
                |text: &str| markdown::format_with_dispatcher(text, options, &guests).unwrap();
            let output = format(&source);
            assert_eq!(output, expected);
            assert_eq!(format(&output), output);
        }
    }
}

#[test]
fn markdown_jsx_fences() {
    check_jsx_fence("jsx", "(<Button/>)", "<Button />");

    check_jsx_fence("jsx", ";<Button/>", "<Button />");

    check_jsx_fence("tsx", "<List<T>/>; // note", "<List<T> /> // note");

    check_jsx_fence("js", "<>Hello</>", "<>Hello</>");

    check_mdx(
        "```jsx\nrender(<Button/>)\n```",
        "```jsx\nrender(<Button />);\n```\n",
    );

    check_mdx(
        "```jsx\n<Button onClick={() => {save()}}/>\n```",
        "```jsx\n<Button\n  onClick={() => {\n    save();\n  }}\n/>\n```\n",
    );

    check_mdx(
        "```jsx\n\"use client\";\n<App/>\n```",
        "```jsx\n\"use client\";\n<App />;\n```\n",
    );
}

#[test]
fn mdx_expressions() {
    check_mdx(
        "Total: {price * quantity * tax}",
        "Total: {price * quantity * tax}\n",
    );

    check_mdx("Hello   {name ?? 'a  b'}!", "Hello {name ?? 'a  b'}!\n");

    check_mdx(
        "A {/}/.test(s) ? `}` : 'a   b'}",
        "A {/}/.test(s) ? `}` : 'a   b'}\n",
    );

    check_mdx(
        "Start {ok &&\n <Tag n={1+2}/>} end",
        "Start {ok &&\n <Tag n={1+2}/>} end\n",
    );
}

#[test]
fn mdx_modules() {
    use swc_next_formatter::markdown::{ProseWrap, format};
    use swc_next_formatter_host::EmbeddedErrorKind;

    check_mdx("import A from 'a'", "import A from \"a\";\n");

    check_mdx(
        "export { name }\n\nfrom 'lib'\n\n#  next",
        "export { name } from \"lib\";\n\n# next\n",
    );

    check_mdx(
        "import { a as name } from 'pkg'\n\nexport {name}\n\nfrom \"lib\"",
        "import { a as name } from \"pkg\";\n\nexport { name };\n\nfrom \"lib\"\n",
    );

    check_mdx("  import A from 'a'", " import A from 'a'\n");

    check_mdx("export\tconst x = 1", " export const x = 1\n");

    check_mdx("  import data\n===", " import data\n===\n");

    check_mdx("# import data", "# import data\n");

    check_mdx(
        "<Notice>\n  import a CSV file.\n</Notice>",
        "<Notice>\n import a CSV file.\n</Notice>\n",
    );

    let mut options = mdx_options();
    for wrap in [ProseWrap::Always, ProseWrap::Never] {
        options.syntax.prose_wrap = wrap;
        let output = format("import\na CSV file.", options).unwrap();
        assert_eq!(output, " import a CSV file.\n");
        assert_eq!(format(&output, options).unwrap(), output);
    }

    check_mdx(
        "export const s = `a\n\nb  c`\n\n#  title",
        "export const s = `a\n\nb  c`;\n\n# title\n",
    );

    check_mdx(
        "export const count = 2\n \n- first\n- second",
        "export const count = 2;\n\n- first\n- second\n",
    );

    check_mdx(
        "export const code = `start\n{/* prettier-ignore */}\nend`",
        "export const code = `start\n{/* prettier-ignore */}\nend`;\n",
    );

    check_mdx(
        "export const x = ;\n\n#   Next",
        "export const x = ;\n\n# Next\n",
    );

    check_mdx("import x from 'x'\nrun()", "import x from 'x'\nrun()\n");

    let rows = "  { id: 1 },\n\n".repeat(30);
    let module = format!("export const rows = [\n{rows}  {{ id: 2 }},\n]");
    let source = format!("{module}\n\n#   After   #\n\n*Tail*   word.");
    let expected = format!("{module};\n\n# After\n\n_Tail_ word.\n");
    check_mdx(&source, &expected);

    let mut limited = mdx_options();
    limited.embedded.max_depth = 1;
    let error = format("export const theme = css`color:red;`", limited).unwrap_err();
    assert_eq!(error.kind(), EmbeddedErrorKind::DepthLimit { max_depth: 1 });

    let body = "A paragraph.\n\n".repeat(30);
    let source = format!("export const copy = `{body}End.`\n\n#   Next\n");
    let expected = format!("export const copy = `{body}End.`;\n\n# Next\n");
    check_mdx(&source.replace('\n', "\r\n"), &expected);

    let items = "  1,\n\n".repeat(80);
    let source = format!("export const items = [\n{items}]\n\n- first\n- second\n");
    let expected = format!(
        "export const items = [\n{}\n];\n\n- first\n- second\n",
        items.trim_end()
    );
    check_mdx(&source, &expected);
}

#[test]
fn mdx_components() {
    check_mdx(
        "> <strong>Read\n</strong>more",
        "> <strong>Read\n> </strong>more\n",
    );

    check_mdx(
        "<Card>**title**</Card>\nmore",
        "<Card>**title**</Card>\nmore\n",
    );

    check_mdx(
        "A <X {...props} />  **end**",
        "A <X {...props} /> **end**\n",
    );

    check_mdx(
        "Try <Demo markdown=\"Note[^1]\n[^1]: Details\" />.",
        "Try <Demo markdown=\"Note[^1]\n[^1]: Details\" />.\n",
    );

    check_mdx(
        "Use <Demo source=\"Name\n| --- |\nAlice\" />.",
        "Use <Demo source=\"Name\n| --- |\nAlice\" />.\n",
    );

    check_mdx(
        "Text <Badge\n  active={a > b}\n  label=\"one\n#   two\"\n/>.\n#   Next",
        "Text <Badge\n  active={a > b}\n  label=\"one\n#   two\"\n/>.\n\n# Next\n",
    );

    check_mdx(
        "Before\n<Demo\n  text=\"Note\n[^a]: hi\"\n/> after.",
        "Before\n<Demo\n  text=\"Note\n[^a]: hi\"\n/> after.\n",
    );

    check_mdx(
        "<Card>\n<Demo\n title=\"One\nTwo\" /> after.\n</Card>",
        "<Card>\n<Demo\n title=\"One\nTwo\" /> after.\n</Card>\n",
    );

    check_mdx(
        "Text <Badge title=\"oops\n#   Real",
        "Text <Badge title=\"oops\n\n# Real\n",
    );

    check_mdx(
        "Example `code\n<Tag title='`\n# Title\n`'/>`",
        "Example `code\n<Tag title='`\n\n# Title\n\n`'/>`\n",
    );

    check_mdx(
        "Example \\<Tag title='\n# Title\n'/>",
        "Example \\<Tag title='\n\n# Title\n\n'/>\n",
    );

    check_mdx("<A/>\n<i>x</i>  \nnext", "<A />\n<i>x</i>  \nnext\n");

    check_mdx("<Box>\n<i>*x*</i>\n</Box>", "<Box>\n<i>_x_</i>\n</Box>\n");

    let source = "<Box>\n<i>`{name+1}`</i>\n</Box>\n";
    check_mdx(source, source);

    let source = "> <Box>\n> <i>`a   b`</i>\n> </Box>\n";
    check_mdx(source, source);

    let source = "- <Box>\n  <i>[x](file \"a   b\")</i>\n  </Box>\n";
    check_mdx(source, source);

    check_mdx("<A/><B>text</B>", "<A/><B>text</B>\n");

    check_mdx(
        "<Name>{first} {last}</Name>",
        "<Name>{first} {last}</Name>\n",
    );

    check_mdx("<A>{' '}</A>", "<A>{' '}</A>\n");

    let source = "<Wrap>\n  <A>text{' '}word</A>\n</Wrap>\n";
    check_mdx(source, source);

    let source = "<Wrap>\n  <A>{\" \"}word</A>\n  <B>text</B>\n</Wrap>\n";
    check_mdx(source, source);

    let source = "<Before/>\n\n<Wrap>\n  <A>text{('\\x20')}word</A>\n</Wrap>\n\n<After/>";
    let expected = "<Before />\n\n<Wrap>\n  <A>text{('\\x20')}word</A>\n</Wrap>\n\n<After />\n";
    check_mdx(source, expected);

    check_mdx("<A> <Icon/> </A>", "<A> <Icon/> </A>\n");

    check_mdx(
        "<Panel>\n  <Button>Go <Icon/></Button>\n</Panel>",
        "<Panel>\n<Button>Go <Icon/></Button>\n</Panel>\n",
    );

    check_mdx("<Icon/>\nA new <Example/>", "<Icon />\nA new <Example/>\n");

    check_mdx(
        "<Panel>\n<Label count={n+1}>Hello {name}</Label>\n</Panel>",
        "<Panel>\n  <Label count={n + 1}>Hello {name}</Label>\n</Panel>\n",
    );

    check_mdx("<Card>\n#   Title\n</Card>", "<Card>\n# Title\n</Card>\n");

    check_mdx("<Note>\n-   one\n</Note>", "<Note>\n- one\n</Note>\n");

    check_mdx("> <UI.Card n={a+b}/>", "> <UI.Card n={a + b} />\n");

    check_mdx("> <X\r\n>   n={a+b}\r\n> />", "> <X n={a + b} />\n");

    check_mdx(
        "> <Box title=\"one\n> two\"/>",
        "> <Box\n>   title=\"one\n> two\"\n> />\n",
    );

    check_mdx(
        "- item\n<Box title=\"one\n  two\"/>\nnext",
        "- item\n  <Box\n    title=\"one\n  two\"\n  />\n\nnext\n",
    );

    check_mdx(
        "> item\n> {value} <Icon\n> title=\"one\" />\nnext",
        "> item\n> {value} <Icon\n> title=\"one\" />\n\nnext\n",
    );

    let mut wide = mdx_options();
    wide.layout.indent_width = 4.try_into().unwrap();
    let source = "> - intro\n>   <Box title={`one\n>   \n>       two`}/>";
    let expected = "> - intro\n>     <Box\n>         title={`one\n>   \n>       two`}\n>     />\n";
    check_mdx_with_options(source, expected, wide);

    wide.embedded.enabled = false;
    let expected = "> - intro\n>     <Box title={`one\n>   \n>       two`}/>\n";
    check_mdx_with_options(source, expected, wide);

    check_mdx("<A/><B/>", "<A />\n<B />\n");

    check_mdx("<A v={1+} />", "<A v={1+} />\n");

    check_mdx(
        "{/* prettier-ignore */}\n<A n={a+b}/>",
        "{/* prettier-ignore */}\n<A n={a+b}/>\n",
    );

    check_mdx(
        "```mdx\n<A n={1+2}/>\n```",
        "```mdx\n<A n={1 + 2} />\n```\n",
    );

    let mut options = mdx_options();
    options.syntax.prose_wrap = swc_next_formatter::markdown::ProseWrap::Never;
    let source = "<Card>\n<Title>Hello\nworld</Title>\n</Card>\n";
    check_mdx_with_options(source, source, options);

    let source = "<Wrap>\nHello\nworld <Icon/>\n</Wrap>\n";
    let text = swc_next_formatter::markdown::format(source, options).unwrap();
    assert_eq!(text, source);

    let source = "<Icon/>\nHello\nworld <Link/>\n";
    let text = swc_next_formatter::markdown::format(source, options).unwrap();
    assert_eq!(text, "<Icon />\nHello world <Link/>\n");

    let source = "<Badge></Badge>\nHello\nworld <Icon/>\n";
    let expected = "<Badge></Badge>\nHello world <Icon/>\n";
    check_mdx_with_options(source, expected, options);

    let source = "<Badge>\n</Badge>\nHello\nworld <Icon/>\n";
    check_mdx_with_options(source, expected, options);

    let source = "<A><B/></A>\nHello\nworld <Icon/>\n";
    let expected = "<A>\n  <B />\n</A>\nHello world <Icon/>\n";
    check_mdx_with_options(source, expected, options);

    let source = "<Wrap> <Badge/>\nHello\nworld <Icon/>\n</Wrap>\n";
    check_mdx_with_options(source, source, options);

    options.syntax.prose_wrap = swc_next_formatter::markdown::ProseWrap::Preserve;
    options.layout.line_width = 10;
    let source = "<Box name=\"hi\" value={v}>\n  <X/> </Box>\n";
    check_mdx_with_options(source, source, options);

    let source = "<A>Hello world</A>\n";
    let text = swc_next_formatter::markdown::format(source, options).unwrap();
    assert_eq!(text, source);

    options.syntax.prose_wrap = swc_next_formatter::markdown::ProseWrap::Always;
    let text = swc_next_formatter::markdown::format("{ok && <X/>} next", options).unwrap();
    assert_eq!(text, "{ok && <X/>} next\n");

    let source = "<Wrap>\n{value} <Icon/>\n</Wrap>\n";
    let text = swc_next_formatter::markdown::format(source, options).unwrap();
    assert_eq!(text, source);

    let source = "<A>{first} <Icon/></A>\n";
    let text = swc_next_formatter::markdown::format(source, options).unwrap();
    assert_eq!(text, source);

    let source = "<A>\n<B>hello world</B>\n</A>";
    let text = swc_next_formatter::markdown::format(source, options).unwrap();
    assert_eq!(text, "<A>\n  <B>hello world</B>\n</A>\n");

    let source = "<C/> <A>\n<B>hello world</B>\n</A> <D/>";
    let dispatcher = swc_next_formatter::BuiltinFormatters::for_markdown(options.syntax);
    let encode = |layout| {
        let session = FormatSession::new(layout);
        let context = session.context_with_dispatcher(&dispatcher, options.embedded);
        context
            .produce(
                &swc_next_formatter::markdown::MarkdownDocumentProducer,
                source,
                &options.syntax,
            )
            .unwrap()
            .encode()
    };
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: 4.try_into().unwrap(),
        ..PrintOptions::default()
    };
    let bytes = encode(options.layout);
    assert_eq!(bytes, encode(tabs));
    let arena = Allocator::new();
    let doc = Doc::decode(&arena, &bytes).unwrap();
    assert_eq!(
        doc.print(tabs),
        "<C />\n<A>\n\t<B>hello world</B>\n</A>\n<D />\n"
    );

    options.embedded.enabled = false;
    let text = swc_next_formatter::markdown::format("<A n={1+2}/>", options).unwrap();
    assert_eq!(text, "<A n={1+2}/>\n");
}

#[test]
fn markdown_source_and_ast() {
    use swc_next_formatter::markdown::{FormatOptions, format, format_ast};

    let mut options = FormatOptions::default();
    options.layout.line_ending = LineEnding::CrLf;
    let input = "\u{feff}> - example\r\n>   ```ts\r\n>   const x:number=1\r\n>   ```\r\n";
    let expected = "\u{feff}> - example\r\n>   ```ts\r\n>   const x: number = 1;\r\n>   ```\r\n";
    let output = format(input, options).unwrap();
    assert_eq!(output, expected);
    assert_eq!(
        format_ast(
            &swc_next_formatter::markdown::parse_document(input),
            options
        )
        .unwrap(),
        expected
    );
    assert_eq!(format(&output, options).unwrap(), output);
}

fn markdown_edit(
    source: &str,
    selected: &str,
    options: swc_next_formatter::markdown::FormatOptions,
) -> Option<FormatEdit> {
    use swc_next_formatter::markdown::{format_ast_range, format_range};
    let requested = text_range(source, selected);
    let edit = format_range(source, requested, options).unwrap();
    let ast = options.syntax.parse(source);
    assert_eq!(format_ast_range(&ast, requested, options).unwrap(), edit);
    edit
}

#[test]
fn mdx_range() {
    let source = "😀\n\n<X n={1+2}/>\n\n#   Title\n";
    let edit = markdown_edit(source, "1+2", mdx_options()).unwrap();
    assert_eq!(edit.original_text(source), "<X n={1+2}/>");
    assert_eq!(
        apply_edit(source, edit),
        "😀\n\n<X n={1 + 2} />\n\n#   Title\n"
    );

    let source = "    - item\n    -\n    # Heading\n";
    let edit = markdown_edit(source, "item", mdx_options()).unwrap();
    let result = apply_edit(source, edit);
    assert_eq!(result, "-    item\n   -\n    # Heading\n");
    assert_eq!(markdown_edit(&result, "item", mdx_options()), None);

    let mut options = mdx_options();
    options.syntax.prose_wrap = swc_next_formatter::markdown::ProseWrap::Never;
    let source = "<Wrap>\nIntro\n<Badge/>\nHello\nworld <Icon/>\n</Wrap>\n";
    assert_eq!(markdown_edit(source, "Hello", options), None);

    let source = "😀\n\nexport const count = 2\r\n \t\r\n- first\r\n- second\r\n";
    let edit = markdown_edit(source, "count", mdx_options()).unwrap();
    assert_eq!(edit.original_text(source), "export const count = 2");
    assert_eq!(
        apply_edit(source, edit),
        "😀\n\nexport const count = 2;\r\n \t\r\n- first\r\n- second\r\n"
    );
}

#[test]
fn markdown_range_blocks() {
    let options = swc_next_formatter::markdown::FormatOptions::default();
    let source = "#   first\n#   second\n#   third\n";
    let edit = markdown_edit(source, "eco", options).unwrap();
    assert_eq!(edit.original_text(source), "#   second");
    assert_eq!(apply_edit(source, edit), "#   first\n# second\n#   third\n");

    let edit = markdown_edit(source, "first\n#   sec", options).unwrap();
    assert_eq!(apply_edit(source, edit), "# first\n\n# second\n#   third\n");

    let source = "> +   one\n> +   two\n\n#   after\n";
    let edit = markdown_edit(source, "two", options).unwrap();
    assert_eq!(apply_edit(source, edit), "> - one\n> - two\n\n#   after\n");

    let source = "|a|\n|-|\n|body|\n\n#   after";
    let edit = markdown_edit(source, "body", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "| a    |\n| ---- |\n| body |\n\n#   after"
    );

    let source = "intro\n\n+  one\n\n-  two\n\n#   after";
    let edit = markdown_edit(source, "one", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "intro\n\n- one\n\n* two\n\n#   after"
    );

    let source = "[ref]: /target\n\nRead   [ref] now.\n\n#   after";
    let edit = markdown_edit(source, "ref] now", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "[ref]: /target\n\nRead [ref] now.\n\n#   after"
    );

    let source = "paragraph\n_ _ _\n\n# after";
    let edit = markdown_edit(source, "_ _ _", options).unwrap();
    assert_eq!(apply_edit(source, edit), "paragraph\n***\n\n# after");

    let source = "---\n\n# title\n\n***\n\nend";
    assert_eq!(markdown_edit(source, "***", options), None);
}

#[test]
fn markdown_range_boundaries() {
    use swc_next_formatter::markdown::{self, FormatRangeError};
    let mut options = markdown::FormatOptions::default();
    let source = "> one   two\n>\nbaz\n";
    let edit = markdown_edit(source, "one", options).unwrap();
    assert_eq!(apply_edit(source, edit), "> one two\n>\nbaz\n");

    let source = "- > quoted   words\n  >\noutside\n";
    let edit = markdown_edit(source, "quoted", options).unwrap();
    assert_eq!(apply_edit(source, edit), "- > quoted words\n  >\noutside\n");

    let source = "> before   text\n> <!-- prettier-ignore -->\n> ##   ignored   heading\n";
    let edit = markdown_edit(source, "prettier-ignore -->\n> ##   ignored", options);
    assert!(edit.is_none());

    let edit = markdown_edit(
        source,
        "> <!-- prettier-ignore -->\n> ##   ignored",
        options,
    );
    assert!(edit.is_none());

    let edit = markdown_edit(source, "before   text", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        source.replace("before   text", "before text")
    );

    let source = "> - foo   bar\n> - <!-- prettier-ignore -->\n>   #   Title\n";
    let selected = "> - <!-- prettier-ignore -->\n>   #   Title";
    assert_eq!(markdown_edit(source, selected, options), None);

    let selected = "- <!-- prettier-ignore -->\n>   #   Title";
    assert_eq!(markdown_edit(source, selected, options), None);

    let edit = markdown_edit(source, "foo   bar\n> - <!-- prettier-ignore -->", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        source.replace("foo   bar", "foo bar")
    );

    let source = "+  one  word\n\n  # Heading";
    let edit = markdown_edit(source, "one", options).unwrap();
    assert_eq!(apply_edit(source, edit), "-  one word\n\n  # Heading");

    options.layout.line_ending = LineEnding::CrLf;
    let source = "\u{feff}#   café\r\n\r\n#   next  \t\r\n\r\n";
    let edit = markdown_edit(source, "é", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "\u{feff}# café\r\n\r\n#   next  \t\r\n\r\n"
    );

    let edit = markdown_edit(source, "next", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "\u{feff}#   café\r\n\r\n# next  \t\r\n\r\n"
    );

    let edit = markdown_edit(source, source, options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        markdown::format(source, options).unwrap()
    );

    assert_eq!(markdown_edit(source, "", options), None);
    assert_eq!(markdown_edit(source, "\r\n\r\n", options), None);
    let split = source.find('é').unwrap() as u32 + 1;
    assert!(matches!(
        markdown::format_range(source, split..split, options),
        Err(FormatRangeError::InvalidRange { .. })
    ));
    assert!(markdown::format_range(source, 0..source.len() as u32 + 1, options).is_err());

    let source = "#   selected\n\n<!-- prettier-ignore -->\n#   keep\n";
    assert_eq!(markdown_edit(source, "keep", options), None);

    let source =
        "<!-- prettier-ignore-start -->\n#   keep\n<!-- prettier-ignore-end -->\n\n#   after";
    assert_eq!(markdown_edit(source, "keep", options), None);
    let edit = markdown_edit(
        source,
        "keep\n<!-- prettier-ignore-end -->\n\n#   after",
        options,
    )
    .unwrap();
    assert_eq!(edit.original_text(source), "#   after");

    let source = "> <!-- prettier-ignore -->\n> #   keep\n>\n> #   other";
    assert_eq!(markdown_edit(source, "keep", options), None);
}

#[test]
fn markdown_range_embeds() {
    use swc_next_formatter::markdown;
    let options = markdown::FormatOptions::default();
    let source = "#   title\n\n```ts\nconst value:number=1\n```\n\n```js\nconst last=2\n```";
    let edit = markdown_edit(source, "number", options).unwrap();
    assert_eq!(
        apply_edit(source, edit),
        "#   title\n\n```ts\nconst value: number = 1;\n```\n\n```js\nconst last=2\n```"
    );

    let mut disabled = options;
    disabled.embedded.enabled = false;
    assert_eq!(markdown_edit(source, "number", disabled), None);

    let mut limited = options;
    limited.embedded.max_depth = 0;
    let edit = markdown_edit(source, "title", limited).unwrap();
    assert_eq!(edit.replacement, "# title");
    let start = source.find("number").unwrap() as u32;
    assert!(markdown::format_range(source, start..start + 1, limited).is_err());

    let mut ast = swc_next_formatter::markdown::parse_document(source);
    let swc_next_formatter_markdown::BlockKind::Heading(heading) = &mut ast.blocks[0].kind else {
        unreachable!()
    };
    heading.level = 2;
    let edit = markdown::format_ast_range(&ast, 0..1, options)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "## title");

    let source = "[^x]:\n    ```js\n    const t=`a\n\n    b`;\n    ```\n\nNote.[^x]\n";
    let edit = markdown_edit(source, "const", options).unwrap();
    assert_eq!(apply_edit(source, edit), source.replace("t=", "t = "));
    assert_eq!(markdown_edit(source, "const", disabled), None);
}

#[test]
fn range_dispatcher() {
    use swc_next_formatter::{markdown, markup};

    struct Guest(&'static str);
    impl EmbeddedDispatcher for Guest {
        fn dispatch_text<'a>(
            &self,
            context: FormatContext<'a, '_>,
            request: TextRequest<'a, '_>,
        ) -> DispatchResult<Doc<'a>> {
            assert_eq!(request.source, self.0);
            let mut writer = Writer::new(context.allocator());
            writer.cursor();
            writer.text("formatted");
            Ok(DispatchOutcome::Formatted(writer.finish()))
        }
    }

    let source = "```guest\nother\n```\n\n```guest\nselected\n```";
    let start = source.find("selected").unwrap() as u32;
    let options = markdown::FormatOptions::default();
    let guest = Guest("selected\n");
    let edit = markdown::format_range_with_dispatcher(source, start..start + 1, options, &guest)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "```guest\nformatted\n```");

    let source = "  <script>x</script>";
    let selected = text_range(source, "x");
    let options = markup::FormatOptions::default();
    let edit = markup::format_range_with_dispatcher(source, selected, options, &Guest("x"))
        .unwrap()
        .unwrap();
    assert_eq!(edit.replacement, "<script>\n    formatted\n  </script>");
}

#[test]
fn markdown_fence_dispatch() {
    use swc_next_formatter::markdown::{FormatOptions, ProseWrap, format};

    let mut options = FormatOptions::default();
    let source = "```js\n```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "> ```js\n> ```\n\nNext.\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "> ```js\n>\n> ```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "[^demo]:\n    ```js\n    const t=`one\n\n    two`;\n    ```\n";
    let result = format(source, options).unwrap();
    assert_eq!(
        result,
        "[^demo]:\n    ```js\n    const t = `one\n\n    two`;\n    ```\n"
    );
    assert_eq!(format(&result, options).unwrap(), result);

    let source = "> [^x]:\n>     ```js\n>     const a=1\n>     \n>     foo( 1,2,3 )\n>     ```\n";
    let result = format(source, options).unwrap();
    assert_eq!(
        result,
        "> [^x]:\n>     ```js\n>     const a = 1;\n>     \n>     foo(1, 2, 3);\n>     ```\n"
    );
    assert_eq!(format(&result, options).unwrap(), result);

    let source = "[^x]:\n    ```js\n    const a=[1,2,3]\n    \n    foo(a)\n    ```\n";
    let result = format(source, options).unwrap();
    assert!(result.contains("const a = [1, 2, 3];\n    \n    foo(a);"));
    assert_eq!(format(&result, options).unwrap(), result);

    let source = "> [^x]: first\n>\n>     ```js\n>     const a=1\n>     ```\n";
    let result = format(source, options).unwrap();
    assert_eq!(
        result,
        "> [^x]: first\n>\n>     ```js\n>     const a = 1;\n>     ```\n"
    );
    assert_eq!(format(&result, options).unwrap(), result);

    let source =
        "> [^x]:\n>     ```js\n>     function f(){const a=1;\n>\n>     const b=2;}\n>     ```\n";
    let result = format(source, options).unwrap();
    assert!(result.contains("const a = 1;\n>\n>       const b = 2;"));
    assert_eq!(format(&result, options).unwrap(), result);

    let source = "[^x]:\n    ```js\n    const t=`a\n\n    b\n    \n    c`;\n    ```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "[^x]:\n    ```yaml\n    x: 1\n    \n    msg: |-\n      hi\n    # next\n    ```\n";
    assert_eq!(format(source, options).unwrap(), source);

    let source = "> [^x]:\n>     ```yaml\n>     msg: |-\n>       hi\n>     # next\n>     ```\n";
    let result = format(source, options).unwrap();
    assert!(result.contains("hi\n>\n>     # next"));
    assert_eq!(format(&result, options).unwrap(), result);

    let source = "> [^x]:\n>     ```yaml\n>     message: |+\n>       value\n>     \n>     ```\n";
    let result = format(source, options).unwrap();
    assert!(result.contains("value\n>     \n>     ```"));
    assert_eq!(format(&result, options).unwrap(), result);

    let unknown = "```example extra\n  x    =1\n```\n";
    assert_eq!(format(unknown, options).unwrap(), unknown);

    let capitalized = "```Javascript\nvar a = 1\n```\n";
    assert_eq!(format(capitalized, options).unwrap(), capitalized);

    let typescript = "```TypeScript\nlet a:number=1\n```\n";
    assert_eq!(format(typescript, options).unwrap(), typescript);

    let md = "```MD\n*  a\n```\n";
    assert_eq!(format(md, options).unwrap(), md);

    let lowercase = "```js\nvar a = 1\n```\n";
    assert_eq!(
        format(lowercase, options).unwrap(),
        "```js\nvar a = 1;\n```\n"
    );

    let incomplete = "```ts\nconst =\n```\n";
    assert_eq!(format(incomplete, options).unwrap(), incomplete);

    let nested = "~~~~md\n```ts\nconst x=1\n```\n~~~~\n";
    assert_eq!(
        format(nested, options).unwrap(),
        "````md\n```ts\nconst x = 1;\n```\n````\n"
    );

    let mut wrapped = options;
    wrapped.syntax.prose_wrap = ProseWrap::Always;
    let source = "~~~md\n``a`b`` ``c`d``\n~~~\n";
    let result = format(source, wrapped).unwrap();
    assert_eq!(result, "```md\n``a`b`` ``c`d``\n```\n");
    assert_eq!(format(&result, wrapped).unwrap(), result);

    let mut narrow = options;
    narrow.layout.line_width = 1;
    let source = "> ```js\n> const a=1\n>\n> const t=`one\n>\n> two`\n> ```\n";
    let result = format(source, narrow).unwrap();
    assert_eq!(
        result,
        "> ```js\n> const a = 1;\n>\n> const t = `one\n> \n> two`;\n> ```\n"
    );
    assert_eq!(format(&result, narrow).unwrap(), result);

    options.embedded.max_depth = 1;
    let error = format(nested, options).unwrap_err();
    assert_eq!(
        error.kind(),
        swc_next_formatter_host::EmbeddedErrorKind::DepthLimit { max_depth: 1 }
    );

    let stylesheet = "```css\n---\na:     1\n---\na{color:red}\n```\n";
    let error = format(stylesheet, options).unwrap_err();
    assert_eq!(
        error.kind(),
        swc_next_formatter_host::EmbeddedErrorKind::DepthLimit { max_depth: 1 }
    );

    let invalid = "```css\na{\n```\n";
    assert_eq!(format(invalid, options).unwrap(), invalid);

    options.embedded.max_depth = 2;
    let result = format(stylesheet, options).unwrap();
    assert_eq!(
        result,
        "```css\n---\na: 1\n---\n\na {\n  color: red;\n}\n```\n"
    );

    options.embedded.enabled = false;
    let unformatted = "```ts\nconst x:number=1\n```\n";
    assert_eq!(format(unformatted, options).unwrap(), unformatted);
}

#[test]
fn markdown_fence_syntax() {
    use swc_next_formatter::markdown::{FormatOptions, InlineMath, format};

    let mut markdown = FormatOptions::default();
    let mut mdx = mdx_options();
    for alerts in [false, true] {
        markdown.syntax.extensions_mut().alerts = alerts;
        mdx.syntax.extensions_mut().alerts = alerts;

        let source = "```mdx\n$a *b* c$\n```\n";
        assert_eq!(format(source, markdown).unwrap(), source);

        let output = format("```md\n$a *b* c$\n```\n", mdx).unwrap();
        assert_eq!(output, "```md\n$a _b_ c$\n```\n");
        assert_eq!(format(&output, mdx).unwrap(), output);
    }

    // Re-entering the configured dialect restores its extensions.
    markdown.syntax.extensions_mut().inline_math = InlineMath::SingleOrMore;
    let nested = "````mdx\n```md\n$a *b* c$\n```\n````\n";
    assert_eq!(format(nested, markdown).unwrap(), nested);
}

#[test]
fn markdown_quotes() {
    use swc_next_formatter::markdown::{FormatOptions, format};

    let double = FormatOptions::default();
    let mut single = double;
    single.syntax.single_quote = true;

    let source = "```js\nconst value = \"text\";\n```\n";
    assert_eq!(format(source, double).unwrap(), source);
    assert_eq!(
        format(source, single).unwrap(),
        "```js\nconst value = 'text';\n```\n"
    );

    let output = format("```tsx\nconst el = <A x=\"a\" y={\"b\"} />;\n```\n", single).unwrap();
    assert_eq!(output, "```tsx\nconst el = <A x=\"a\" y={'b'} />;\n```\n");

    let output = format("```hbs\n{{foo \"bar\"}}\n```\n", single).unwrap();
    assert_eq!(output, "```hbs\n{{foo 'bar'}}\n```\n");
}

#[test]
fn markdown_embedded_host() {
    use swc_next_formatter::{BuiltinFormatters, markdown};

    let options = markdown::FormatOptions::default();
    let formatters = BuiltinFormatters {
        js: SyntaxOptions {
            quote_style: QuoteStyle::Single,
            semicolons: Semicolons::AsNeeded,
            ..Default::default()
        },
        ..Default::default()
    };
    let input = "[link](url \"title\")\n\n```ts\nconst x=\"value\"\n```\n";
    let output = markdown::format_with_dispatcher(input, options, &formatters).unwrap();
    assert_eq!(
        output,
        "[link](url \"title\")\n\n```ts\nconst x = 'value'\n```\n"
    );

    let dispatcher = EcmaDispatcher {
        producer: EcmaDocumentProducer::default(),
        syntax: formatters.js,
    };
    let ast = swc_next_formatter::markdown::parse_document(input);
    let output = markdown::format_ast_with_dispatcher(&ast, options, &dispatcher).unwrap();
    assert_eq!(output, input);
}

#[test]
fn front_matter_guests() {
    use swc_next_formatter::{css, markdown, markup};

    struct Toml(&'static [&'static str]);

    impl EmbeddedDispatcher for Toml {
        fn dispatch_text<'a>(
            &self,
            context: FormatContext<'a, '_>,
            request: TextRequest<'a, '_>,
        ) -> DispatchResult<Doc<'a>> {
            assert_eq!(context.input_kind(), InputKind::Document);
            assert_eq!(request.language, "toml");
            assert_eq!(request.source, "count=1\n");
            let mut writer = Writer::new(context.allocator());
            for part in self.0 {
                writer.text(*part);
            }
            Ok(DispatchOutcome::Formatted(writer.finish()))
        }
    }

    let source = "+++\r\ncount=1\r\n+++";
    let guest = Toml(&["count = 1"]);
    let expected = "+++\ncount = 1\n+++\n";
    let css_options = css::FormatOptions::default();
    let stylesheet = css::format_with_dispatcher(source, css_options, &guest).unwrap();
    assert_eq!(stylesheet, expected);

    let html =
        markup::format_with_dispatcher(source, markup::FormatOptions::default(), &guest).unwrap();
    assert_eq!(html, expected);

    let markdown =
        markdown::format_with_dispatcher(source, markdown::FormatOptions::default(), &guest)
            .unwrap();
    assert_eq!(markdown, expected);

    let collision = Toml(&["+", "++"]);
    let output = css::format_with_dispatcher(source, css_options, &collision).unwrap();
    assert_eq!(output, "+++\ncount=1\n+++\n");

    let multiline = Toml(&["title = \"\"\"a\n+", "++\nb\"\"\""]);
    let output = css::format_with_dispatcher(source, css_options, &multiline).unwrap();
    assert_eq!(output, "+++\ncount=1\n+++\n");

    let quoted = Toml(&["title = '+++'"]);
    let output = css::format_with_dispatcher(source, css_options, &quoted).unwrap();
    assert_eq!(output, "+++\ncount=1\n+++\n");

    let other = Toml(&["title = '---...'"]);
    let output = css::format_with_dispatcher(source, css_options, &other).unwrap();
    assert_eq!(output, "+++\ntitle = '---...'\n+++\n");
}

#[test]
fn markdown_front_matter_dispatch() {
    use swc_next_formatter::markdown;
    use swc_next_formatter_markdown::{BlockKind, parse_document};

    struct Guest<'a>(&'a str);

    impl EmbeddedDispatcher for Guest<'_> {
        fn dispatch_text<'a>(
            &self,
            context: FormatContext<'a, '_>,
            request: TextRequest<'a, '_>,
        ) -> DispatchResult<Doc<'a>> {
            assert!(matches!(request.language, "yaml" | "toml"));
            let mut writer = Writer::new(context.allocator());
            let body = self
                .0
                .strip_suffix("\r\n")
                .or_else(|| self.0.strip_suffix(['\r', '\n']))
                .unwrap_or(self.0);
            writer.text_copied(body);
            Ok(DispatchOutcome::Formatted(writer.finish()))
        }
    }

    fn body_after_formatting(source: &str, guest: &str) -> String {
        let options = markdown::FormatOptions::default();
        let dispatcher = Guest(guest);
        let formatted = markdown::format_with_dispatcher(source, options, &dispatcher).unwrap();
        let parsed = parse_document(&formatted);
        let [block] = parsed.blocks.as_slice() else {
            panic!("expected one front matter block");
        };
        let BlockKind::FrontMatter(matter) = &block.kind else {
            panic!("expected front matter");
        };
        assert_eq!(
            markdown::format_with_dispatcher(&formatted, options, &dispatcher).unwrap(),
            formatted
        );
        block.logical_text(&formatted, matter.body)
    }

    let source = "---\nkey:  value\n---\n";
    let original = "key:  value\n";
    assert_eq!(body_after_formatting(source, "---\nkey: value\n"), original);

    assert_eq!(body_after_formatting(source, "key: value\n...\n"), original);

    assert_eq!(
        body_after_formatting(source, "--- \t\rkey: value"),
        original
    );

    let body = "key: |\n  ---\n  ...\n";
    assert_eq!(body_after_formatting(source, body), original);

    let body = "message: |+\r  value\r\r";
    assert_eq!(
        body_after_formatting(source, body),
        "message: |+\n  value\n\n"
    );

    let body = "message: |+\r\n  value\r\n\r\n";
    assert_eq!(
        body_after_formatting(source, body),
        "message: |+\n  value\n\n"
    );

    assert_eq!(body_after_formatting(source, "key: value"), "key: value\n");

    let source = "+++\nkey = 1\n+++\n";
    assert_eq!(body_after_formatting(source, "+++\nkey = 2\n"), "key = 1\n");
}
