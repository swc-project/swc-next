use super::{
    AtRuleKind, Dialect, ErrorKind, Event, EventKind, ParseOptions, Span, SyntaxKind as S,
    TokenKind as K, span_text,
};

#[derive(Default)]
struct Parsed<'a> {
    regions: Vec<(S, &'a str)>,
    tokens: Vec<(K, &'a str)>,
    errors: Vec<(ErrorKind, Span)>,
}

fn inspect(source: &str) -> Parsed<'_> {
    inspect_dialect(source, Dialect::Css)
}

fn inspect_dialect(source: &str, dialect: Dialect) -> Parsed<'_> {
    collect(source, ParseOptions { dialect })
}

fn postcss(source: &str) -> Parsed<'_> {
    collect(source, ParseOptions::POSTCSS)
}

fn collect(source: &str, options: ParseOptions) -> Parsed<'_> {
    collect_events(source, |sink| super::parse(source, options, sink))
}

fn collect_events(source: &str, parse: impl FnOnce(&mut dyn super::Sink)) -> Parsed<'_> {
    let mut result = Parsed::default();
    let mut stack = Vec::new();
    let mut cursor = 0;
    parse(&mut super::events(|Event { kind, span }| {
        assert_eq!(span.start, cursor);
        let text = span_text(source, span);
        match kind {
            EventKind::Start(kind) => {
                assert!(span.is_empty());
                stack.push((kind, cursor));
            }
            EventKind::End(kind) => {
                assert!(span.is_empty());
                let (open, start) = stack.pop().unwrap();
                assert_eq!(open, kind);
                result
                    .regions
                    .push((kind, span_text(source, start..cursor)));
            }
            EventKind::Token(kind) => {
                assert!(!text.is_empty());
                result.tokens.push((kind, text));
                cursor = span.end;
            }
            EventKind::Error(kind) => {
                assert_eq!(span.is_empty(), cursor as usize == source.len());
                result.errors.push((kind, span));
            }
        }
    }));
    assert!(stack.is_empty());
    assert_eq!(cursor as usize, source.len());
    result
}

fn valid(source: &str) -> Parsed<'_> {
    stylesheet(source, Dialect::Css)
}

fn stylesheet(source: &str, dialect: Dialect) -> Parsed<'_> {
    let parsed = inspect_dialect(source, dialect);
    assert!(parsed.errors.is_empty());
    parsed
}

#[test]
fn early_termination() {
    use std::ops::ControlFlow::{Break, Continue};

    let source = "width: calc(100% - 1px); height: 2px";
    let mut last = None;
    let sink = super::events(|event| {
        last = Some(event.kind);
        if event.kind == EventKind::Token(K::Dimension) {
            return Break(span_text(source, event.span));
        }
        Continue(())
    });
    let result = super::parse_style_block(source, ParseOptions::CSS, sink);
    assert_eq!(result, Break("1px"));
    assert_eq!(last, Some(EventKind::Token(K::Dimension)));
}

#[test]
fn style_block_contents() {
    let source = "--x:hover {} .b {}";
    let sheet = inspect(source);
    assert!(!sheet.errors.is_empty());

    let block = collect_events(source, |sink| {
        super::parse_style_block(source, ParseOptions::CSS, sink)
    });
    assert!(block.errors.is_empty());
    assert!(block.regions.contains(&(S::CustomProperty, source)));

    let source = "color:red;&:hover{}--x:1";
    let block = collect_events(source, |sink| {
        super::parse_style_block(source, ParseOptions::CSS, sink)
    });
    assert!(block.errors.is_empty());
    assert!(block.regions.contains(&(S::Declaration, "color:red;")));
    assert!(block.regions.contains(&(S::QualifiedRule, "&:hover{}")));
    assert!(block.regions.contains(&(S::CustomProperty, "--x:1")));
}

#[test]
fn scss() {
    let parsed = stylesheet("@#{$name} value; .next{}", Dialect::Scss);
    assert!(
        parsed
            .regions
            .contains(&(S::AtRule(AtRuleKind::Unknown), "@#{$name} value;"))
    );
    assert!(parsed.regions.contains(&(S::Selector, ".next")));

    let parsed = stylesheet("a{--#{$name}: // (\n );color:red}", Dialect::Scss);
    assert!(parsed.regions.contains(&(S::Value, " // (\n )")));
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));

    let parsed = stylesheet("a{--x: #{1 // }\n }; // tail\n}", Dialect::Scss);
    assert!(parsed.tokens.contains(&(K::LineComment, "// }")));
    assert!(parsed.tokens.contains(&(K::LineComment, "// tail")));

    let parsed = stylesheet("a{--x:{src:#{$base // }\n}//cdn};}", Dialect::Scss);
    assert!(parsed.tokens.contains(&(K::LineComment, "// }")));
    assert!(
        parsed
            .regions
            .contains(&(S::Declaration, "src:#{$base // }\n}//cdn"))
    );

    let parsed = stylesheet("a{--x:{color:#{$color}} other;}", Dialect::Scss);
    assert!(parsed.regions.contains(&(S::Braces, "{color:#{$color}}")));

    let parsed = stylesheet("a{--x: \"#{1 // }\n }\"}", Dialect::Scss);
    assert!(parsed.tokens.contains(&(K::String, "\"#{1 // }\n }\"")));

    let parsed = stylesheet("a{src:url($base+'x')}", Dialect::Scss);
    assert!(parsed.regions.contains(&(S::Function, "url($base+'x')")));
    assert!(parsed.tokens.contains(&(K::Variable, "$base")));

    let parsed = stylesheet("$图:(a:1,b:2);", Dialect::Scss);
    assert!(
        parsed
            .regions
            .contains(&(S::VariableDeclaration, "$图:(a:1,b:2);"))
    );
    assert!(parsed.tokens.contains(&(K::Variable, "$图")));

    let parsed = stylesheet("@mixin m($side){border-#{$side}:0}", Dialect::Scss);
    assert!(parsed.regions.contains(&(S::Prelude, " m($side)")));
    assert!(parsed.regions.contains(&(S::Interpolation, "#{$side}")));
    assert!(
        parsed
            .regions
            .contains(&(S::Declaration, "border-#{$side}:0"))
    );
    assert_eq!(
        parsed
            .regions
            .iter()
            .filter(|(k, _)| *k == S::AtRule(AtRuleKind::Scss))
            .count(),
        1
    );

    let parsed = stylesheet("a{font: 1em {weight:bold}a:hover{}}", Dialect::Scss);
    assert!(
        parsed
            .regions
            .contains(&(S::PropertyGroup, "font: 1em {weight:bold}"))
    );
    assert!(parsed.regions.contains(&(S::Selector, "a:hover")));

    let parsed = stylesheet("a{font:1em{weight:bold}}", Dialect::Scss);
    assert!(
        parsed
            .regions
            .contains(&(S::PropertyGroup, "font:1em{weight:bold}"))
    );

    let parsed = stylesheet("a{font:/*base*/italic{size:1em}}", Dialect::Scss);
    assert!(parsed.regions.contains(&(S::Value, "/*base*/italic")));

    let parsed = stylesheet("a{a:#{$state}::before{color:red}}", Dialect::Scss);
    assert!(
        parsed
            .regions
            .contains(&(S::Selector, "a:#{$state}::before"))
    );

    let parsed = stylesheet(".#{$a}#{$b}, // last\n{}", Dialect::Scss);
    assert!(parsed.regions.contains(&(S::Selector, ".#{$a}#{$b}")));
    assert!(!parsed.regions.contains(&(S::Selector, "")));

    let parsed = stylesheet(r##"a{content:"#{f("}")}"}"##, Dialect::Scss);
    assert!(parsed.tokens.contains(&(K::String, r##""#{f("}")}""##)));

    let parsed = stylesheet(
        r##"a{content:"#{url(//cdn/a)}";color:red}b{}"##,
        Dialect::Scss,
    );
    assert!(
        parsed
            .tokens
            .contains(&(K::String, r##""#{url(//cdn/a)}""##))
    );
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));
    assert!(parsed.regions.contains(&(S::Selector, "b")));
}

#[test]
fn less() {
    let parsed = stylesheet("a{src:url(~ 'font.woff')}", Dialect::Less);
    assert!(parsed.tokens.contains(&(K::Delim('~'), "~")));
    assert!(parsed.tokens.contains(&(K::String, "'font.woff'")));

    let parsed = stylesheet("a{src:url(~/font.woff)}", Dialect::Less);
    assert!(parsed.tokens.contains(&(K::Url, "url(~/font.woff)")));

    let parsed = stylesheet("each(@items,{.a{color:red}})\n.b{}", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::MixinCall, "each(@items,{.a{color:red}})"))
    );
    assert!(parsed.regions.contains(&(S::Selector, ".b")));

    let parsed = stylesheet("@map:{fg:red}a{color:@map[fg]}", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::VariableDeclaration, "@map:{fg:red}"))
    );
    assert!(parsed.regions.contains(&(S::Selector, "a")));
    assert!(parsed.regions.contains(&(S::Brackets, "[fg]")));

    let parsed = stylesheet("@rules:{color:red};a{@rules()}", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::VariableDeclaration, "@rules:{color:red};"))
    );
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));
    assert!(parsed.regions.contains(&(S::MixinCall, "@rules()")));

    let parsed = stylesheet("@media:{color:red};a{@media()}", Dialect::Less);
    assert!(parsed.regions.contains(&(S::MixinCall, "@media()")));

    let parsed = stylesheet("@cfg \n :1X;", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::VariableDeclaration, "@cfg \n :1X;"))
    );

    let parsed = stylesheet("@cfg /* key */ :1X;", Dialect::Less);
    assert!(parsed.regions.contains(&(S::Prelude, " /* key */ :1X")));

    let parsed = stylesheet("@cfg // note\n:{brandName:1X}", Dialect::Less);
    assert!(parsed.regions.contains(&(S::Braces, "{brandName:1X}")));

    let parsed = stylesheet("@cfg ( );", Dialect::Less);
    assert!(parsed.regions.contains(&(S::Prelude, " ( )")));

    let parsed = stylesheet("@page:{margin:0};a{@page()}", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::VariableDeclaration, "@page:{margin:0};"))
    );

    let parsed = stylesheet("@page:left{margin:0}", Dialect::Less);
    assert!(parsed.regions.contains(&(S::Prelude, ":left")));

    let parsed = stylesheet("@future (width > 0) {a{}}", Dialect::Less);
    assert!(parsed.regions.contains(&(S::Prelude, " (width > 0) ")));

    let parsed = stylesheet(".m(@x) when (@x > 0){@{name}+_:${prop}}", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::Selector, ".m(@x) when (@x > 0)"))
    );
    assert!(parsed.regions.contains(&(S::Interpolation, "@{name}")));
    assert!(parsed.regions.contains(&(S::Interpolation, "${prop}")));
    assert!(
        parsed
            .regions
            .contains(&(S::Declaration, "@{name}+_:${prop}"))
    );

    let parsed = stylesheet("a{.m(1;2);&:hover{color:@x}}", Dialect::Less);
    assert!(parsed.regions.contains(&(S::MixinCall, ".m(1;2);")));
    assert!(parsed.regions.contains(&(S::Selector, "&:hover")));

    let parsed = stylesheet(".m(@a;@b){}", Dialect::Less);
    assert!(parsed.regions.contains(&(S::Selector, ".m(@a;@b)")));

    let parsed = stylesheet(".@{name}[disabled]{}", Dialect::Less);
    assert!(
        parsed
            .regions
            .contains(&(S::Selector, ".@{name}[disabled]"))
    );

    let parsed = stylesheet(".m(fn('{'));", Dialect::Less);
    assert!(parsed.regions.contains(&(S::MixinCall, ".m(fn('{'));")));
}

#[test]
fn comments() {
    let parsed = valid("a{foo://x}");
    assert_eq!(
        parsed
            .tokens
            .iter()
            .filter(|t| t.0 == K::Delim('/'))
            .count(),
        2
    );

    for dialect in [Dialect::Scss, Dialect::Less] {
        let parsed = stylesheet("a{// 图 }\r\nsrc:url(//cdn/x)}", dialect);
        assert!(parsed.tokens.contains(&(K::LineComment, "// 图 }")));
        assert!(parsed.tokens.contains(&(K::Whitespace, "\r\n")));
        assert!(parsed.tokens.contains(&(K::Url, "url(//cdn/x)")));

        let parsed = stylesheet("@import url(//cdn/a.css);\nb{}", dialect);
        assert!(parsed.tokens.contains(&(K::Url, "url(//cdn/a.css)")));
        assert_eq!(qualified_rules(&parsed), ["b{}"]);

        let parsed = inspect_dialect("@import fn(//note);", dialect);
        assert!(parsed.tokens.contains(&(K::LineComment, "//note);")));
        assert_eq!(parsed.errors[0].0, ErrorKind::Expected(K::RParen));
    }
}

#[test]
fn tokens() {
    let parsed = valid("\u{feff}/*π*/\r\n.\\31 2😀{--颜色: #aBc}");
    assert!(parsed.tokens.starts_with(&[
        (K::Bom, "\u{feff}"),
        (K::Comment, "/*π*/"),
        (K::Whitespace, "\r\n")
    ]));
    assert!(parsed.tokens.contains(&(K::Ident, "\\31 2😀")));
    assert!(parsed.tokens.contains(&(K::Hash, "#aBc")));

    let parsed = valid("\u{feff}a{font-family:x\u{feff}y}");
    assert_eq!(parsed.tokens[0].0, K::Bom);
    assert!(parsed.tokens.contains(&(K::Ident, "x\u{feff}y")));

    for dialect in [Dialect::Css, Dialect::PostCss, Dialect::Scss, Dialect::Less] {
        let parsed = inspect_dialect("\u{feff}}", dialect);
        assert_eq!(parsed.errors, [(ErrorKind::Unexpected, (3..4).into())]);

        let parsed = stylesheet("---\n.card{}", dialect);
        assert_eq!(parsed.tokens[0], (K::Ident, "---"));
        assert!(parsed.regions.contains(&(S::Selector, "---\n.card")));
    }

    let parsed = valid(".col-2_图:hover{color:#09af}");
    assert!(parsed.tokens.contains(&(K::Ident, "col-2_图")));
    assert!(parsed.tokens.contains(&(K::Hash, "#09af")));

    let parsed = valid("a{inset:-.4e+2px +5% 0 .25rem}");
    assert!(parsed.tokens.contains(&(K::Dimension, "-.4e+2px")));
    assert!(parsed.tokens.contains(&(K::Percentage, "+5%")));
    assert!(parsed.tokens.contains(&(K::Number, "0")));

    let parsed = valid(r"a{background:u\72l(data:image/svg+xml;utf8,<svg>\))}");
    assert!(
        parsed
            .tokens
            .contains(&(K::Url, r"u\72l(data:image/svg+xml;utf8,<svg>\))"))
    );

    let parsed = valid("a{src:url( \"图\\\r\n片\" )}");
    assert!(parsed.tokens.contains(&(K::Function, "url(")));
    assert!(parsed.tokens.contains(&(K::String, "\"图\\\r\n片\"")));

    let parsed = valid(r"a{src:\55 RL(//cdn/图);width:url-size(1px)}");
    assert!(parsed.tokens.contains(&(K::Url, r"\55 RL(//cdn/图)")));
    assert!(parsed.tokens.contains(&(K::Function, "url-size(")));
}

#[test]
fn nesting() {
    let parsed = valid(r#".a{a:hover[href^="data:text/html;"]{color:red}}"#);
    assert!(
        parsed
            .regions
            .contains(&(S::Selector, r#"a:hover[href^="data:text/html;"]"#))
    );

    let parsed = valid(".a{a:hover,b:is(.x,.y){color:red}left:calc(2px + var(--n))}");
    assert!(parsed.regions.contains(&(S::Selector, "a:hover")));
    assert!(parsed.regions.contains(&(S::Selector, "b:is(.x,.y)")));
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));
    assert!(parsed.regions.contains(&(S::Function, "var(--n)")));

    let parsed = valid(r".a{\2d -x/**/: a{b;c} [d]  ;color:blue}");
    assert!(
        parsed
            .regions
            .contains(&(S::CustomProperty, r"\2d -x/**/: a{b;c} [d]  ;"))
    );
    assert!(parsed.regions.contains(&(S::Value, " a{b;c} [d]  ")));
    assert!(parsed.regions.contains(&(S::Declaration, "color:blue")));

    let parsed = valid(".a{@MEDIA (width>2px){@supports(display:grid){display:grid}}}");
    assert!(
        parsed
            .regions
            .iter()
            .any(|(k, _)| *k == S::AtRule(AtRuleKind::Media))
    );
    assert!(parsed.regions.contains(&(S::Prelude, "(display:grid)")));
    assert!(parsed.regions.contains(&(S::Declaration, "display:grid")));

    let parsed = valid("@scope{--tag:Red;a:hover{color:blue}display:grid}");
    assert!(parsed.regions.contains(&(S::CustomProperty, "--tag:Red;")));
    assert!(parsed.regions.contains(&(S::Selector, "a:hover")));
    assert!(parsed.regions.contains(&(S::Declaration, "display:grid")));

    for dialect in [Dialect::Css, Dialect::Scss, Dialect::Less] {
        let parsed = stylesheet("@future a(x;y){a:b;c:d}", dialect);
        assert!(parsed.regions.contains(&(S::Braces, "{a:b;c:d}")));
        assert!(!parsed.regions.iter().any(|(k, _)| *k == S::Declaration));

        let parsed = stylesheet("@future a(x;y){a:b;c:d}b{}", dialect);
        assert!(parsed.regions.contains(&(S::Braces, "{a:b;c:d}")));
        assert_eq!(qualified_rules(&parsed), ["b{}"]);

        let parsed = stylesheet("@future{.item{color:red}}", dialect);
        assert!(qualified_rules(&parsed).is_empty());
    }
}

fn qualified_rules<'a>(parsed: &Parsed<'a>) -> Vec<&'a str> {
    parsed
        .regions
        .iter()
        .filter_map(|&(kind, text)| (kind == S::QualifiedRule).then_some(text))
        .collect()
}

#[test]
fn custom_properties() {
    let parsed = valid("div { .a {} --x:hover {} .b {} }");
    assert!(parsed.regions.contains(&(S::Value, "hover {} .b {} ")));
    assert!(!qualified_rules(&parsed).contains(&".b {}"));

    let parsed = valid("div { .a {} --x:hover {}; .b {} }");
    assert!(parsed.regions.contains(&(S::Value, "hover {}")));
    assert!(qualified_rules(&parsed).contains(&".b {}"));

    let parsed = inspect(".a {} --x:hover {} .b {}");
    assert!(!parsed.errors.is_empty());
    assert!(parsed.regions.contains(&(S::InvalidRule, "--x:hover {}")));
    assert_eq!(qualified_rules(&parsed), [".a {}", ".b {}"]);

    let parsed = inspect("div { .a {} --x:hover { ] } .b {} }");
    assert!(!parsed.errors.is_empty());
    assert!(!qualified_rules(&parsed).contains(&".b {}"));
}

#[test]
fn stylesheet_extensions() {
    assert_eq!(ParseOptions::default(), ParseOptions::CSS);
    assert_eq!(Dialect::from_extension("css"), Some(Dialect::Css));
    assert_eq!(Dialect::from_extension("wxss"), Some(Dialect::Css));
    assert_eq!(Dialect::from_extension("pcss"), Some(Dialect::PostCss));
    assert_eq!(Dialect::from_extension("postcss"), Some(Dialect::PostCss));
    assert_eq!(Dialect::from_extension("scss"), Some(Dialect::Scss));
    assert_eq!(Dialect::from_extension("less"), Some(Dialect::Less));
    assert_eq!(Dialect::from_extension("sass"), None);

    let source = "@utility frame{display:flex;}";
    let parsed = postcss(source);
    assert!(parsed.errors.is_empty());
    assert!(parsed.regions.contains(&(S::Declaration, "display:flex;")));

    let parsed = valid(source);
    assert!(parsed.regions.contains(&(S::Braces, "{display:flex;}")));

    let parsed = postcss("a{margin-$(dir):1px;$(var)-size:2px;}");
    assert!(parsed.errors.is_empty());
    assert!(
        parsed
            .regions
            .contains(&(S::Declaration, "margin-$(dir):1px;"))
    );
    assert!(
        parsed
            .regions
            .contains(&(S::Declaration, "$(var)-size:2px;"))
    );

    let parsed = postcss("$empty /* note */:;");
    assert!(parsed.errors.is_empty());
    assert!(parsed.regions.contains(&(S::Value, "")));

    let parsed = inspect("a{color:;}");
    assert_eq!(parsed.errors[0].0, ErrorKind::ExpectedValue);

    let parsed = postcss("a{.x:hover{color:red} @apply dark:flex}");
    assert!(parsed.errors.is_empty());
    assert!(parsed.regions.contains(&(S::Selector, ".x:hover")));

    let parsed = inspect("width: 1px;");
    assert!(!parsed.errors.is_empty());

    let parsed = postcss("width: 1px;");
    assert!(parsed.errors.is_empty());
    assert!(parsed.regions.contains(&(S::Declaration, "width: 1px;")));

    let parsed = postcss("a:hover");
    assert!(!parsed.errors.is_empty());

    let parsed = postcss("a{--theme:{color:blue} .x{};top:0}");
    assert!(parsed.errors.is_empty());
    assert!(parsed.regions.contains(&(S::Value, "{color:blue} .x{}")));
    assert!(parsed.regions.contains(&(S::Declaration, "top:0")));

    let parsed = postcss(".a{} --x:hover{} .b{}");
    assert!(!parsed.errors.is_empty());
    assert_eq!(qualified_rules(&parsed), [".a{}", ".b{}"]);

    let parsed = postcss("a{src:url(var(--图)}b{}");
    assert!(!parsed.errors.is_empty());
    assert!(qualified_rules(&parsed).contains(&"b{}"));
}

#[test]
fn media_queries() {
    let parsed = valid(r"@m\65 dia screen{a{color:red}}");
    assert!(parsed.tokens.contains(&(K::AtKeyword, r"@m\65 dia")));
    assert!(parsed.regions.contains(&(
        S::AtRule(AtRuleKind::Media),
        r"@m\65 dia screen{a{color:red}}"
    )));
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));

    let parsed = valid(r"@\4d edia-extra{a{}}");
    assert!(parsed.regions.contains(&(S::Braces, "{a{}}")));

    let parsed = inspect("@media (");
    assert_eq!(
        parsed.errors[0],
        (ErrorKind::Expected(K::RParen), (8..8).into())
    );
    assert_eq!(parsed.tokens.last(), Some(&(K::LParen, "(")));

    let parsed = inspect("@media (width > 0 {a{top:0}}b{left:1px}");
    assert_eq!(
        parsed.errors,
        [(ErrorKind::Expected(K::RParen), (18..19).into())]
    );
    assert!(parsed.regions.contains(&(S::Prelude, " (width > 0 ")));
    assert_eq!(qualified_rules(&parsed), ["a{top:0}", "b{left:1px}"]);

    let parsed = valid("@supports (--x: {a:b} {c:d}) {a{top:0}}");
    assert!(
        parsed
            .regions
            .contains(&(S::Prelude, " (--x: {a:b} {c:d}) "))
    );
    assert_eq!(qualified_rules(&parsed), ["a{top:0}"]);

    let parsed = inspect("@supports (--a: {x:1}) and (height > 0 {a{}}b{}");
    assert_eq!(
        parsed.errors,
        [(ErrorKind::Expected(K::RParen), (39..40).into())]
    );
    assert_eq!(qualified_rules(&parsed), ["a{}", "b{}"]);

    let parsed = valid("@media print /* :( */ { .x { color: red; } }");
    assert!(parsed.tokens.contains(&(K::Comment, "/* :( */")));
    assert!(!parsed.tokens.iter().any(|(kind, _)| *kind == K::LParen));
}

#[test]
fn recovery() {
    let parsed = inspect("é{bad;top:0}");
    assert_eq!(parsed.errors[0].1, (6..7).into());
    assert!(parsed.regions.contains(&(S::Declaration, "top:0")));

    let parsed = inspect("a, /*x*/ {}");
    assert_eq!(
        parsed.errors,
        [(ErrorKind::ExpectedSelector, (9..10).into())]
    );
    assert!(parsed.regions.contains(&(S::Selector, " /*x*/ ")));

    let parsed = inspect("a{x: /*x*/ ;y:0}");
    assert_eq!(parsed.errors, [(ErrorKind::ExpectedValue, (11..12).into())]);
    assert!(parsed.regions.contains(&(S::Value, " /*x*/ ")));

    let parsed = inspect("a{color:rgb(1}b{width:0}");
    assert_eq!(parsed.errors[0].0, ErrorKind::Expected(K::RParen));
    assert!(parsed.regions.contains(&(S::QualifiedRule, "b{width:0}")));

    let parsed = inspect("a{content:'bad\n;left:0}");
    assert_eq!(
        parsed.errors[0],
        (ErrorKind::InvalidString, (10..14).into())
    );
    assert!(parsed.regions.contains(&(S::Declaration, "left:0")));

    let parsed = inspect("a{background:url(bad x);top:2px}");
    assert_eq!(parsed.errors[0].0, ErrorKind::InvalidUrl);
    assert!(parsed.regions.contains(&(S::Declaration, "top:2px")));

    let parsed = inspect("a{color:/*");
    assert_eq!(parsed.errors[0].0, ErrorKind::UnterminatedComment);
    assert_eq!(parsed.errors.last().unwrap().1, (10..10).into());
}

#[test]
fn editing() {
    fn edits(source: &str, dialect: Dialect) {
        for (i, c) in source.char_indices() {
            inspect_dialect(&source[..i], dialect);
            let mut edited = source.to_owned();
            edited.replace_range(i..i + c.len_utf8(), "");
            inspect_dialect(&edited, dialect);
        }
    }

    edits(
        "@media (width > 0px){.图:hover{--x: [a {b;c}];content:'😀';color:var(--x)}}",
        Dialect::Css,
    );
    edits("@mixin x($图:1){.#{$图}{font:{size:1em}}}", Dialect::Scss);
    edits("@rules:{.@{图}{.m(1;2)}};//😀\na{@rules()}", Dialect::Less);

    // Keep the semicolon inside the URL so these values exercise lookahead.
    let layers = "url(a;b),".repeat(64);
    let source = format!("a{{background:{layers}blue;mask:{layers}none;color:red}}");
    let parsed = valid(&source);
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));

    let parsed = inspect_dialect("$x:;a{color:red}", Dialect::Scss);
    assert_eq!(parsed.errors[0], (ErrorKind::ExpectedValue, (3..4).into()));
    assert!(parsed.regions.contains(&(S::Declaration, "color:red")));

    let parsed = inspect_dialect("a{.m(1}b{top:0}", Dialect::Less);
    assert_eq!(parsed.errors[0].0, ErrorKind::Expected(K::RParen));
    assert!(parsed.regions.contains(&(S::Declaration, "top:0")));

    let source = format!("a{{src:{}x{}}}", "url(#{".repeat(256), "})".repeat(256));
    let parsed = inspect_dialect(&source, Dialect::Scss);
    assert_eq!(parsed.errors[0].0, ErrorKind::InvalidUrl);

    let source = format!(
        "a{{left:{}0{}}}b{{top:0}}",
        "calc(".repeat(4096),
        ")".repeat(4096)
    );
    let parsed = inspect(&source);
    assert_eq!(parsed.errors[0].0, ErrorKind::NestingLimit);
    assert!(parsed.regions.contains(&(S::Declaration, "top:0")));
}
