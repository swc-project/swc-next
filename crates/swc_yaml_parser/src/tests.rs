use super::{
    BlockBody, BlockIndent, CollectionKind, CollectionStyle, Event, EventKind, Scalar, ScalarStyle,
    parse, span_text,
};
use CollectionKind::{Mapping, Sequence};
use CollectionStyle::{Block, Flow};
use ScalarStyle::{DoubleQuoted, Plain, SingleQuoted};

fn record(source: &str) -> Vec<Event> {
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut depth = 0usize;
    parse(
        source,
        super::events(|event| {
            assert!(event.span.start >= cursor);
            cursor = event.span.end;
            let text = span_text(source, event.span);
            match event.kind {
                EventKind::CollectionStart { .. } => depth += 1,
                EventKind::CollectionEnd => depth = depth.checked_sub(1).unwrap(),
                EventKind::Scalar(scalar) => {
                    assert_eq!(scalar.multiline, text.contains(['\r', '\n']));
                }
                _ => {}
            }
            out.push(event);
        }),
    );
    assert_eq!(depth, 0);
    out
}

fn events(source: &str) -> Vec<(EventKind, &str, bool)> {
    record(source)
        .into_iter()
        .map(|event| (event.kind, span_text(source, event.span), event.is_key))
        .collect()
}

fn scalar_roles<'a>(events: &[(EventKind, &'a str, bool)]) -> Vec<(&'a str, bool)> {
    events
        .iter()
        .filter_map(|&(kind, text, key)| {
            matches!(kind, EventKind::Scalar(_)).then_some((text, key))
        })
        .collect()
}

fn single_scalar(source: &str) -> Scalar {
    let [(EventKind::Scalar(scalar), text, false)] = events(source)[..] else {
        panic!("expected a single scalar");
    };
    assert_eq!(text, source);
    scalar
}

fn collection(kind: CollectionKind, style: CollectionStyle) -> EventKind {
    EventKind::CollectionStart { kind, style }
}

fn scalar(style: ScalarStyle) -> EventKind {
    EventKind::Scalar(Scalar {
        style,
        multiline: false,
        has_escapes: false,
    })
}

fn assert_stops_at_each_event(source: &str) {
    let events = record(source);
    for (index, event) in events.iter().enumerate() {
        let mut seen = Vec::new();
        let result = parse(
            source,
            super::events(|next| {
                seen.push(next);
                if seen.len() == index + 1 {
                    return Err(next.span);
                }
                Ok(())
            }),
        );
        assert_eq!(result, Err(event.span));
        assert_eq!(seen, &events[..=index]);
    }
}

#[test]
fn fallible_events() {
    assert_stops_at_each_event("a: [x, y]\nb: z");
    assert_stops_at_each_event("a: |\n  body\n---");
    assert_stops_at_each_event("a: 'unfinished");
}

#[test]
fn source_spans() {
    let source = "\u{feff}a: b\n";
    let result = record(source);
    assert_eq!(result[1].span, (3..4).into());
    assert_eq!(span_text(source, result[1].span), "a");

    let source = "# 茶\r\n'一\r\n 二'";
    let result = record(source);
    assert_eq!(result[0].span, (0..5).into());
    assert_eq!(result[1].span, (7..18).into());
    assert_eq!(
        span_text(source, result[0].span.end..result[1].span.start),
        "\r\n"
    );
    assert_eq!(span_text(source, result[1].span), "'一\r\n 二'");

    let source = "x: a\n\nnext: b\n";
    let result = record(source);
    assert_eq!(span_text(source, result[3].span), "a");
    assert_eq!(result.last().unwrap().span, (14..14).into());

    let result = events("x: a\r\n  b\n");
    assert_eq!(scalar_roles(&result), [("x", true), ("a\r\n  b", false)]);

    let result = events("[alpha\n , beta\n gamma]");
    assert_eq!(
        scalar_roles(&result),
        [("alpha", false), ("beta\n gamma", false)]
    );
}

#[test]
fn nested_collections() {
    use EventKind::*;

    let result = events("- 名称: ['tea', \"珈琲\"] # menu\r\n");
    assert_eq!(
        result,
        [
            (collection(Sequence, Block), "", false),
            (SequenceEntry, "-", false),
            (collection(Mapping, Block), "", false),
            (scalar(Plain), "名称", true),
            (MappingValue, ":", false),
            (collection(Sequence, Flow), "[", false),
            (scalar(SingleQuoted), "'tea'", false),
            (FlowEntry, ",", false),
            (scalar(DoubleQuoted), "\"珈琲\"", false),
            (CollectionEnd, "]", false),
            (Comment, "# menu", false),
            (CollectionEnd, "", false),
            (CollectionEnd, "", false),
        ]
    );

    let result = events("root: [{*a : [!tag x, &b y], tail: z}, 'pair':value, plain:word]\n");
    assert!(result.contains(&(Alias, "*a", true)));
    assert!(result.contains(&(Tag, "!tag", false)));
    assert!(result.contains(&(Anchor, "&b", false)));
    assert_eq!(
        scalar_roles(&result),
        [
            ("root", true),
            ("x", false),
            ("y", false),
            ("tail", true),
            ("z", false),
            ("'pair'", true),
            ("value", false),
            ("plain:word", false),
        ]
    );
}

#[test]
fn collection_keys() {
    let result = events("?\n  [a, b]\n: value\n");
    assert!(result.contains(&(collection(Sequence, Flow), "[", true)));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("b", false), ("value", false)]
    );

    let result = events("? # key\n  - a\n  - b\n: 1\n");
    assert!(result.contains(&(collection(Sequence, Block), "", true)));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("b", false), ("1", false)]
    );

    let result = events("?\n- a\n: value\nnext:\n- b\n");
    assert_eq!(result[2], (collection(Sequence, Block), "", true));
    assert_eq!(result[10], (collection(Sequence, Block), "", false));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("value", false), ("next", true), ("b", false)]
    );

    let result = events("{[a, b]: 1}");
    assert!(result.contains(&(collection(Sequence, Flow), "[", true)));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("b", false), ("1", false)]
    );

    let result = events("[? [a, b] : 1]");
    assert!(result.contains(&(EventKind::MappingKey, "?", false)));
    assert!(result.contains(&(collection(Sequence, Flow), "[", true)));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("b", false), ("1", false)]
    );

    let result = events("? - a\n  - b\n: 1\n");
    assert!(result.contains(&(collection(Sequence, Block), "", true)));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("b", false), ("1", false)]
    );

    let result = events("? ? - a\n");
    assert_eq!(
        &result[..6],
        &[
            (collection(Mapping, Block), "", false),
            (EventKind::MappingKey, "?", false),
            (collection(Mapping, Block), "", true),
            (EventKind::MappingKey, "?", false),
            (collection(Sequence, Block), "", true),
            (EventKind::SequenceEntry, "-", false),
        ]
    );
    assert_eq!(scalar_roles(&result), [("a", false)]);

    let result = events("[a, b] : value\n");
    assert!(result.contains(&(collection(Sequence, Flow), "[", true)));
    assert_eq!(
        scalar_roles(&result),
        [("a", false), ("b", false), ("value", false)]
    );

    let result = events("[rock 'n roll]: genre\n");
    assert!(result.contains(&(collection(Sequence, Flow), "[", true)));
    assert!(result.contains(&(EventKind::MappingValue, ":", false)));
    assert_eq!(
        scalar_roles(&result),
        [("rock 'n roll", false), ("genre", false)]
    );

    let result = events("&key [x, {y: ']'}] : value\n");
    assert_eq!(result[1], (EventKind::Anchor, "&key", false));
    assert_eq!(result[2], (collection(Sequence, Flow), "[", true));
    assert_eq!(result[result.len() - 2], (scalar(Plain), "value", false));

    let result = events("{*name : one}");
    assert!(result.contains(&(EventKind::Alias, "*name", true)));

    let result = events("{!!str : value}");
    assert_eq!(result[1], (EventKind::Tag, "!!str", true));

    let result = events("{&key !!str : value}");
    assert_eq!(result[1], (EventKind::Anchor, "&key", true));
    assert_eq!(result[2], (EventKind::Tag, "!!str", false));

    let result = events("{? !!str # key\n  : value}");
    assert!(result.contains(&(EventKind::Tag, "!!str", true)));
    assert!(result.contains(&(EventKind::Comment, "# key", false)));

    let result = events("{? !!str\n  name : value}");
    assert!(result.contains(&(EventKind::Tag, "!!str", false)));
    assert_eq!(scalar_roles(&result), [("name", true), ("value", false)]);

    let result = events("[!!str , !!str : value]");
    assert_eq!(result[1], (EventKind::Tag, "!!str", false));
    assert_eq!(result[3], (EventKind::Tag, "!!str", true));

    let result = events("{name: !!str }");
    assert!(result.contains(&(EventKind::Tag, "!!str", false)));
}

#[test]
fn flow_entries() {
    let result = events("[? multi\n key : value, true\n story, {field\n %: 1\n}, last\n# note\n]");
    assert_eq!(
        scalar_roles(&result),
        [
            ("multi\n key", true),
            ("value", false),
            ("true\n story", false),
            ("field\n %", true),
            ("1", false),
            ("last", false),
        ]
    );

    let result = events("[\"first\n  second\\n\n  third\":value]");
    assert!(result.contains(&(
        EventKind::Scalar(Scalar {
            style: DoubleQuoted,
            multiline: true,
            has_escapes: true,
        }),
        "\"first\n  second\\n\n  third\"",
        true,
    )));
    assert!(result.contains(&(scalar(Plain), "value", false)));

    let result = events("['key' # gap\r\n :value, [a] # gap\n :other, 'x', :plain, plain:word]");
    let tokens = result
        .into_iter()
        .filter_map(|(kind, text, _)| {
            matches!(kind, EventKind::Scalar(_) | EventKind::MappingValue).then_some(text)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        [
            "'key'",
            ":",
            "value",
            "a",
            ":",
            "other",
            "'x'",
            ":plain",
            "plain:word"
        ]
    );
}

#[test]
fn block_sequences() {
    let result = events("- alpha\n  - beta\n- key: gamma\n    - delta\n");
    assert_eq!(
        scalar_roles(&result),
        [
            ("alpha\n  - beta", false),
            ("key", true),
            ("gamma\n    - delta", false)
        ]
    );

    let result = events("? - first\n   - second\n: - outer\n   - inner\n");
    assert_eq!(
        scalar_roles(&result),
        [("first\n   - second", false), ("outer\n   - inner", false)]
    );
}

#[test]
fn block_scalars() {
    let result = events("outer:\n  nested:\n     !tag\n# note\n    >1\n   body\n  sibling: ok\n");
    assert!(result.contains(&(EventKind::Tag, "!tag", false)));
    assert!(result.contains(&(EventKind::BlockHeader, ">1", false)));
    assert!(result.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 3,
            indent_kind: BlockIndent::Explicit,
        }),
        "   body\n",
        false
    )));
    assert!(result.contains(&(scalar(Plain), "sibling", true)));

    let result = events("a: |\r  one\r\n  二\nb: 42\r");
    assert!(result.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 2,
            indent_kind: BlockIndent::Detected,
        }),
        "  one\r\n  二\n",
        false
    )));
    assert!(result.contains(&(scalar(Plain), "b", true)));
    assert!(result.contains(&(scalar(Plain), "42", false)));

    let result = events("body: |\n                \tfirst\n                二\nend: value\n");
    assert!(result.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 16,
            indent_kind: BlockIndent::Detected,
        }),
        "                \tfirst\n                二\n",
        false
    )));
    assert!(result.contains(&(scalar(Plain), "end", true)));

    let result = events("- >\n \t\n  detected\n x\n- next\n");
    assert!(result.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 1,
            indent_kind: BlockIndent::Detected,
        }),
        " \t\n  detected\n x\n",
        false
    )));
    assert_eq!(scalar_roles(&result), [("next", false)]);

    let result = events("- |+\n   \n \n");
    assert!(result.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 3,
            indent_kind: BlockIndent::Empty,
        }),
        "   \n \n",
        false
    )));
}

#[test]
fn documents() {
    use EventKind::{Comment, Directive, DocumentEnd, DocumentStart};

    let result = record("\u{feff}---\na\n");
    assert_eq!(result[0].kind, DocumentStart);
    assert_eq!(result[0].span, (3..6).into());

    let result = events("%YAML 1.2 # version\n---\nx\n...\n");
    assert_eq!(
        result,
        [
            (Directive, "%YAML 1.2", false),
            (Comment, "# version", false),
            (DocumentStart, "---", false),
            (scalar(Plain), "x", false),
            (DocumentEnd, "...", false),
        ]
    );

    let result = events("\u{feff}%TAG !e!\t!example/\n---\n");
    assert_eq!(result[0], (Directive, "%TAG !e!\t!example/", false));

    let result = events("\t%YAML 1.1\n---\nflag: on");
    assert_eq!(result[0], (scalar(Plain), "%YAML 1.1", false));
    assert_eq!(result[1], (DocumentStart, "---", false));

    let result = events("\t %TAG !e! !example/\n");
    assert_eq!(result, [(scalar(Plain), "%TAG !e! !example/", false)]);

    let result = events("---text\n...more\n---\n  ...\n...\n");
    assert_eq!(
        result,
        [
            (
                EventKind::Scalar(Scalar {
                    style: Plain,
                    multiline: true,
                    has_escapes: false,
                }),
                "---text\n...more",
                false,
            ),
            (DocumentStart, "---", false),
            (scalar(Plain), "...", false),
            (DocumentEnd, "...", false),
        ]
    );
}

#[test]
fn recovery() {
    use EventKind::{CollectionEnd, DocumentEnd, DocumentStart};

    let result = events("a: [\"unfinished\n---\n- x\n...\n");
    assert_eq!(
        result[4..8],
        [
            (
                EventKind::Scalar(Scalar {
                    style: DoubleQuoted,
                    multiline: true,
                    has_escapes: false,
                }),
                "\"unfinished\n",
                false
            ),
            (CollectionEnd, "", false),
            (CollectionEnd, "", false),
            (DocumentStart, "---", false),
        ]
    );
    assert_eq!(result.last(), Some(&(DocumentEnd, "...", false)));

    let result = events("[{key: value]");
    assert_eq!(
        result[result.len() - 2..],
        [(CollectionEnd, "]", false), (CollectionEnd, "", false)]
    );

    let result = events("name: \"unfinished\\");
    assert!(result.contains(&(
        EventKind::Scalar(Scalar {
            style: DoubleQuoted,
            multiline: false,
            has_escapes: true,
        }),
        "\"unfinished\\",
        false
    )));
}

#[test]
fn plain_scalars() {
    let result = events("key:\n    first\n  second\nnext: value\n");
    assert_eq!(
        scalar_roles(&result),
        [
            ("key", true),
            ("first\n  second", false),
            ("next", true),
            ("value", false)
        ]
    );

    let result = events("key: abc\n  ? question\n");
    assert_eq!(
        scalar_roles(&result),
        [("key", true), ("abc\n  ? question", false)]
    );

    let result = events("abcdefg: abcdefg:word # note\n");
    assert!(result.contains(&(scalar(Plain), "abcdefg", true)));
    assert!(result.contains(&(scalar(Plain), "abcdefg:word", false)));
    assert!(result.contains(&(EventKind::Comment, "# note", false)));

    let result = events("[https://example.org/a#b] # tail\r\n");
    assert!(result.contains(&(scalar(Plain), "https://example.org/a#b", false)));
    assert!(result.contains(&(EventKind::Comment, "# tail", false)));

    assert!(!single_scalar("no\\escape").has_escapes);
}

#[test]
fn quoted_scalars() {
    assert!(!single_scalar("'a\\b'").has_escapes);
    assert!(single_scalar("'1234567''ok'").has_escapes);
    assert!(single_scalar("'a\r\n b''c'").has_escapes);
    assert!(single_scalar("'a\rb'").multiline);

    assert!(!single_scalar("\"abc\"").has_escapes);
    assert!(single_scalar("\"123456789abcdef\\\"ok\"").has_escapes);
    assert!(single_scalar("\"a\\q\"").has_escapes);
    assert!(single_scalar("\"a\\\r\n b\"").has_escapes);
    assert!(single_scalar("\"a\n b\\n\"").has_escapes);
    assert!(!single_scalar("\"escaped\\n\"").multiline);
    assert!(!single_scalar("\"open").multiline);
    assert!(single_scalar("\"open\\").has_escapes);
}
