use super::{ErrorKind, EventKind, Owner, Region, SyntaxKind as K, parse, span_text};
use ErrorKind::{Expected, InvalidNumber, InvalidString, NestingLimit, Unexpected};

#[derive(Default)]
struct Document<'a> {
    tokens: Vec<(K, &'a str, Owner)>,
    regions: Vec<(Region, &'a str)>,
    errors: Vec<(u32, ErrorKind)>,
}

impl<'a> Document<'a> {
    fn spellings(&self, kind: K) -> Vec<&'a str> {
        self.tokens
            .iter()
            .filter_map(|&(k, text, _)| (k == kind).then_some(text))
            .collect()
    }

    fn names(&self, role: K) -> Vec<&'a str> {
        self.tokens
            .iter()
            .filter_map(|&(_, text, owner)| {
                (owner.kind == K::Name && owner.parent == Some(role)).then_some(text)
            })
            .collect()
    }
}

fn record(source: &str) -> Document<'_> {
    let mut doc = Document::default();
    let mut stack = Vec::new();
    let mut end = 0;
    let whitespace = |s: &str| {
        s.chars()
            .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{feff}'))
    };
    parse(
        source,
        super::events(|event| {
            let span = event.span;
            assert!(whitespace(span_text(source, end..span.start)));
            let text = span_text(source, span);
            end = span.start;
            match event.kind {
                EventKind::Start(region) => {
                    assert!(text.is_empty());
                    stack.push((region, span.start));
                }
                EventKind::End(region) => {
                    assert!(text.is_empty());
                    let (open, start) = stack.pop().unwrap();
                    assert_eq!(open, region);
                    doc.regions.push((region, span_text(source, start..end)));
                }
                EventKind::Token { kind, owner } => {
                    assert!(!text.is_empty());
                    end = span.end;
                    doc.tokens.push((kind, text, owner));
                }
                EventKind::Error(kind) => doc.errors.push((span.start, kind)),
            }
        }),
    );
    assert!(stack.is_empty());
    assert!(whitespace(&source[end as usize..]));
    doc
}

fn valid(source: &str) -> Document<'_> {
    let doc = record(source);
    assert_eq!(doc.errors, []);
    doc
}

#[test]
fn early_termination() {
    use std::ops::ControlFlow::{Break, Continue};

    let source = "{ user { # profile\n name } }";
    let mut last = None;
    let sink = super::events(|event| {
        last = Some(event.kind);
        if matches!(
            event.kind,
            EventKind::Token {
                kind: K::Comment,
                ..
            }
        ) {
            return Break(span_text(source, event.span));
        }
        Continue(())
    });
    let result = parse(source, sink);
    assert_eq!(result, Break("# profile"));
    assert!(matches!(
        last,
        Some(EventKind::Token {
            kind: K::Comment,
            ..
        })
    ));
}

#[test]
fn source_spans() {
    let doc = valid("\u{feff}{ # 茶\r\n a: name, id } # end");
    assert_eq!(doc.spellings(K::Comment), ["# 茶", "# end"]);
    assert_eq!(doc.spellings(K::Comma), [","]);
    assert_eq!(
        doc.regions,
        [(Region::SelectionSet, "{ # 茶\r\n a: name, id }")]
    );
    assert_eq!(doc.names(K::Alias), ["a"]);
    assert_eq!(doc.names(K::Field), ["name", "id"]);

    let doc = valid("query Q, ($ # id\n id: ID, $x: ID) { f }");
    assert!(
        doc.tokens
            .contains(&(K::Comma, ",", Owner::new(K::Document)))
    );
    assert!(
        doc.tokens
            .contains(&(K::Comma, ",", Owner::new(K::VariableDefinitions)))
    );
    assert!(
        doc.regions
            .contains(&(Region::Variable { definition: true }, "$ # id\n id"))
    );

    let doc = record("# empty\r\n");
    assert_eq!(doc.errors, [(0, Expected(K::Definition))]);
    assert_eq!(doc.spellings(K::Comment), ["# empty"]);
}

#[test]
fn operations() {
    let doc = valid("query Q($id: [ID!]!) { f(i: $id) }");
    assert_eq!(doc.names(K::OperationDefinition), ["Q"]);
    assert_eq!(doc.names(K::Argument), ["i"]);
    let variable = Owner::new(K::VariableDefinition)
        .child(K::Variable)
        .child(K::Name);
    assert!(doc.tokens.contains(&(K::Ident, "id", variable)));
    assert_eq!(
        doc.regions,
        [
            (Region::Variable { definition: true }, "$id"),
            (Region::ListType, "[ID!]!"),
            (Region::VariableDefinition, "$id: [ID!]!"),
            (Region::Variable { definition: false }, "$id"),
            (Region::Arguments, "(i: $id)"),
            (Region::SelectionSet, "{ f(i: $id) }"),
        ]
    );

    let doc = valid("mutation Save { set @skip(if: false) { ...Result } }");
    assert_eq!(doc.spellings(K::MutationKw), ["mutation"]);
    assert_eq!(doc.names(K::Directive), ["skip"]);
    assert_eq!(doc.names(K::FragmentName), ["Result"]);

    let doc = valid("subscription Watch { ... on Item { query } }");
    assert_eq!(doc.spellings(K::SubscriptionKw), ["subscription"]);
    assert_eq!(doc.names(K::NamedType), ["Item"]);
    assert_eq!(doc.names(K::Field), ["query"]);

    let doc = valid("fragment F on T { ... @include(if: true) { id } }");
    assert_eq!(doc.names(K::FragmentName), ["F"]);
    assert_eq!(doc.spellings(K::Spread), ["..."]);
    assert_eq!(doc.regions.last().unwrap().0, Region::Fragment);

    let doc = valid("\"Lookup\" query Q(\"Key\" $id: ID) {}");
    assert_eq!(doc.names(K::OperationDefinition), ["Q"]);
    assert!(
        doc.regions
            .contains(&(Region::VariableDefinition, "\"Key\" $id: ID"))
    );
    assert!(doc.regions.contains(&(Region::SelectionSet, "{}")));

    let doc = valid("fragment F($id: ID) on User { profile(id: $id) }");
    assert!(
        doc.regions
            .contains(&(Region::VariableDefinition, "$id: ID"))
    );
    assert_eq!(doc.names(K::FragmentName), ["F"]);

    let doc = valid("{ ...F(id: 1) }");
    assert_eq!(doc.names(K::FragmentName), ["F"]);
    assert_eq!(doc.names(K::Argument), ["id"]);
}

#[test]
fn values() {
    let doc = valid("{ f(a: [{x: -1.25e+2}, 0, true, false, null, type]) }");
    assert_eq!(doc.names(K::ObjectField), ["x"]);
    assert_eq!(doc.names(K::EnumValue), ["type"]);
    assert_eq!(doc.spellings(K::Float), ["-1.25e+2"]);
    assert_eq!(doc.spellings(K::Int), ["0"]);
    assert_eq!(doc.spellings(K::TrueKw), ["true"]);
    assert_eq!(doc.spellings(K::FalseKw), ["false"]);
    assert_eq!(doc.spellings(K::NullKw), ["null"]);
    assert!(
        doc.regions
            .contains(&(Region::ObjectValue, "{x: -1.25e+2}"))
    );

    let doc = valid(r#"{ search(text: "Search articles about \"茶\"") }"#);
    assert_eq!(
        doc.spellings(K::String),
        [r#""Search articles about \"茶\"""#]
    );

    let doc = valid(r#"{ f(s: "\u{1F600} \uD83D\uDE00 😀") }"#);
    assert_eq!(doc.spellings(K::String), [r#""\u{1F600} \uD83D\uDE00 😀""#]);
    assert_eq!(super::decode_escape(r"\u{1F600}!"), Some(('😀', "!")));
    assert_eq!(super::decode_escape(r"\uD83D\uDE00!"), Some(('😀', "!")));
    assert_eq!(super::decode_escape(r"\uD83D!"), None);

    let doc = valid(r#"{ f(s: "\u{0001F600}") }"#);
    assert_eq!(doc.spellings(K::String), [r#""\u{0001F600}""#]);
    assert_eq!(super::decode_escape(r"\u{0001F600}!"), Some(('😀', "!")));

    let doc = valid("{ f(s: \"\"\"a \\\"\"\"\nquery B { id }\n\"\"\") }");
    assert_eq!(
        doc.spellings(K::String),
        ["\"\"\"a \\\"\"\"\nquery B { id }\n\"\"\""]
    );
    assert_eq!(doc.names(K::Field), ["f"]);
}

#[test]
fn type_system() {
    let doc = valid("schema { query: Query mutation: Mutation }");
    assert_eq!(doc.names(K::NamedType), ["Query", "Mutation"]);
    assert_eq!(doc.spellings(K::QueryKw), ["query"]);

    let doc = valid("\"Item\" type T implements & A & B { f(x: Int = 1): ID! }");
    assert_eq!(doc.names(K::ObjectTypeDefinition), ["T"]);
    assert_eq!(doc.names(K::NamedType), ["A", "B", "Int", "ID"]);
    assert_eq!(doc.names(K::FieldDefinition), ["f"]);
    assert!(
        doc.regions
            .contains(&(Region::ArgumentDefinition, "x: Int = 1"))
    );
    assert!(doc.regions.contains(&(
        Region::Fields { implements: true },
        "{ f(x: Int = 1): ID! }"
    )));

    let doc = valid("extend interface T implements Node { id: ID! }");
    assert_eq!(doc.names(K::InterfaceTypeExtension), ["T"]);
    assert_eq!(doc.names(K::NamedType), ["Node", "ID"]);

    let doc = valid("extend union Result = | User | Page");
    assert_eq!(doc.names(K::UnionTypeExtension), ["Result"]);
    assert_eq!(doc.names(K::NamedType), ["User", "Page"]);

    let doc = valid("enum State { READY WAITING }");
    assert_eq!(doc.names(K::EnumValue), ["READY", "WAITING"]);

    let doc = valid("input Filter { ids: [ID!] = [1, 2] }");
    assert_eq!(doc.names(K::InputValueDefinition), ["ids"]);
    assert!(doc.regions.contains(&(Region::ListValue, "[1, 2]")));
}

#[test]
fn directives() {
    let doc = valid("directive @tag(x: Int) repeatable on | FIELD | OBJECT");
    assert_eq!(doc.names(K::DirectiveDefinition), ["tag"]);
    assert_eq!(doc.spellings(K::RepeatableKw), ["repeatable"]);
    assert_eq!(doc.spellings(K::Location), ["FIELD", "OBJECT"]);

    let doc = valid("directive @tag @meta on DIRECTIVE_DEFINITION");
    assert_eq!(doc.names(K::DirectiveDefinition), ["tag"]);
    assert_eq!(doc.names(K::Directive), ["meta"]);
    assert_eq!(doc.spellings(K::Location), ["DIRECTIVE_DEFINITION"]);

    let doc = valid("extend directive @tag @meta");
    assert_eq!(doc.names(K::DirectiveExtension), ["tag"]);
    assert_eq!(doc.names(K::Directive), ["meta"]);

    let doc = valid("query QUERY { FIELD: query }");
    assert_eq!(doc.names(K::OperationDefinition), ["QUERY"]);
    assert_eq!(doc.names(K::Alias), ["FIELD"]);
    assert_eq!(doc.names(K::Field), ["query"]);

    let doc = record("directive @tag on UNKNOWN");
    assert_eq!(doc.errors[0].1, Expected(K::DirectiveLocation));

    let doc = record("extend scalar T");
    assert_eq!(doc.errors, [(15, Expected(K::TypeExtension))]);
}

#[test]
fn invalid_values() {
    let doc = record(r#"{ f(x: 1e+, y: "\q") }"#);
    assert_eq!(doc.errors, [(7, InvalidNumber), (15, InvalidString)]);
    assert_eq!(doc.spellings(K::Error), ["1e+", r#""\q""#]);

    let doc = record(r#"{ search(text: "an unfinished search"#);
    assert_eq!(doc.spellings(K::Error), [r#""an unfinished search"#]);

    let doc = record(r#"{ f(s: "\uD800") }"#);
    assert_eq!(doc.errors, [(7, InvalidString)]);

    assert_eq!(super::decode_escape(r"\u{}"), None);
    assert_eq!(super::decode_escape(r"\u{100000000}"), None);

    let doc = record("input T { a: Int = [1, $x] }");
    assert_eq!(doc.errors, [(23, Unexpected)]);
    assert_eq!(doc.names(K::Variable), ["x"]);
}

#[test]
fn field_recovery() {
    let doc = record("type T { a: \n b: ID }");
    assert_eq!(doc.errors, [(11, Expected(K::Ident))]);
    assert_eq!(doc.names(K::FieldDefinition), ["a", "b"]);

    let doc = record("type T { a: 日本語 b: String }");
    assert_eq!(doc.errors, [(12, Expected(K::Ident))]);
    assert_eq!(doc.spellings(K::Error), ["日", "本", "語"]);
    assert_eq!(doc.names(K::FieldDefinition), ["a", "b"]);

    let doc = record("type T { a: [Item Bad]! b: ID }");
    assert_eq!(doc.spellings(K::Error), ["Bad"]);
    assert!(doc.regions.contains(&(Region::ListType, "[Item Bad]!")));
    assert_eq!(doc.names(K::FieldDefinition), ["a", "b"]);

    let doc = record("{ f(x: 1\n other { id } }");
    assert_eq!(doc.errors, [(8, Expected(K::RParen))]);
    assert_eq!(doc.names(K::Field), ["f", "other", "id"]);
}

#[test]
fn definition_recovery() {
    let doc = valid("query A { id\nquery B { name } }");
    assert_eq!(doc.names(K::OperationDefinition), ["A"]);
    assert_eq!(doc.names(K::Field), ["id", "query", "B", "name"]);

    let doc = record("query A { id\nquery B { name(s: \"}\") # }\n }");
    assert_eq!(doc.errors, [(12, Expected(K::RBrace))]);
    assert_eq!(doc.names(K::OperationDefinition), ["A", "B"]);
    assert_eq!(doc.names(K::Field), ["id", "name"]);

    let doc = record("query A { x\nquery B { y\nquery C { z\nquery D { id } }");
    assert_eq!(
        doc.errors,
        [(11, Expected(K::RBrace)), (23, Expected(K::RBrace))]
    );
    assert_eq!(doc.names(K::OperationDefinition), ["A", "B", "C"]);
    assert_eq!(doc.names(K::Field), ["x", "y", "z", "query", "D", "id"]);

    let doc = record("query A { f(a:\nquery B { id }");
    assert_eq!(doc.errors[0], (14, Expected(K::Value)));
    assert_eq!(doc.names(K::OperationDefinition), ["A", "B"]);
    assert_eq!(doc.names(K::Field), ["f", "id"]);

    let doc = record("{ f(a: {key:\nquery B { id }");
    assert_eq!(doc.names(K::ObjectField), ["key"]);
    assert_eq!(doc.names(K::OperationDefinition), ["B"]);

    let doc = record("{ f(mode:\nextend type: 1");
    assert_eq!(doc.names(K::EnumValue), ["extend"]);
    assert_eq!(doc.names(K::Argument), ["mode", "type"]);

    let doc = record("{ f(x: [\"broken\nquery Q { id }");
    assert_eq!(doc.spellings(K::Error), ["\"broken"]);
    assert_eq!(doc.names(K::OperationDefinition), ["Q"]);
    assert_eq!(doc.names(K::Field), ["f", "id"]);

    let doc = record("\"\"\"broken\r\n# doc\r\ntype T { id: ID }");
    assert_eq!(doc.errors, [(0, InvalidString)]);
    assert_eq!(doc.names(K::ObjectTypeDefinition), ["T"]);
    assert_eq!(doc.spellings(K::Comment), ["# doc"]);
}

#[test]
fn nesting() {
    let (open, close) = ("[".repeat(256), "]".repeat(256));
    let source = format!("{{ f(v: {open}1{close}) }} scalar Tail");
    let doc = record(&source);
    assert_eq!(doc.errors, [(134, NestingLimit)]);
    assert_eq!(doc.names(K::ScalarTypeDefinition), ["Tail"]);
}

#[test]
fn partial_input() {
    let source = "query Q($x: ID!) { f(a: [{s: \"😀\"}, $x]) # 字\r\n }";
    for (offset, _) in source.char_indices() {
        record(&source[..offset]);
        let mut edited = source.to_owned();
        edited.remove(offset);
        record(&edited);
    }
}
