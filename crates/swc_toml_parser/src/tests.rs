use std::ops::ControlFlow::{self, Break, Continue};

use super::{
    ErrorKind as E, Event, EventKind, IntegerRadix, KeyRole as Role, KeyStyle as Style,
    ParseOptions, ScalarKind as V, Sink, Span, SyntaxKind as S, TokenKind as K, Version, events,
    parse, span_text,
};

const TOML_10: ParseOptions = ParseOptions {
    version: Version::V1_0,
};
const TOML_11: ParseOptions = ParseOptions {
    version: Version::V1_1,
};

#[derive(Default)]
struct Document<'a> {
    tokens: Vec<(K, &'a str)>,
    regions: Vec<(S, &'a str)>,
    errors: Vec<(E, Span)>,
    escapes: Vec<(&'a str, bool)>,
}

impl<'a> Document<'a> {
    fn keys(&self) -> Vec<(Role, Style, &'a str)> {
        self.tokens
            .iter()
            .filter_map(|&(kind, text)| match kind {
                K::Key { role, style } => Some((role, style, text)),
                _ => None,
            })
            .collect()
    }

    fn values(&self) -> Vec<(V, &'a str)> {
        self.tokens
            .iter()
            .filter_map(|&(kind, text)| match kind {
                K::Scalar(kind) => Some((kind, text)),
                _ => None,
            })
            .collect()
    }
}

struct Record<'a> {
    source: &'a str,
    doc: Document<'a>,
    cursor: u32,
    escape_end: Option<u32>,
    stack: Vec<(S, u32)>,
}

impl Sink for Record<'_> {
    fn event(&mut self, event: Event) {
        let span = event.span;
        let text = span_text(self.source, span);
        if let EventKind::Error(error) = event.kind {
            self.doc.errors.push((error, span));
            return;
        }
        assert_eq!(span.start, self.cursor);
        match event.kind {
            EventKind::Start(kind) => {
                assert!(span.is_empty());
                self.stack.push((kind, self.cursor));
            }
            EventKind::End(kind) => {
                assert!(span.is_empty());
                let (open, start) = self.stack.pop().unwrap();
                assert_eq!(kind, open);
                self.doc
                    .regions
                    .push((kind, span_text(self.source, start..span.end)));
            }
            EventKind::Token(kind) => {
                assert!(!text.is_empty());
                if let Some(end) = self.escape_end.take() {
                    assert!(end <= span.end);
                    assert!(matches!(
                        kind,
                        K::Key {
                            style: Style::Basic,
                            ..
                        } | K::Scalar(V::BasicString | V::MultilineBasicString)
                    ));
                }
                self.cursor = span.end;
                self.doc.tokens.push((kind, text));
            }
            EventKind::Error(_) => unreachable!(),
        }
    }

    fn escape(&mut self, span: Span, valid: bool) {
        assert!(span.start >= self.escape_end.unwrap_or(self.cursor));
        let text = span_text(self.source, span);
        assert!(text.starts_with('\\'));
        self.doc.escapes.push((text, valid));
        self.escape_end = Some(span.end);
    }
}

fn inspect(source: &str, options: ParseOptions) -> Document<'_> {
    let mut record = Record {
        source,
        doc: Document::default(),
        cursor: 0,
        escape_end: None,
        stack: Vec::new(),
    };
    parse(source, options, &mut record);
    assert_eq!(record.cursor as usize, source.len());
    assert!(record.stack.is_empty() && record.escape_end.is_none());
    assert_eq!(record.doc.regions.last(), Some(&(S::Document, source)));
    record.doc
}

fn valid(source: &str) -> Document<'_> {
    let doc = inspect(source, TOML_11);
    assert_eq!(doc.errors, []);
    doc
}

#[test]
fn source_roles() {
    let doc = valid("\u{feff}[[pkg.'名']]\t# tea\r\n");
    assert_eq!(doc.tokens[0], (K::Bom, "\u{feff}"));
    assert_eq!(doc.tokens[1], (K::HeaderOpen, "[["));
    assert_eq!(
        doc.keys(),
        [
            (Role::ArrayTable, Style::Bare, "pkg"),
            (Role::ArrayTable, Style::Literal, "'名'")
        ]
    );
    assert_eq!(
        &doc.tokens[5..],
        &[
            (K::HeaderClose, "]]"),
            (K::Whitespace, "\t"),
            (K::Comment, "# tea"),
            (K::Newline, "\r\n")
        ]
    );
    assert_eq!(doc.regions[0], (S::ArrayTableHeader, "[[pkg.'名']]"));

    let doc = valid("01.23 = { \"a.b\" = [[true]] } # end");
    assert_eq!(
        doc.keys(),
        [
            (Role::Property, Style::Bare, "01"),
            (Role::Property, Style::Bare, "23"),
            (Role::InlineProperty, Style::Basic, "\"a.b\"")
        ]
    );
    assert_eq!(doc.values(), [(V::Boolean, "true")]);
    assert_eq!(doc.regions[0], (S::Array, "[true]"));
    assert_eq!(doc.regions[1], (S::Array, "[[true]]"));
    assert_eq!(doc.regions[2], (S::KeyValue, "\"a.b\" = [[true]]"));
    assert_eq!(doc.regions[3], (S::InlineTable, "{ \"a.b\" = [[true]] }"));
    assert_eq!(
        doc.regions[4],
        (S::KeyValue, "01.23 = { \"a.b\" = [[true]] }")
    );

    let doc = valid("a=1\n\"a\"=2");
    assert_eq!(
        doc.keys(),
        [
            (Role::Property, Style::Bare, "a"),
            (Role::Property, Style::Basic, "\"a\"")
        ]
    );
}

#[test]
fn comments() {
    let doc = inspect("#\tconfig for 数据\x01\x7f\r\nx=1", TOML_11);
    assert_eq!(
        doc.errors,
        [
            (E::ControlCharacter, (19..20).into()),
            (E::ControlCharacter, (20..21).into()),
        ]
    );
    assert_eq!(doc.tokens[0], (K::Comment, "#\tconfig for 数据\x01\x7f"));
    assert_eq!(doc.tokens[1], (K::Newline, "\r\n"));
    assert_eq!(doc.keys(), [(Role::Property, Style::Bare, "x")]);
}

#[test]
fn scalars() {
    let doc = valid("n=[-1,0xF_F,0o12,0b10,+1.25e-2,-nan]");
    assert_eq!(
        doc.values(),
        [
            (V::Integer(IntegerRadix::Dec), "-1"),
            (V::Integer(IntegerRadix::Hex), "0xF_F"),
            (V::Integer(IntegerRadix::Oct), "0o12"),
            (V::Integer(IntegerRadix::Bin), "0b10"),
            (V::Float, "+1.25e-2"),
            (V::Float, "-nan"),
        ]
    );

    let doc = valid("when=[2026-02-30,07:30,1979-05-27 07:30Z,1979-05-27t07:30:00]");
    assert_eq!(
        doc.values(),
        [
            (V::LocalDate, "2026-02-30"),
            (V::LocalTime, "07:30"),
            (V::OffsetDateTime, "1979-05-27 07:30Z"),
            (V::LocalDateTime, "1979-05-27t07:30:00"),
        ]
    );

    let doc = inspect("a = 01.23", TOML_11);
    assert_eq!(doc.values(), [(V::Float, "01.23")]);
    assert_eq!(doc.errors, [(E::InvalidNumber, (4..9).into())]);
}

#[test]
fn strings() {
    let doc = valid("\"a\\t\" = [\"\\u00E9\",'\\e',\"\"\"#\\ \r\n  x\"\"\"\",'''a\n#b''']");
    assert_eq!(
        doc.escapes,
        [("\\t", true), ("\\u00E9", true), ("\\ \r\n", true)]
    );
    assert_eq!(
        doc.values(),
        [
            (V::BasicString, "\"\\u00E9\""),
            (V::LiteralString, "'\\e'"),
            (V::MultilineBasicString, "\"\"\"#\\ \r\n  x\"\"\"\""),
            (V::MultilineLiteralString, "'''a\n#b'''"),
        ]
    );

    let doc = inspect("k=\"\\uD800\\🦀\\xZ\"", TOML_11);
    assert_eq!(
        doc.escapes,
        [("\\uD800", false), ("\\🦀", false), ("\\x", false)]
    );
    assert_eq!(doc.values(), [(V::BasicString, "\"\\uD800\\🦀\\xZ\"")]);
    assert_eq!(doc.errors.len(), 3);

    let doc = valid("args=[\r\n  \"--message=hello\\tworld\",\r\n  'C:\\Program Files\\app',\r\n]");
    assert_eq!(doc.escapes, [("\\t", true)]);
    assert_eq!(
        doc.values(),
        [
            (V::BasicString, "\"--message=hello\\tworld\""),
            (V::LiteralString, "'C:\\Program Files\\app'"),
        ]
    );

    let doc = inspect("k=\"a long string with \x7f inside\"", TOML_11);
    assert_eq!(doc.errors, [(E::ControlCharacter, (22..23).into())]);
}

#[test]
fn versions() {
    let source = "v={\nx=\"\\e\\x41\",t=07:30,\n}";
    let current = valid(source);
    let old = inspect(source, TOML_10);
    assert_eq!(old.tokens, current.tokens);
    assert_eq!(old.regions, current.regions);
    assert_eq!(old.escapes, [("\\e", true), ("\\x41", true)]);
    assert_eq!(
        old.errors
            .iter()
            .map(|&(kind, span)| (kind, span_text(source, span)))
            .collect::<Vec<_>>(),
        [
            (E::MultilineInlineTable, "\n"),
            (E::UnsupportedEscape, "\\e"),
            (E::UnsupportedEscape, "\\x41"),
            (E::MissingSeconds, "07:30"),
            (E::MultilineInlineTable, "\n"),
            (E::TrailingComma, ","),
        ]
    );

    let doc = inspect("dep={features=[1,# nested\n2,]}", TOML_10);
    assert_eq!(doc.errors, []);
}

#[test]
fn recovery() {
    let doc = inspect("[pkg\nname='a'", TOML_11);
    assert_eq!(
        doc.keys(),
        [
            (Role::Table, Style::Bare, "pkg"),
            (Role::Property, Style::Bare, "name")
        ]
    );
    assert_eq!(doc.errors, [(E::ExpectedHeaderEnd, (4..4).into())]);

    let doc = inspect("name=\"abc\nok=true", TOML_11);
    assert_eq!(
        doc.values(),
        [(V::BasicString, "\"abc"), (V::Boolean, "true")]
    );
    assert_eq!(doc.errors, [(E::UnterminatedString, (9..9).into())]);

    let doc = inspect("x=[true false]", TOML_11);
    assert_eq!(doc.values(), [(V::Boolean, "true"), (V::Boolean, "false")]);
    assert_eq!(doc.errors, [(E::ExpectedComma, (8..8).into())]);

    let doc = inspect("x=[1,\n\"a.b\".next=true", TOML_11);
    assert_eq!(doc.errors, [(E::ExpectedArrayEnd, (5..5).into())]);
    assert_eq!(
        doc.keys().last(),
        Some(&(Role::Property, Style::Bare, "next"))
    );
    assert_eq!(doc.regions[0], (S::Array, "[1,"));

    let doc = inspect("x=[1,\r\n\"quoted\\\"key\".name = 'ok'", TOML_11);
    assert_eq!(doc.errors, [(E::ExpectedArrayEnd, (5..5).into())]);
    assert_eq!(doc.escapes, [("\\\"", true)]);
    assert_eq!(
        doc.keys()[1],
        (Role::Property, Style::Basic, "\"quoted\\\"key\"")
    );

    let doc = inspect("x=[{a=1]", TOML_11);
    assert_eq!(doc.errors, [(E::ExpectedInlineTableEnd, (7..7).into())]);
    assert_eq!(doc.tokens.last(), Some(&(K::RBracket, "]")));

    let doc = inspect("x=[1", TOML_11);
    assert_eq!(doc.errors, [(E::ExpectedArrayEnd, (4..4).into())]);
    assert_eq!(
        doc.tokens.last(),
        Some(&(K::Scalar(V::Integer(IntegerRadix::Dec)), "1"))
    );
    assert_eq!(doc.regions[0], (S::Array, "[1"));
}

fn prefixes(source: &str) {
    for (end, _) in source.char_indices() {
        inspect(&source[..end], TOML_11);
    }
}

#[test]
fn incomplete_input() {
    prefixes("[[\"a.b\".'🦀']]\r\nk=[{x=\"\\U0001F642\"},\n [true]]");
    prefixes("a = \"\"\"one\n[table]\nkey=2\n\"\"\"");
    prefixes("a = [1, }\n'q'.key = 07:30:00.1+02:00");
    prefixes("x={=,.[a?],k=\\,z=[,}}");
}

#[test]
fn early_termination() {
    #[derive(Default)]
    struct StopAtEscape {
        last: Option<EventKind>,
    }
    impl Sink<ControlFlow<Span>> for StopAtEscape {
        fn event(&mut self, event: Event) -> ControlFlow<Span> {
            self.last = Some(event.kind);
            Continue(())
        }

        fn escape(&mut self, span: Span, valid: bool) -> ControlFlow<Span> {
            assert!(!valid);
            Break(span)
        }
    }

    let mut sink = StopAtEscape::default();
    let result = parse("x=[\"\\q\"]", TOML_11, &mut sink);
    assert_eq!(result, Break((4..6).into()));
    assert_eq!(sink.last, Some(EventKind::Error(E::InvalidEscape)));

    let mut last = None;
    let result = parse(
        "x=[1 2]",
        TOML_11,
        events(|event| {
            last = Some(event.kind);
            match event.kind {
                EventKind::Error(kind) => Err(kind),
                _ => Ok(()),
            }
        }),
    );
    assert_eq!(result, Err(E::ExpectedComma));
    assert_eq!(last, Some(EventKind::Error(E::ExpectedComma)));
}
