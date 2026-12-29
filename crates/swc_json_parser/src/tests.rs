use super::{Error, ErrorKind, Event, EventKind, ParseOptions, Sink, Span, parse, span_text};

fn validate(source: &str, options: ParseOptions) -> Result<(), ErrorKind> {
    parse(
        source,
        options,
        super::events(|event| match event.kind {
            EventKind::Error(kind) => Err(kind),
            _ => Ok(()),
        }),
    )
}

#[derive(Default)]
struct Recording {
    tokens: Vec<Event>,
    escapes: Vec<(Span, bool)>,
    errors: Vec<Error>,
}

impl Sink for Recording {
    fn event(&mut self, event: Event) {
        if let EventKind::Error(kind) = event.kind {
            self.errors.push(Error {
                kind,
                span: event.span,
            });
        } else {
            self.tokens.push(event);
        }
    }

    fn escape(&mut self, span: Span, valid: bool) {
        self.escapes.push((span, valid));
    }
}

fn record(source: &str, options: ParseOptions) -> Recording {
    let mut recording = Recording::default();
    parse(source, options, &mut recording);
    recording
}

impl Recording {
    fn text<'a>(&self, source: &'a str) -> Vec<(EventKind, &'a str)> {
        self.tokens
            .iter()
            .map(|e| (e.kind, span_text(source, e.span)))
            .collect()
    }

    fn escapes<'a>(&self, source: &'a str) -> Vec<(&'a str, bool)> {
        self.escapes
            .iter()
            .map(|&(span, valid)| (span_text(source, span), valid))
            .collect()
    }
}

#[test]
fn early_termination() {
    use std::ops::ControlFlow::{self, Break, Continue};

    struct FirstEscape(Vec<EventKind>);

    impl Sink<ControlFlow<Span>> for FirstEscape {
        fn event(&mut self, event: Event) -> ControlFlow<Span> {
            self.0.push(event.kind);
            Continue(())
        }

        fn escape(&mut self, span: Span, _: bool) -> ControlFlow<Span> {
            Break(span)
        }
    }

    let mut sink = FirstEscape(Vec::new());
    let result = parse(r#"["a\nb"]"#, ParseOptions::JSON, &mut sink);
    assert_eq!(result, Break((3..5).into()));
    assert_eq!(sink.0, [EventKind::ArrayStart]);

    let mut sink = FirstEscape(Vec::new());
    let result = parse(r#"["\q"]"#, ParseOptions::JSON, &mut sink);
    assert_eq!(result, Break((2..4).into()));
    assert_eq!(
        sink.0,
        [
            EventKind::ArrayStart,
            EventKind::Error(ErrorKind::InvalidEscape)
        ]
    );

    let source = "[1,";
    let stop = super::events(|event| match event.kind {
        EventKind::Comma => Err(event.span),
        _ => Ok(()),
    });
    let result = parse(source, ParseOptions::JSON, stop);
    assert_eq!(result, Err((2..3).into()));

    let mut seen = Vec::new();
    let stop = super::events(|event| {
        if let EventKind::Error(kind) = event.kind {
            return Err(kind);
        }
        seen.push(event.kind);
        Ok(())
    });
    let result = parse("[1,,2]", ParseOptions::JSON, stop);
    assert_eq!(result, Err(ErrorKind::ExpectedValue));
    assert_eq!(
        seen,
        [EventKind::ArrayStart, EventKind::Integer, EventKind::Comma]
    );
}

#[test]
fn events() {
    use EventKind::*;

    let source = "\u{feff}{\"名\": [true,-0.50E+2],\"名\":\"😀\"}";
    let result = record(source, ParseOptions::JSON);
    assert!(result.errors.is_empty());
    assert_eq!(result.tokens[0].span, (3..4).into());
    assert_eq!(
        result.text(source),
        [
            (ObjectStart, "{"),
            (Key, "\"名\""),
            (Colon, ":"),
            (ArrayStart, "["),
            (True, "true"),
            (Comma, ","),
            (Number, "-0.50E+2"),
            (ArrayEnd, "]"),
            (Comma, ","),
            (Key, "\"名\""),
            (Colon, ":"),
            (String, "\"😀\""),
            (ObjectEnd, "}"),
        ]
    );

    let source = "// a\r\n[null,/* values: price * units / count */false,]";
    let result = record(source, ParseOptions::JSONC);
    assert!(result.errors.is_empty());
    assert_eq!(
        result.text(source),
        [
            (LineComment, "// a"),
            (ArrayStart, "["),
            (Null, "null"),
            (Comma, ","),
            (BlockComment, "/* values: price * units / count */"),
            (False, "false"),
            (Comma, ","),
            (ArrayEnd, "]"),
        ]
    );

    let source = "[\n  [\n    true\n  ]\n]";
    let result = record(source, ParseOptions::JSON);
    assert!(result.errors.is_empty());
    assert_eq!(result.tokens[1].span, (4..5).into());
    assert_eq!(result.tokens[2].span, (10..14).into());

    let source = "[\n\t[\n\t\t[\n\t\t\ttrue\n\t\t]\n\t]\n]";
    let result = record(source, ParseOptions::JSON);
    assert!(result.errors.is_empty());
    assert_eq!(result.tokens[1].span, (3..4).into());
    assert_eq!(result.tokens[2].span, (7..8).into());
    assert_eq!(result.tokens[3].span, (12..16).into());

    let source = "[\r\n    \t   \n    \t  \r\n      true,\n\t\t\t\t\tfalse\n]";
    let result = record(source, ParseOptions::JSON);
    assert!(result.errors.is_empty());
    let tokens = result.text(source);
    assert_eq!(tokens[1], (True, "true"));
    assert_eq!(tokens[3], (False, "false"));

    let source = "[\r\n                // value\r\n      true]";
    let result = record(source, ParseOptions::JSONC);
    assert!(result.errors.is_empty());
    let tokens = result.text(source);
    assert_eq!(tokens[1], (LineComment, "// value"));
    assert_eq!(tokens[2], (True, "true"));
}

#[test]
fn extensions() {
    use ErrorKind::*;

    let comments = ParseOptions {
        allow_comments: true,
        ..ParseOptions::JSON
    };
    let trailing = ParseOptions {
        allow_trailing_commas: true,
        ..ParseOptions::JSON
    };

    let source = "[0, /* end */ ]";
    assert_eq!(validate(source, ParseOptions::JSONC), Ok(()));
    assert_eq!(validate(source, comments), Err(TrailingComma));
    assert_eq!(validate(source, trailing), Err(CommentNotAllowed));

    let source = "{\"x\":0,}";
    assert_eq!(validate(source, trailing), Ok(()));
    assert_eq!(validate(source, ParseOptions::JSON), Err(TrailingComma));

    assert_eq!(validate("true // ok", comments), Ok(()));
    assert_eq!(validate("/*", comments), Err(UnterminatedComment));
    assert_eq!(validate("// only", comments), Err(ExpectedValue));
    assert!(validate("[,]", trailing).is_err());
    assert!(validate("{,}", trailing).is_err());
}

#[test]
fn syntax() {
    for options in [ParseOptions::JSON, ParseOptions::JSONC] {
        assert_eq!(validate(" \t\r\n", options), Err(ErrorKind::ExpectedValue));
        assert!(validate("true false", options).is_err());
        assert!(validate("{x:0}", options).is_err());
        assert!(validate("{\"x\" 0}", options).is_err());
        assert!(validate("{\"x\":}", options).is_err());
        assert!(validate("[1 2]", options).is_err());
        assert!(validate("[1,,2]", options).is_err());
        assert!(validate("[}", options).is_err());
        assert!(validate("[{}", options).is_err());
        assert!(validate("null\u{a0}", options).is_err());
    }
}

#[test]
fn numbers() {
    use EventKind::*;

    let source = "[-0,18446744073709551616,1.0,1e3,-0.1234567890E+2]";
    for options in [ParseOptions::JSON, ParseOptions::JSONC] {
        let result = record(source, options);
        assert!(result.errors.is_empty());
        assert_eq!(
            result.text(source),
            [
                (ArrayStart, "["),
                (Integer, "-0"),
                (Comma, ","),
                (Integer, "18446744073709551616"),
                (Comma, ","),
                (Number, "1.0"),
                (Comma, ","),
                (Number, "1e3"),
                (Comma, ","),
                (Number, "-0.1234567890E+2"),
                (ArrayEnd, "]"),
            ]
        );
    }

    let options = ParseOptions::JSON;
    assert!(validate("12345678901234567890.123e-9999", options).is_ok());
    assert!(validate("+1", options).is_err());
    assert!(validate("-", options).is_err());
    assert!(validate("01", options).is_err());
    assert!(validate("-.1", options).is_err());
    assert!(validate("0.", options).is_err());
    assert!(validate("0e+", options).is_err());
    assert!(validate("NaN", options).is_err());

    let source = "[12345678:9]";
    let result = record(source, options);
    assert!(!result.errors.is_empty());
    assert_eq!(result.text(source)[1], (Integer, "12345678"));
    assert_eq!(result.text(source)[2], (Colon, ":"));
}

#[test]
fn strings() {
    let options = ParseOptions::JSON;
    let source = r#"{"\u0061":"long string with 😀 and \"quotes\""}"#;
    let result = record(source, options);
    assert!(result.errors.is_empty());
    assert_eq!(
        result.escapes(source),
        [("\\u0061", true), ("\\\"", true), ("\\\"", true)]
    );

    let source = r#""A long message can span several blocks of ordinary text before ending with a sequence of adjacent escapes\r\n\u0061""#;
    let result = record(source, options);
    assert!(result.errors.is_empty());
    assert_eq!(result.text(source), [(EventKind::String, source)]);
    assert_eq!(
        result.escapes(source),
        [("\\r", true), ("\\n", true), ("\\u0061", true)]
    );

    assert!(validate(r#""\"\\\/\b\f\n\r\t\uD83D\uDE00""#, options).is_ok());
    assert_eq!(
        validate(r#""\u12""#, options),
        Err(ErrorKind::InvalidEscape)
    );
    assert_eq!(
        validate(r#""\x20""#, options),
        Err(ErrorKind::InvalidEscape)
    );
    assert_eq!(
        validate("\"cut", options),
        Err(ErrorKind::UnterminatedString)
    );
    assert_eq!(
        validate("\"a\tb\"", options),
        Err(ErrorKind::ControlCharacter)
    );
}

#[test]
fn recovery() {
    use EventKind::*;

    let source = r#"[1:2,"x"]"#;
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].kind, ErrorKind::UnexpectedToken);
    assert_eq!(span_text(source, result.errors[0].span), ":");
    assert_eq!(result.text(source)[5], (String, "\"x\""));

    let source = "[1:]";
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].kind, ErrorKind::UnexpectedToken);

    let source = "[undefined, null]";
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(span_text(source, result.errors[0].span), "undefined");
    let tokens = result.text(source);
    assert_eq!(tokens[1], (Invalid, "undefined"));
    assert_eq!(tokens[3], (Null, "null"));

    let source = "[\n \t  \x0c, true, false, null]";
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].kind, ErrorKind::UnexpectedToken);
    let tokens = result.text(source);
    assert_eq!(tokens[1], (Invalid, "\x0c"));
    assert_eq!(tokens[3], (True, "true"));

    let source = r#"{"bad": , "ok": true}"#;
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(span_text(source, result.errors[0].span), ",");
    assert_eq!(
        &result.text(source)[4..],
        [
            (Key, "\"ok\""),
            (Colon, ":"),
            (True, "true"),
            (ObjectEnd, "}")
        ]
    );

    let source = "[\"broken\\😀\r\n, \"ok\"]";
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 2);
    assert_eq!(span_text(source, result.escapes[0].0), "\\😀");
    assert!(!result.escapes[0].1);
    assert_eq!(result.text(source)[3], (String, "\"ok\""));

    let source = r#""\u12\n""#;
    let result = record(source, ParseOptions::JSON);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(span_text(source, result.errors[0].span), "\\u12");
    assert_eq!(result.escapes(source), [("\\u12", false), ("\\n", true)]);

    let mut seen = Vec::new();
    let emit = super::events(|event| seen.push(event.kind));
    parse("[bad,2]", ParseOptions::JSON, emit);
    assert_eq!(
        seen,
        [
            ArrayStart,
            Error(ErrorKind::UnexpectedToken),
            Invalid,
            Comma,
            Integer,
            ArrayEnd
        ]
    );
}
