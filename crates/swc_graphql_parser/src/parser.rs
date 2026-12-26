//! Recursive descent with a bounded call stack. Each loop either consumes
//! an introducer or leaves the next token to its enclosing production.

use crate::{
    ErrorKind, Event, EventKind, Owner, Region, Sink, SyntaxKind as K, lexer, recovery, span_text,
};

/// Parse a GraphQL document with a custom [`Sink`].
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) {
    u32::try_from(source.len()).expect("GraphQL source exceeds u32::MAX bytes");
    let mut parser = Parser {
        source,
        sink,
        token: lexer::scan(source, 0),
        end: 0,
        depth: 0,
        delimiters: recovery::Delimiters::BalancedUntil(0),
    };
    if parser.token.kind == K::Eof {
        parser.missing(K::Definition);
    }
    while parser.token.kind != K::Eof {
        parser.definition();
    }
    parser.trivia(K::Document);
}

#[derive(Clone, Copy)]
enum Values {
    Constant,
    Executable,
}

// Retain the first token of the argument or default across nested values.
#[derive(Clone, Copy)]
struct ValueContext {
    mode: Values,
    root: K,
    owner: K,
}

struct Parser<'src, 'sink, S: ?Sized> {
    source: &'src str,
    sink: &'sink mut S,
    token: lexer::Token,
    // The last significant token ends a production even when lookahead
    // has already crossed comments, commas or CRLF.
    end: u32,
    depth: u32,
    delimiters: recovery::Delimiters,
}

impl<S: Sink + ?Sized> Parser<'_, '_, S> {
    fn text(&self) -> &str {
        span_text(self.source, self.token.span)
    }

    fn next_word(&self) -> &str {
        let start = self.next_start();
        &self.source[start..lexer::name_end(self.source.as_bytes(), start)]
    }

    fn next_start(&self) -> usize {
        lexer::significant(self.source.as_bytes(), self.token.span.end as usize)
    }

    // Resolve an ambiguous name using the following token, then reuse
    // that token as the ordinary lookahead.
    fn after_name(&self) -> lexer::Token {
        lexer::scan(self.source, self.token.span.end)
    }

    fn commit_name(&mut self, context: K, next: lexer::Token) {
        debug_assert_eq!(self.token.kind, K::Ident);
        self.trivia(K::Document);
        self.emit_token(K::Ident, Owner::new(context).child(K::Name));
        self.token = next;
    }

    fn on_new_line(&self) -> bool {
        self.source.as_bytes()[self.end as usize..self.token.span.start as usize]
            .iter()
            .any(|b| matches!(b, b'\r' | b'\n'))
    }

    fn definition_header(&self) -> bool {
        recovery::definition_header(self.source.as_bytes(), self.token.span)
    }

    fn at_definition(&mut self, open: u32) -> bool {
        // The shortest definition keywords are `type` and `enum`.
        self.token.kind == K::Ident
            && self.token.span.end - self.token.span.start >= 4
            && self.on_new_line()
            && self.definition_header()
            && self.unclosed(open)
    }

    fn unclosed(&mut self, open: u32) -> bool {
        // Neither a field name nor a definition keyword can contain a delimiter.
        debug_assert_eq!(self.token.kind, K::Ident);
        self.delimiters
            .unclosed(self.source.as_bytes(), open, self.token.span.end)
    }

    fn boundary(&mut self, kind: EventKind, at: u32) {
        self.sink.event(Event {
            kind,
            span: (at..at).into(),
        });
    }

    fn missing(&mut self, kind: K) {
        self.boundary(EventKind::Error(ErrorKind::Expected(kind)), self.end);
    }

    fn error_at_token(&mut self, error: ErrorKind) {
        self.trivia(K::Document);
        self.boundary(EventKind::Error(error), self.token.span.start);
    }

    fn unexpected(&mut self) {
        if self.token.error.is_none() {
            self.error_at_token(ErrorKind::Unexpected);
        }
        self.bump_as(K::Error, Owner::new(K::Document));
    }

    fn trivia(&mut self, context: K) {
        self.token
            .trivia(self.source.as_bytes(), self.end, context, self.sink);
    }

    fn start(&mut self, region: Region) {
        self.trivia(K::Document);
        self.boundary(EventKind::Start(region), self.token.span.start);
    }

    fn finish(&mut self, region: Region) {
        self.boundary(EventKind::End(region), self.end);
    }

    fn bump_as(&mut self, kind: K, owner: Owner) {
        if self.token.has_trivia_or_error() {
            self.emit_pending(owner.kind);
        }
        self.emit_token(kind, owner);
        self.token = lexer::scan(self.source, self.end);
    }

    #[cold]
    fn emit_pending(&mut self, context: K) {
        // A name or a directive location starts after the leading trivia.
        self.trivia(match context {
            K::Name | K::DirectiveLocation => K::Document,
            other => other,
        });
        if let Some(error) = self.token.error {
            self.boundary(EventKind::Error(error.into()), self.token.span.start);
        }
    }

    fn emit_token(&mut self, kind: K, owner: Owner) {
        self.sink.event(Event {
            kind: EventKind::Token { kind, owner },
            span: self.token.span,
        });
        self.end = self.token.span.end;
    }

    fn bump(&mut self, context: K) {
        self.bump_as(self.token.kind, Owner::new(context));
    }

    fn eat(&mut self, kind: K, context: K) -> bool {
        if self.token.kind != kind {
            return false;
        }
        self.bump(context);
        true
    }

    fn expect(&mut self, kind: K, context: K) {
        if !self.eat(kind, context) {
            self.missing(kind);
        }
    }

    fn name(&mut self, context: K) {
        self.name_in(Owner::new(context));
    }

    fn name_in(&mut self, context: Owner) {
        if self.token.kind == K::Ident {
            self.bump_as(K::Ident, context.child(K::Name));
        } else {
            self.missing(K::Ident);
        }
    }

    fn description(&mut self) {
        if self.token.kind == K::String {
            self.bump_as(K::String, Owner::new(K::Description).child(K::StringValue));
        }
    }

    fn definition(&mut self) {
        if self.token.kind == K::String {
            if matches!(self.next_word(), "extend" | "") {
                self.unexpected();
                return;
            }
            self.description();
        }
        match self.token.kind {
            K::LBrace => self.selection_set(),
            K::Ident => match self.text() {
                "query" => self.operation(K::QueryKw),
                "mutation" => self.operation(K::MutationKw),
                "subscription" => self.operation(K::SubscriptionKw),
                "fragment" => self.fragment(),
                _ => self.type_system(),
            },
            K::Eof => self.missing(K::Definition),
            _ => self.unexpected(),
        }
    }

    fn operation(&mut self, keyword: K) {
        self.bump_as(
            keyword,
            Owner::new(K::OperationDefinition).child(K::OperationType),
        );
        if self.token.kind == K::Ident {
            self.name(K::OperationDefinition);
        }
        self.variable_definitions();
        self.directives(Values::Executable);
        self.selection_set();
    }

    fn variable_definitions(&mut self) {
        if !self.open_parameters(K::VariableDefinitions, K::VariableDefinition) {
            return;
        }
        while matches!(self.token.kind, K::Dollar | K::String) {
            self.trivia(K::VariableDefinitions);
            self.start(Region::VariableDefinition);
            self.description();
            if self.token.kind != K::Dollar {
                self.missing(K::Dollar);
                self.finish(Region::VariableDefinition);
                break;
            }
            self.variable(K::VariableDefinition);
            self.expect(K::Colon, K::VariableDefinition);
            self.ty();
            self.default_value();
            self.directives(Values::Constant);
            self.finish(Region::VariableDefinition);
        }
        self.expect(K::RParen, K::VariableDefinitions);
    }

    fn open_parameters(&mut self, list: K, item: K) -> bool {
        if self.token.kind != K::LParen {
            return false;
        }
        // The outer production owns trivia before '('. Only commas inside
        // the parentheses belong to the parameter list.
        self.trivia(K::Document);
        self.bump(list);
        if self.token.kind == K::RParen {
            self.missing(item);
        }
        true
    }

    fn fragment(&mut self) {
        self.start(Region::Fragment);
        self.bump_as(K::FragmentKw, Owner::new(K::FragmentDefinition));
        if self.text() == "on" {
            self.missing(K::FragmentName);
        } else {
            self.name_in(Owner::new(K::FragmentDefinition).child(K::FragmentName));
        }
        self.variable_definitions();
        self.type_condition();
        self.directives(Values::Executable);
        self.selection_set();
        self.finish(Region::Fragment);
    }

    fn type_condition(&mut self) {
        if self.text() == "on" {
            self.bump_as(K::OnKw, Owner::new(K::TypeCondition));
        } else {
            self.missing(K::OnKw);
        }
        self.name(K::NamedType);
    }

    fn selection_set(&mut self) {
        if self.token.kind != K::LBrace {
            self.missing(K::LBrace);
            return;
        }
        self.nested(Region::SelectionSet, |p| {
            let open = p.token.span.start;
            p.bump(K::SelectionSet);
            while !p.at_definition(open) {
                match p.token.kind {
                    K::Ident => p.field(),
                    K::Spread => p.spread(),
                    K::RBrace | K::RBracket | K::RParen | K::Eof => break,
                    _ => p.unexpected(),
                }
            }
            p.expect(K::RBrace, K::SelectionSet);
        });
    }

    fn field(&mut self) {
        let next = self.after_name();
        if next.kind == K::Colon {
            self.commit_name(K::Alias, next);
            self.bump(K::Alias);
            self.name(K::Field);
        } else {
            self.commit_name(K::Field, next);
        }
        self.arguments(Values::Executable);
        self.directives(Values::Executable);
        if self.token.kind == K::LBrace {
            self.selection_set();
        }
    }

    fn spread(&mut self) {
        self.bump(K::Selection);
        if self.token.kind == K::Ident && self.text() != "on" {
            self.name_in(Owner::new(K::FragmentSpread).child(K::FragmentName));
            self.arguments(Values::Executable);
            self.directives(Values::Executable);
            return;
        }
        if self.text() == "on" {
            self.type_condition();
        }
        self.directives(Values::Executable);
        self.selection_set();
    }

    fn directives(&mut self, values: Values) {
        while self.eat(K::At, K::Directive) {
            self.name(K::Directive);
            self.arguments(values);
        }
    }

    fn arguments(&mut self, values: Values) {
        if self.token.kind != K::LParen {
            return;
        }
        self.start(Region::Arguments);
        let open = self.token.span.start;
        self.bump(K::Arguments);
        if self.token.kind == K::RParen {
            self.missing(K::Argument);
        }
        while self.token.kind == K::Ident {
            let next = self.after_name();
            // A missing colon inside a closed list is local to the argument.
            // Only return the name to the selection set if ')' is missing.
            if next.kind != K::Colon && self.on_new_line() && self.unclosed(open) {
                break;
            }
            self.commit_name(K::Argument, next);
            self.expect(K::Colon, K::Argument);
            if self.missing_value_before_definition(open) || self.value(values) {
                break;
            }
        }
        self.expect(K::RParen, K::Arguments);
        self.finish(Region::Arguments);
    }

    fn variable(&mut self, context: K) {
        let region = Region::Variable {
            definition: context == K::VariableDefinition,
        };
        self.start(region);
        let variable = Owner::new(context).child(K::Variable);
        self.bump_as(K::Dollar, variable);
        self.name_in(variable);
        self.finish(region);
    }

    fn ty(&mut self) {
        if self.token.kind == K::LBracket {
            self.nested(Region::ListType, |p| {
                p.bump(K::ListType);
                p.ty();
                if !p.eat(K::RBracket, K::ListType) {
                    p.recover_list_type();
                }
                p.eat(K::Bang, K::NonNullType);
            });
            return;
        }
        // A sibling declaration has its own ':' or argument list. Leave
        // the name to the caller, even when the preceding type is missing.
        if self.token.kind == K::Ident {
            let next = self.after_name();
            if matches!(next.kind, K::Colon | K::LParen) {
                self.missing(K::Ident);
                return;
            }
            self.commit_name(K::NamedType, next);
        } else {
            self.recover_type_name();
        }
        self.eat(K::Bang, K::NonNullType);
    }

    // A contiguous run of invalid characters in a name is one type error.
    // Preserve the original token boundaries for the sink.
    #[cold]
    fn recover_type_name(&mut self) {
        if !self.token.is_unknown_char() {
            self.missing(K::Ident);
            return;
        }
        self.error_at_token(ErrorKind::Expected(K::Ident));
        self.bump(K::NamedType);
        while self.token.span.start == self.end && self.token.is_unknown_char() {
            self.bump(K::NamedType);
        }
    }

    // Commit to rejecting a malformed type suffix only if we can see its
    // closing bracket. A colon or '(' can introduce the next field.
    #[cold]
    fn recover_list_type(&mut self) {
        let mut cursor = self.token;
        while matches!(cursor.kind, K::Ident | K::Error | K::Bang) {
            cursor = lexer::scan(self.source, cursor.span.end);
        }
        if cursor.kind != K::RBracket {
            self.missing(K::RBracket);
            return;
        }
        while self.token.kind != K::RBracket {
            self.unexpected();
        }
        self.bump(K::ListType);
    }

    fn default_value(&mut self) {
        if self.eat(K::Equals, K::DefaultValue) {
            self.value(Values::Constant);
        }
    }

    // After a colon, leave a new definition to the document parser before
    // its keyword can be consumed as an enum value.
    fn missing_value_before_definition(&mut self, open: u32) -> bool {
        if !self.at_definition(open) {
            return false;
        }
        self.missing(K::Value);
        true
    }

    // Return true when the caller must also leave its argument list.
    fn value(&mut self, mode: Values) -> bool {
        self.value_in(ValueContext {
            mode,
            root: self.token.kind,
            owner: K::Value,
        })
    }

    fn value_in(&mut self, value: ValueContext) -> bool {
        match self.token.kind {
            K::Dollar => {
                if matches!(value.mode, Values::Constant) {
                    self.error_at_token(ErrorKind::Unexpected);
                }
                self.variable(K::Value);
            }
            K::String => self.bump_as(K::String, Owner::new(K::Value).child(K::StringValue)),
            K::Int => self.bump(K::IntValue),
            K::Float => self.bump(K::FloatValue),
            K::Ident => match self.text() {
                "true" => self.bump_as(K::TrueKw, Owner::new(K::BooleanValue)),
                "false" => self.bump_as(K::FalseKw, Owner::new(K::BooleanValue)),
                "null" => self.bump_as(K::NullKw, Owner::new(K::NullValue)),
                _ => self.name(K::EnumValue),
            },
            K::LBracket | K::LBrace => return self.collection(value),
            K::Error => {
                let broken = self.token.error == Some(lexer::LexError::LineBreakInString);
                self.unexpected();
                return broken && self.at_value_boundary(value.root);
            }
            // Lists have no introducer for an item. Consume stray punctuation
            // here so the loop always advances. Other callers consumed ':' or '='.
            _ if value.owner == K::ListValue => self.unexpected(),
            _ => self.missing(K::Value),
        }
        false
    }

    fn collection(&mut self, value: ValueContext) -> bool {
        let (region, owner, close) = match self.token.kind {
            K::LBracket => (Region::ListValue, K::ListValue, K::RBracket),
            _ => (Region::ObjectValue, K::ObjectValue, K::RBrace),
        };
        let mut stop = false;
        self.nested(region, |p| {
            let open = p.token.span.start;
            p.bump(owner);
            while !stop && !p.at_definition(open) {
                match (owner, p.token.kind) {
                    (K::ObjectValue, K::Ident) => {
                        p.trivia(owner);
                        p.name(K::ObjectField);
                        p.expect(K::Colon, K::ObjectField);
                        if p.missing_value_before_definition(open) {
                            break;
                        }
                    }
                    (K::ObjectValue, _) | (_, K::RBracket | K::RBrace | K::RParen | K::Eof) => {
                        break;
                    }
                    _ => p.trivia(owner),
                }
                stop = p.value_in(ValueContext { owner, ..value });
            }
            if stop && value.owner != K::Value {
                p.missing(close);
            } else {
                p.expect(close, owner);
            }
        });
        stop
    }

    // Never reinterpret punctuation inside a broken string. Use the next
    // real tokens to recognize an enclosing closer or a fresh definition.
    #[cold]
    fn at_value_boundary(&self, root: K) -> bool {
        let bytes = self.source.as_bytes();
        if matches!(
            (root, self.token.kind),
            (K::LBrace, K::RBrace) | (K::LBracket, K::RBracket)
        ) {
            return bytes.get(self.next_start()) == Some(&b')');
        }
        self.token.kind == K::Ident && self.definition_header()
    }

    fn nested(&mut self, region: Region, parse: impl FnOnce(&mut Self)) {
        if self.depth == 128 {
            self.skip_nested();
            return;
        }
        self.depth += 1;
        self.start(region);
        parse(self);
        self.finish(region);
        self.depth -= 1;
    }

    // Continue after a deeply nested group without recursing, including
    // when the rest of the input consists only of opening delimiters.
    #[cold]
    fn skip_nested(&mut self) {
        self.error_at_token(ErrorKind::NestingLimit);
        let mut depth = 0u32;
        loop {
            match self.token.kind {
                K::LBrace | K::LBracket | K::LParen => depth += 1,
                K::RBrace | K::RBracket | K::RParen => depth -= 1,
                K::Eof => return,
                _ => {}
            }
            self.bump(K::Value);
            if depth == 0 {
                return;
            }
        }
    }
}

impl<S: Sink + ?Sized> Parser<'_, '_, S> {
    fn type_system(&mut self) {
        // Look through "extend" before opening the region so the extension
        // keyword belongs to it. A preceding description stays outside.
        let extension = self.text() == "extend";
        let word = if extension {
            self.next_word()
        } else {
            self.text()
        };
        let (keyword, definition, extended) = match word {
            "schema" => (K::SchemaKw, K::SchemaDefinition, K::SchemaExtension),
            "directive" => (
                K::DirectiveKw,
                K::DirectiveDefinition,
                K::DirectiveExtension,
            ),
            "scalar" => (K::ScalarKw, K::ScalarTypeDefinition, K::ScalarTypeExtension),
            "type" => (K::TypeKw, K::ObjectTypeDefinition, K::ObjectTypeExtension),
            "interface" => (
                K::InterfaceKw,
                K::InterfaceTypeDefinition,
                K::InterfaceTypeExtension,
            ),
            "input" => (
                K::InputKw,
                K::InputObjectTypeDefinition,
                K::InputObjectTypeExtension,
            ),
            "enum" => (K::EnumKw, K::EnumTypeDefinition, K::EnumTypeExtension),
            "union" => (K::UnionKw, K::UnionTypeDefinition, K::UnionTypeExtension),
            _ => return self.unexpected(),
        };
        let owner = if extension { extended } else { definition };
        let region = match keyword {
            K::TypeKw | K::InterfaceKw | K::InputKw => Some(Region::CompositeType),
            K::EnumKw => Some(Region::Enum),
            _ => None,
        };
        if let Some(region) = region {
            self.start(region);
        }
        if extension {
            self.bump_as(K::ExtendKw, Owner::new(owner));
        }
        self.bump_as(keyword, Owner::new(owner));
        if keyword == K::DirectiveKw {
            return self.directive_definition(owner);
        }
        if keyword != K::SchemaKw {
            self.name(owner);
        }
        let header_end = self.end;
        let implements =
            matches!(keyword, K::TypeKw | K::InterfaceKw) && self.text() == "implements";
        if implements {
            self.bump_as(K::ImplementsKw, Owner::new(K::ImplementsInterfaces));
            self.named_types(K::Ampersand, K::ImplementsInterfaces);
        }
        self.directives(Values::Constant);
        match keyword {
            K::SchemaKw if !extension || self.token.kind == K::LBrace => self.schema(owner),
            K::UnionKw if self.eat(K::Equals, K::UnionMemberTypes) => {
                self.named_types(K::Pipe, K::UnionMemberTypes);
            }
            _ if region.is_some() && self.token.kind == K::LBrace => {
                self.fields(keyword, implements)
            }
            _ => {}
        }
        if extension && self.end == header_end {
            self.missing(K::TypeExtension);
        }
        if let Some(region) = region {
            self.finish(region);
        }
    }

    fn named_types(&mut self, separator: K, context: K) {
        self.eat(separator, context);
        self.name(K::NamedType);
        while self.eat(separator, context) {
            self.name(K::NamedType);
        }
    }

    fn schema(&mut self, owner: K) {
        let open = self.token.span.start;
        if !self.eat(K::LBrace, owner) {
            self.missing(K::LBrace);
            return;
        }
        if self.token.kind == K::RBrace {
            self.missing(K::RootOperationTypeDefinition);
        }
        while self.token.kind == K::Ident && !self.at_definition(open) {
            let keyword = match self.text() {
                "query" => K::QueryKw,
                "mutation" => K::MutationKw,
                "subscription" => K::SubscriptionKw,
                _ => break,
            };
            self.bump_as(
                keyword,
                Owner::new(K::RootOperationTypeDefinition).child(K::OperationType),
            );
            self.expect(K::Colon, K::RootOperationTypeDefinition);
            self.name(K::NamedType);
        }
        self.expect(K::RBrace, owner);
    }

    fn fields(&mut self, keyword: K, implements: bool) {
        let context = match keyword {
            K::EnumKw => K::EnumValuesDefinition,
            K::InputKw => K::InputFieldsDefinition,
            _ => K::FieldsDefinition,
        };
        let region = Region::Fields { implements };
        let open = self.token.span.start;
        self.start(region);
        self.bump(context);
        if self.token.kind == K::RBrace {
            self.missing(match context {
                K::EnumValuesDefinition => K::EnumValueDefinition,
                K::InputFieldsDefinition => K::InputValueDefinition,
                _ => K::FieldDefinition,
            });
        }
        while matches!(self.token.kind, K::Ident | K::String | K::Error) {
            if self.at_definition(open) {
                break;
            }
            if self.token.kind == K::Error {
                self.unexpected();
                continue;
            }
            self.description();
            match context {
                K::EnumValuesDefinition => {
                    if matches!(self.text(), "true" | "false" | "null") {
                        self.error_at_token(ErrorKind::Unexpected);
                    }
                    self.name(K::EnumValue);
                }
                K::InputFieldsDefinition => self.input_value(context),
                _ => {
                    self.name(K::FieldDefinition);
                    self.argument_definitions();
                    self.type_annotation(K::FieldDefinition);
                }
            }
            self.directives(Values::Constant);
        }
        self.expect(K::RBrace, context);
        self.finish(region);
    }

    // Without a colon, leave the next name available to start a new field.
    fn type_annotation(&mut self, context: K) {
        if self.eat(K::Colon, context) {
            self.ty();
        } else {
            self.missing(K::Colon);
        }
    }

    fn input_value(&mut self, context: K) {
        self.name_in(Owner::new(context).child(K::InputValueDefinition));
        self.type_annotation(K::InputValueDefinition);
        self.default_value();
    }

    fn argument_definitions(&mut self) {
        let open = self.token.span.start;
        if !self.open_parameters(K::ArgumentsDefinition, K::InputValueDefinition) {
            return;
        }
        while matches!(self.token.kind, K::Ident | K::String | K::Error) {
            if self.at_definition(open) {
                break;
            }
            if self.token.kind == K::Error {
                self.unexpected();
                continue;
            }
            self.trivia(K::ArgumentsDefinition);
            self.start(Region::ArgumentDefinition);
            self.description();
            self.input_value(K::ArgumentsDefinition);
            self.directives(Values::Constant);
            self.finish(Region::ArgumentDefinition);
        }
        self.expect(K::RParen, K::ArgumentsDefinition);
    }

    fn directive_definition(&mut self, owner: K) {
        self.expect(K::At, owner);
        self.name(owner);
        if owner == K::DirectiveExtension {
            if self.token.kind != K::At {
                self.missing(K::Directive);
            }
            self.directives(Values::Constant);
            return;
        }
        self.argument_definitions();
        self.directives(Values::Constant);
        if self.text() == "repeatable" {
            self.bump_as(K::RepeatableKw, Owner::new(K::DirectiveDefinition));
        }
        if self.text() == "on" {
            self.bump_as(K::OnKw, Owner::new(K::DirectiveDefinition));
        } else {
            self.missing(K::OnKw);
        }
        self.eat(K::Pipe, K::DirectiveLocations);
        loop {
            if K::keyword(self.text()) != Some(K::Location) {
                self.missing(K::DirectiveLocation);
                break;
            }
            self.bump_as(K::Location, Owner::new(K::DirectiveLocation));
            if !self.eat(K::Pipe, K::DirectiveLocations) {
                break;
            }
        }
    }
}
