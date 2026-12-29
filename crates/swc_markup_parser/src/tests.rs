use super::{
    BlockKind as B, Dialect, ErrorKind as Error, Event, EventKind, Namespace as N,
    ParseOptions as P, SyntaxKind as S, TokenKind as K, parse, parse_fragment, span_text,
};

#[derive(Default)]
struct Parsed<'a> {
    regions: Vec<(S, &'a str)>,
    tokens: Vec<(K, &'a str)>,
    errors: Vec<Error>,
}

fn inspect(source: &str, options: P, fragment: bool) -> Parsed<'_> {
    let mut result = Parsed::default();
    let mut stack = Vec::new();
    let mut cursor = 0;
    let sink = super::events(|Event { kind, span }| {
        assert_eq!(span.start, cursor);
        match kind {
            EventKind::Start(k) => stack.push((k, cursor)),
            EventKind::End(k) => {
                let (open, start) = stack.pop().unwrap();
                assert_eq!(open, k);
                result.regions.push((k, span_text(source, start..cursor)));
            }
            EventKind::Token(k) => {
                let text = span_text(source, span);
                assert!(!text.is_empty());
                result.tokens.push((k, text));
                cursor = span.end;
            }
            EventKind::Error(e) => result.errors.push(e),
        }
        assert_eq!(cursor, span.end);
    });
    if fragment {
        parse_fragment(source, options, sink);
    } else {
        parse(source, options, sink);
    }
    assert!(stack.is_empty());
    assert_eq!(cursor as usize, source.len());
    let root = if fragment { S::Fragment } else { S::Document };
    assert_eq!(result.regions.last(), Some(&(root, source)));
    result
}

fn document(source: &str, options: P) -> Parsed<'_> {
    let result = inspect(source, options, false);
    assert_eq!(result.errors, []);
    result
}

fn fragment(source: &str, options: P) -> Parsed<'_> {
    let result = inspect(source, options, true);
    assert_eq!(result.errors, []);
    result
}

fn errors(source: &str, options: P) -> Vec<Error> {
    inspect(source, options, false).errors
}

#[test]
fn early_termination() {
    let source = "<p title='a&amp;b'>text</p>";
    let mut last = None;
    let sink = super::events(|event| {
        last = Some(event.kind);
        if event.kind == EventKind::Token(K::Entity) {
            return Err(span_text(source, event.span));
        }
        Ok(())
    });
    let result = parse_fragment(source, P::VUE, sink);
    assert_eq!(result, Err("&amp;"));
    assert_eq!(last, Some(EventKind::Token(K::Entity)));
}

#[test]
fn dialects() {
    assert_eq!(Dialect::from_path("index.HTM"), Some(Dialect::Html));
    assert_eq!(
        Dialect::from_path("app.component.html"),
        Some(Dialect::Angular)
    );
    assert_eq!(Dialect::from_path("app.html"), Some(Dialect::Html));
    assert_eq!(Dialect::from_path("logo.svg"), Some(Dialect::Xml));
    assert_eq!(Dialect::from_path("app.xhtml"), Some(Dialect::Xml));
    assert_eq!(Dialect::from_path("formula.mml"), Some(Dialect::Xml));
    assert_eq!(Dialect::from_path("formula.mathml"), Some(Dialect::Xml));
    assert_eq!(Dialect::from_path("page.astro"), Some(Dialect::Astro));
    assert_eq!(Dialect::from_path("App.vue"), Some(Dialect::Vue));
    assert_eq!(Dialect::from_path("+page.svelte"), Some(Dialect::Svelte));
    assert_eq!(Dialect::from_path("app.svelte.ts"), None);
}

#[test]
fn html() {
    let p = document("\u{feff}<!doctype html>\r\n<!--你好-->", P::HTML);
    assert_eq!(p.tokens[0], (K::Bom, "\u{feff}"));
    assert!(p.tokens.contains(&(K::Comment, "<!--你好-->")));

    let p = document("<P title='a&amp;b'>€<br>!", P::HTML);
    assert!(p.tokens.contains(&(K::VoidTagEnd, ">")));
    assert!(p.tokens.contains(&(K::Entity, "&amp;")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<br>")));

    let p = document("<ul><li>one<li>two</ul>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<li>one")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<li>two")));

    let p = document("<table><tr><th>A<th>B<tr><td>C<td>D</table>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<tr><th>A<th>B")));

    let p = document("<a href=https://example.org/>{{ a + b }}</A>", P::HTML);
    assert!(
        p.tokens
            .contains(&(K::AttributeText, "https://example.org/"))
    );
    assert!(p.tokens.contains(&(K::Text, "{{ a + b }}")));

    let p = document("<SCRIPT>if (a < b) f('</scripted>')</script>", P::HTML);
    assert!(
        p.tokens
            .contains(&(K::RawText, "if (a < b) f('</scripted>')"))
    );

    let p = document("<script><!--<ScRiPt></SCRIPT>--></script><br>", P::HTML);
    assert!(p.tokens.contains(&(K::RawText, "<!--<ScRiPt></SCRIPT>-->")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<br>")));

    let p = document("<script><!--<script>--></script>", P::HTML);
    assert!(p.tokens.contains(&(K::RawText, "<!--<script>-->")));

    let p = document("<script><!--<scripted></script>", P::HTML);
    assert!(p.tokens.contains(&(K::RawText, "<!--<scripted>")));

    let p = document("<frameset><frame></frameset>", P::HTML);
    assert!(p.tokens.contains(&(K::VoidTagEnd, ">")));

    let p = document("<textarea><b>hi</b></textarea>", P::HTML);
    assert!(p.tokens.contains(&(K::Rcdata, "<b>hi</b>")));

    let p = document("<title>{title} &amp; news</title>", P::SVELTE);
    assert!(p.regions.contains(&(S::Interpolation, "{title}")));
    assert!(p.tokens.contains(&(K::Entity, "&amp;")));
}

#[test]
fn tag_omission() {
    for options in [P::VUE, P::ASTRO, P::SVELTE, P::ANGULAR] {
        let p = fragment("<head><BaseHead /></head>", options);
        assert!(
            p.regions
                .contains(&(S::Element(N::Html), "<head><BaseHead /></head>"))
        );
    }

    for options in [P::HTML, P::SVELTE, P::ANGULAR] {
        let p = fragment("<ul><li>a<li>b</ul>", options);
        assert!(p.regions.contains(&(S::Element(N::Html), "<li>a")));
        assert!(p.regions.contains(&(S::Element(N::Html), "<li>b")));
    }

    for options in [P::VUE, P::ASTRO] {
        let p = fragment("<p><div></div></p>", options);
        assert!(
            p.regions
                .contains(&(S::Element(N::Html), "<p><div></div></p>"))
        );
    }

    let p = document("<table><caption>Title</table>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<caption>Title")));

    let p = document("<table><CAPTION>Title<tbody><tr><td>x</table>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<CAPTION>Title")));

    let p = document("<table><tfoot><tbody></table>", P::SVELTE);
    assert!(p.regions.contains(&(S::Element(N::Html), "<tfoot>")));

    let p = document("<title>A</title></HEAD><p>B</body></html>", P::HTML);
    assert!(p.regions.contains(&(S::EndTag, "</HEAD>")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<p>B")));
    assert!(p.regions.contains(&(S::EndTag, "</body>")));
    assert!(p.regions.contains(&(S::EndTag, "</html>")));

    let p = document("<html><head></body></html>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<head>")));

    let p = document("<ruby><rb>A<rtc><rt>B<rt>C<rb>D</ruby>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<rb>A")));
    assert!(
        p.regions
            .contains(&(S::Element(N::Html), "<rtc><rt>B<rt>C"))
    );

    let p = document("<p>text<xmp>code</xmp>", P::HTML);
    assert!(p.regions.contains(&(S::Element(N::Html), "<p>text")));

    let p = inspect("</head>", P::HTML, true);
    assert_eq!(p.errors, [Error::UnexpectedEndTag]);

    assert!(errors("<div></body></div>", P::HTML).contains(&Error::UnexpectedEndTag));
    assert!(errors("</html>", P::XML).contains(&Error::UnexpectedEndTag));
}

#[test]
fn unquoted_attributes() {
    for options in [P::HTML, P::VUE, P::SVELTE] {
        let p = fragment("<a href=/>home</a>", options);
        assert!(p.tokens.contains(&(K::AttributeText, "/")));
        assert!(
            p.regions
                .contains(&(S::Element(N::Html), "<a href=/>home</a>"))
        );
    }

    for options in [P::HTML, P::VUE] {
        let p = fragment("<div id=a/></div>", options);
        assert!(p.tokens.contains(&(K::AttributeText, "a/")));
    }

    let p = fragment("<svg><circle r=50/></svg>", P::SVELTE);
    assert!(p.tokens.contains(&(K::AttributeText, "50")));
    assert!(p.tokens.contains(&(K::SelfClosingTagEnd, "/>")));

    let p = fragment("<Item size=pre{a + b}px/>", P::SVELTE);
    assert!(p.tokens.contains(&(K::AttributeText, "pre")));
    assert!(p.regions.contains(&(S::Interpolation, "{a + b}")));
    assert!(p.tokens.contains(&(K::AttributeText, "px")));
    assert!(p.tokens.contains(&(K::SelfClosingTagEnd, "/>")));

    let p = fragment("<Item size={n}/>", P::SVELTE);
    assert!(p.regions.contains(&(S::AttributeValue, "{n}")));
    assert!(p.tokens.contains(&(K::SelfClosingTagEnd, "/>")));

    let p = fragment("<input title={{name}}>", P::ANGULAR);
    assert!(p.regions.contains(&(S::Interpolation, "{{name}}")));

    let p = fragment("<Link href=/>home", P::ASTRO);
    assert!(p.tokens.contains(&(K::AttributeText, "/")));
    assert!(p.tokens.contains(&(K::SelfClosingTagEnd, ">")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<Link href=/>")));
    assert!(p.tokens.contains(&(K::Text, "home")));

    let p = fragment("<Link href=path/ />", P::ASTRO);
    assert!(p.tokens.contains(&(K::AttributeText, "path/")));
    assert!(p.tokens.contains(&(K::SelfClosingTagEnd, "/>")));

    assert!(errors("<x a=/>", P::XML).contains(&Error::MissingAttributeValue));
}

#[test]
fn namespaces() {
    let annotation = "<math><annotation-xml encoding='text/html'><img></annotation-xml></math>";
    for options in [P::HTML, P::VUE, P::ASTRO, P::SVELTE, P::ANGULAR] {
        let p = fragment("<svg><foreignObject><img></foreignObject></svg>", options);
        assert!(
            p.regions
                .contains(&(S::Element(N::Svg), "<foreignObject><img></foreignObject>"))
        );
        assert!(p.regions.contains(&(S::Element(N::Html), "<img>")));

        let p = fragment("<math><mtext><br></mtext><mi>x</mi></math>", options);
        assert!(p.regions.contains(&(S::Element(N::MathMl), "<mi>x</mi>")));
        assert!(p.regions.contains(&(S::Element(N::Html), "<br>")));

        let p = fragment(annotation, options);
        assert!(p.regions.contains(&(S::Element(N::Html), "<img>")));

        let p = fragment(
            "<math><annotation-xml><svg/><mi/></annotation-xml></math>",
            options,
        );
        assert!(p.regions.contains(&(S::Element(N::Svg), "<svg/>")));
        assert!(p.regions.contains(&(S::Element(N::MathMl), "<mi/>")));

        let p = fragment(
            "<math><mtext><mglyph/><malignmark/><br></mtext></math>",
            options,
        );
        assert!(p.regions.contains(&(S::Element(N::MathMl), "<mglyph/>")));
        assert!(
            p.regions
                .contains(&(S::Element(N::MathMl), "<malignmark/>"))
        );
        assert!(p.regions.contains(&(S::Element(N::Html), "<br>")));
    }

    let p = document("<svg><path/></svg>", P::XML);
    assert!(p.regions.contains(&(S::Element(N::Xml), "<path/>")));

    let p = document("<math><mtext><br/></mtext><mi>x</mi></math>", P::XML);
    assert!(p.regions.contains(&(S::Element(N::Xml), "<mi>x</mi>")));
    assert!(p.regions.contains(&(S::Element(N::Xml), "<br/>")));
}

#[test]
fn xml() {
    let p = document("<?xml version='1.0'?><x:doc/>", P::XML);
    assert!(
        p.tokens
            .contains(&(K::ProcessingInstruction, "<?xml version='1.0'?>"))
    );
    assert!(p.tokens.contains(&(K::TagName, "x:doc")));

    let p = document("<p xml:space='preserve'> a <![CDATA[<&>]]></p>", P::XML);
    assert!(p.tokens.contains(&(K::Text, " a ")));
    assert!(p.tokens.contains(&(K::Cdata, "<![CDATA[<&>]]>")));

    let p = document("<!DOCTYPE a [<!ENTITY gt '>'>]><a>&gt;</a>", P::XML);
    assert_eq!(p.tokens[0], (K::Doctype, "<!DOCTYPE a [<!ENTITY gt '>'>]>"));
    assert!(p.tokens.contains(&(K::Entity, "&gt;")));

    let p = document("<br>ok</br>", P::XML);
    assert!(p.regions.contains(&(S::Element(N::Xml), "<br>ok</br>")));

    let p = fragment("<a/>文<b/>", P::XML);
    assert!(p.tokens.contains(&(K::Text, "文")));
    assert!(p.regions.contains(&(S::Element(N::Xml), "<b/>")));

    assert!(errors("<Item></item>", P::XML).contains(&Error::UnexpectedEndTag));

    assert!(errors("<a x=1/>", P::XML).contains(&Error::UnquotedAttribute));

    assert!(errors("<a disabled/>", P::XML).contains(&Error::MissingAttributeValue));
}

#[test]
fn vue() {
    let p = fragment("<div>text</DIV>after", P::VUE);
    assert!(
        p.regions
            .contains(&(S::Element(N::Html), "<div>text</DIV>"))
    );
    assert!(p.tokens.contains(&(K::Text, "after")));

    let p = fragment("<textarea>hi</texTArea>after", P::VUE);
    assert!(p.tokens.contains(&(K::Rcdata, "hi")));
    assert!(p.tokens.contains(&(K::Text, "after")));

    let p = document("<template><div/></template><html><head/></html>", P::VUE);
    assert!(p.tokens.contains(&(K::RawText, "<head/>")));

    let p = fragment("<Input :[key]=\"v\" @click.stop='go'/>", P::VUE);
    assert!(p.regions.contains(&(S::Directive, ":[key]=\"v\"")));
    assert!(p.regions.contains(&(S::Directive, "@click.stop='go'")));

    let p = document("<template><Input>{{x}}</Input></template>", P::VUE);
    assert!(p.regions.contains(&(S::Interpolation, "{{x}}")));
    assert!(
        p.regions
            .contains(&(S::Element(N::Html), "<Input>{{x}}</Input>"))
    );

    let p = document("<HTML><Input>{{x}}</html>", P::VUE);
    assert!(p.regions.contains(&(S::Element(N::Html), "<Input>")));
    assert!(p.regions.contains(&(S::Interpolation, "{{x}}")));

    let p = document("<!doctype html><Input>{{x}}", P::VUE);
    assert!(p.regions.contains(&(S::Element(N::Html), "<Input>")));
    assert!(p.regions.contains(&(S::Interpolation, "{{x}}")));

    let p = document("<template><math><mi>{{x}}</mi></math></template>", P::VUE);
    assert!(
        p.regions
            .contains(&(S::Element(N::MathMl), "<mi>{{x}}</mi>"))
    );
    assert!(p.regions.contains(&(S::Interpolation, "{{x}}")));

    let p = document("<script setup lang='ts'>const a = b < c</script>", P::VUE);
    assert!(p.tokens.contains(&(K::RawText, "const a = b < c")));

    let p = document("<template lang='pug'>p {{ message }}</template>", P::VUE);
    assert!(p.tokens.contains(&(K::RawText, "p {{ message }}")));

    let p = document("<docs>use <Button> here</docs>", P::VUE);
    assert!(p.tokens.contains(&(K::RawText, "use <Button> here")));

    let p = fragment("<div v-pre><span>{{ a }}</span></div>{{ b }}", P::VUE);
    assert!(p.tokens.contains(&(K::Text, "{{ a }}")));
    assert!(p.regions.contains(&(S::Interpolation, "{{ b }}")));

    let p = fragment("<div :id='a' v-pre :name='b'/>", P::VUE);
    assert!(p.regions.contains(&(S::Attribute, ":id='a'")));
    assert!(p.regions.contains(&(S::Attribute, ":name='b'")));

    let p = fragment("<div :id='a' title='use v-pre here'/>", P::VUE);
    assert!(p.regions.contains(&(S::Directive, ":id='a'")));

    let p = fragment("<div @['click'].stop='run'/>", P::VUE);
    assert!(p.regions.contains(&(S::Directive, "@['click'].stop='run'")));
}

#[test]
fn astro() {
    let p = document("<head><slot /></head>", P::ASTRO);
    assert!(
        p.regions
            .contains(&(S::Element(N::Html), "<head><slot /></head>"))
    );

    let p = document("---\r\nconst msg = '---'\r\n---\r\n{msg}", P::ASTRO);
    assert!(
        p.regions
            .contains(&(S::FrontMatter, "---\r\nconst msg = '---'\r\n---"))
    );
    assert!(p.regions.contains(&(S::Interpolation, "{msg}")));

    let p = fragment("---\n<Card client:load {title} {...props} />", P::ASTRO);
    assert!(p.tokens.contains(&(K::Text, "---\n")));
    assert!(p.regions.contains(&(S::Directive, "client:load")));
    assert!(p.regions.contains(&(S::Attribute, "{...props}")));

    let p = document("{xs.map(x => <><li>{x}</li></>)}", P::ASTRO);
    assert!(p.regions.contains(&(S::Element(N::Html), "<li>{x}</li>")));
    assert!(p.regions.contains(&(S::Interpolation, "{x}")));
    assert!(
        p.regions
            .contains(&(S::Interpolation, "{xs.map(x => <><li>{x}</li></>)}"))
    );

    let p = document("<a href=`/${id}/` />", P::ASTRO);
    assert!(p.regions.contains(&(S::Interpolation, "${id}")));

    let p = document("{ok && (<A/> <b>{value}</b>)}", P::ASTRO);
    assert!(p.regions.contains(&(S::Element(N::Html), "<A/>")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<b>{value}</b>")));
    assert!(p.regions.contains(&(S::Interpolation, "{value}")));

    let p = document("{<Size/> / 2}", P::ASTRO);
    assert!(p.tokens.contains(&(K::Expression, " / 2")));

    let p = document("{x<limit ? <A/> : <B/>}", P::ASTRO);
    assert!(p.tokens.contains(&(K::Expression, "x<limit ? ")));

    let p = document("<pre is:raw>{name} <b></pre>", P::ASTRO);
    assert!(p.tokens.contains(&(K::RawText, "{name} <b>")));
}

#[test]
fn svelte() {
    let p = document(
        "<script generics='T extends { x: number }'></script>",
        P::SVELTE,
    );
    assert!(
        p.tokens
            .contains(&(K::AttributeText, "T extends { x: number }"))
    );

    let p = document("<style media='{theme}'></style>", P::SVELTE);
    assert!(p.tokens.contains(&(K::AttributeText, "{theme}")));

    let p = document(
        "<svelte:head><script src='{url}'></script></svelte:head>",
        P::SVELTE,
    );
    assert!(p.regions.contains(&(S::Interpolation, "{url}")));

    let p = document("{ #if ok}a{ :else}b{ /if }", P::SVELTE);
    assert!(
        p.regions
            .contains(&(S::Block(B::If), "{ #if ok}a{ :else}b{ /if }"))
    );
    assert!(p.regions.contains(&(S::BlockHeader, "{ :else}")));
    assert!(p.regions.contains(&(S::BlockEnd, "{ /if }")));
    assert!(p.tokens.contains(&(K::Whitespace, " ")));

    let p = document("{\n@html value}", P::SVELTE);
    assert!(p.regions.contains(&(S::SpecialTag, "{\n@html value}")));

    let p = document("{ value }", P::SVELTE);
    assert!(p.tokens.contains(&(K::Expression, " value ")));

    let p = document("<div id='a'class='b'></div>", P::SVELTE);
    assert!(p.regions.contains(&(S::Attribute, "class='b'")));

    let p = document("<div id='a'/* note */hidden></div>", P::SVELTE);
    assert!(p.tokens.contains(&(K::Comment, "/* note */")));
    assert!(p.regions.contains(&(S::Attribute, "hidden")));

    let p = document("<keygen><br>", P::SVELTE);
    assert!(p.regions.contains(&(S::Element(N::Html), "<keygen>")));
    assert!(p.tokens.contains(&(K::VoidTagEnd, ">")));

    let p = document("{#each xs as x (x.id)}{x}{:else}empty{/each}", P::SVELTE);
    assert!(p.regions.contains(&(S::BlockHeader, "{:else}")));
    assert!(p.regions.contains(&(S::BlockEnd, "{/each}")));
    assert!(p.regions.iter().any(|(k, _)| *k == S::Block(B::Each)));

    let p = document("{#await p}{:then x}{@html x}{:catch e}{/await}", P::SVELTE);
    assert!(p.regions.contains(&(S::SpecialTag, "{@html x}")));
    assert!(p.regions.contains(&(S::BlockHeader, "{:catch e}")));

    let p = document("{#snippet row(x)}{@render cell(x)}{/snippet}", P::SVELTE);
    assert!(p.regions.contains(&(S::SpecialTag, "{@render cell(x)}")));

    let p = document("<p class:active={ok}>Hi</p>", P::SVELTE);
    assert!(p.regions.contains(&(S::Directive, "class:active={ok}")));

    let p = document("<p title=\"Hello {user ?? \"world\"}\"></p>", P::SVELTE);
    assert!(
        p.regions
            .contains(&(S::Interpolation, "{user ?? \"world\"}"))
    );
}

#[test]
fn angular() {
    let p = document("<div [class.bg-red/50]='ok'></div>", P::ANGULAR);
    assert!(
        p.regions
            .contains(&(S::Directive, "[class.bg-red/50]='ok'"))
    );

    let p = document("<div [class.data-[size='lg']:p-8]='ok'></div>", P::ANGULAR);
    assert!(
        p.tokens
            .contains(&(K::AttributeName, "[class.data-[size='lg']:p-8]"))
    );

    let p = document("<input /* bind */ [(ngModel)]='name'>", P::ANGULAR);
    assert!(p.tokens.contains(&(K::Comment, "/* bind */")));
    assert!(p.regions.contains(&(S::Directive, "[(ngModel)]='name'")));

    let p = document("<input title='Hi {{ name | uppercase }}'>", P::ANGULAR);
    assert!(
        p.regions
            .contains(&(S::Interpolation, "{{ name | uppercase }}"))
    );

    let p = document("@for (x of xs; track x) { @if (x) {<b/>} }", P::ANGULAR);
    assert!(
        p.regions
            .contains(&(S::BlockHeader, "@for (x of xs; track x) {"))
    );
    assert!(p.regions.contains(&(S::Block(B::If), "@if (x) {<b/>}")));

    let p = document("@switch(x){@case(1) @case (2) {ok}}", P::ANGULAR);
    assert!(p.regions.contains(&(S::Block(B::Case), "@case (2) {ok}")));

    let p = document("@let message = data()?.name ?? 'a;b';", P::ANGULAR);
    assert!(
        p.tokens
            .contains(&(K::Expression, " message = data()?.name ?? 'a;b'"))
    );

    let p = document("{n, plural, other {<b>{{ n }}</b> items}}", P::ANGULAR);
    assert!(
        p.regions
            .contains(&(S::ExpansionCase, "other {<b>{{ n }}</b> items}"))
    );
    assert!(p.regions.contains(&(S::Interpolation, "{{ n }}")));
}

#[test]
fn expressions() {
    for options in [P::VUE, P::ANGULAR] {
        let p = fragment("{{ f({ text: '}}' }) }}", options);
        assert!(p.tokens.contains(&(K::Expression, " f({ text: '}}' }) ")));
    }

    for options in [P::ASTRO, P::SVELTE] {
        let p = document("{value! / 2}", options);
        assert!(p.tokens.contains(&(K::Expression, "value! / 2")));

        let p = document("{!/}/.test(name)}", options);
        assert!(p.tokens.contains(&(K::Expression, "!/}/.test(name)")));

        let p = document("{ok ? `value ${`${x}`}` : '}'}", options);
        assert!(
            p.tokens
                .contains(&(K::Expression, "ok ? `value ${`${x}`}` : '}'"))
        );

        let p = document("{/[}]/.test(s) && a / b < c /* } */}", options);
        assert!(
            p.tokens
                .contains(&(K::Expression, "/[}]/.test(s) && a / b < c /* } */"))
        );
    }
}

#[test]
fn recovery() {
    let p = document("<div p='{{ unfinished'><span></span></div>", P::ANGULAR);
    assert!(p.tokens.contains(&(K::AttributeText, "{{ unfinished")));
    assert!(p.regions.contains(&(S::Element(N::Html), "<span></span>")));

    let p = document("<input a='{{/* missing' b='{{/* ok */x}}'>", P::ANGULAR);
    assert!(p.tokens.contains(&(K::AttributeText, "{{/* missing")));
    assert!(p.tokens.contains(&(K::Expression, "/* ok */x")));

    let p = inspect("<p>{{/*</p><p>{{/*</p>{{x}}", P::VUE, true);
    assert_eq!(p.errors, [Error::UnterminatedExpression; 2]);
    assert!(p.tokens.contains(&(K::Expression, "x")));

    let p = inspect("<p>{{ //</p><p>{{x}}</p><p>{{</p>", P::VUE, true);
    assert_eq!(p.errors, [Error::UnterminatedExpression; 2]);
    assert!(p.tokens.contains(&(K::Expression, "x")));

    for options in [P::VUE, P::ANGULAR] {
        let p = inspect("<p><i>{{x</i></p>{{[[[[[[[{x:[]}]]]]]]]}}", options, true);
        assert_eq!(p.errors, [Error::UnterminatedExpression]);
        assert!(p.tokens.contains(&(K::Expression, "[[[[[[[{x:[]}]]]]]]]")));
    }

    let p = document("{{ value // note }}", P::ANGULAR);
    assert!(p.tokens.contains(&(K::Expression, " value // note ")));

    let p = inspect("<p>{{ // }}</p><p>{{ // }}</p>\u{2028}{{x}}", P::VUE, true);
    assert_eq!(p.errors, [Error::UnterminatedExpression; 2]);
    assert!(p.tokens.contains(&(K::Expression, "x")));

    let p = inspect("<p>{{[/*</p><b>{{/* ok */x}}</b>", P::VUE, true);
    assert_eq!(p.errors, [Error::UnterminatedExpression]);
    assert!(p.tokens.contains(&(K::Expression, "/* ok */x")));

    let p = inspect("<div [oops='a'><br></div>", P::ANGULAR, false);
    assert!(p.regions.contains(&(S::Element(N::Html), "<br>")));

    let p = inspect("<section><em>bad</section><p>ok</p>", P::HTML, false);
    assert_eq!(p.errors, [Error::UnclosedElement]);
    assert!(p.regions.contains(&(S::Element(N::Html), "<p>ok</p>")));

    assert!(errors("<!--", P::HTML).contains(&Error::UnterminatedComment));

    assert!(errors("<a x='", P::XML).contains(&Error::UnterminatedAttribute));

    assert!(errors("{#if ok}x", P::SVELTE).contains(&Error::UnclosedBlock));

    assert!(errors("@if (ok) {", P::ANGULAR).contains(&Error::UnclosedBlock));

    assert!(errors("---\nlet a = 1", P::ASTRO).contains(&Error::UnterminatedFrontMatter));

    assert!(errors("<template>{{", P::VUE).contains(&Error::UnterminatedExpression));

    let source = "<div>".repeat(300);
    assert!(errors(&source, P::HTML).contains(&Error::NestingLimit));
}
