//! Format JSON and JSONC events as text or reusable layout documents.

#![deny(clippy::all)]
#![deny(unused)]

mod ignore;
mod layout;
mod numeric_array;
mod printer;
mod range;
mod stringify;

use std::path::Path;

use swc_next_formatter_core::{
    Doc, GroupRequest, GroupScope, IndentScope, PrintOptions, Writer, format_number,
};
use swc_next_formatter_host::{DocumentProducer, FormatContext, FormatSession};
pub use swc_next_json_parser::Error;
use swc_next_json_parser::{
    ErrorKind, Event, EventKind, ParseOptions, Sink, parse_with, span_text,
};

use ignore::{Action, Ignore};
use numeric_array::NumericPrefix;
use range::Position;
pub use range::{FormatRangeError, format_range};

/// Selects the JSON grammar and formatting conventions for a source.
/// Both stringify variants use strict JSON. Only a package manifest is
/// eligible for field sorting.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SourceKind {
    /// Omit trailing commas.
    #[default]
    Json,
    /// Also accept comment-only documents and follow [SyntaxOptions::trailing_commas].
    Jsonc,
    /// Expand each nonempty container in a strict JSON document.
    JsonStringify,
    /// Format a package manifest with optional field sorting.
    PackageJson,
}

impl SourceKind {
    /// Match the basename before the extension, including nested packages.
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self> {
        let name = path.as_ref().file_name()?.to_str()?.to_ascii_lowercase();
        match name.as_str() {
            "package.json" => Some(Self::PackageJson),
            "package-lock.json" | "composer.json" => Some(Self::JsonStringify),
            _ if name.ends_with(".importmap") => Some(Self::JsonStringify),
            _ if name.ends_with(".json") => Some(Self::Json),
            _ if name.ends_with(".jsonc") => Some(Self::Jsonc),
            _ => None,
        }
    }
}

/// JSON layout choices independent of the shared document printer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxOptions {
    /// Insert spaces inside nonempty object braces in flat layout.
    pub bracket_spacing: bool,
    /// Keep a source line break between an opening brace and the first key.
    pub preserve_object_breaks: bool,
    /// Add a comma to expanded objects and arrays in JSONC.
    pub trailing_commas: bool,
    /// Sort top-level fields and dependencies for [SourceKind::PackageJson].
    /// Preserve script order because wildcard tasks can run in declaration order.
    /// Places `default` last in conditional exports, which can change resolution.
    pub sort_package_json: bool,
}

impl Default for SyntaxOptions {
    fn default() -> Self {
        Self {
            bracket_spacing: true,
            preserve_object_breaks: true,
            trailing_commas: true,
            sort_package_json: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FormatOptions {
    pub layout: PrintOptions,
    pub syntax: SyntaxOptions,
}

/// Format a complete document, preserving the BOM, comments and string escapes.
/// Both JSON and JSONC accept comments and trailing commas. JSON always
/// omits trailing commas in the output. JSONC follows the syntax options.
/// Stringify layouts preserve number spelling and expand every nonempty
/// container. Other layouts normalize numbers without losing precision.
/// JSON and JSONC clear whitespace-only documents. JSONC also accepts
/// comments alone. Invalid input returns an error.
pub fn format(source: &str, kind: SourceKind, options: FormatOptions) -> Result<String, Error> {
    let session = FormatSession::new(options.layout);
    let context = session.context();
    let producer = JsonDocumentProducer::new(kind);
    let mut output = producer.print(context, source, options.syntax, None)?;
    if source.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    Ok(output)
}

fn missing_value_at_eof(source: &str, error: Error) -> bool {
    error.kind == ErrorKind::ExpectedValue && error.span.start as usize == source.len()
}

/// Produces a document that borrows unchanged tokens and omits a leading BOM.
#[derive(Clone, Copy, Debug, Default)]
pub struct JsonDocumentProducer {
    kind: SourceKind,
}

impl JsonDocumentProducer {
    pub fn new(kind: SourceKind) -> Self {
        Self { kind }
    }

    fn sort_package_json(&self, syntax: SyntaxOptions) -> bool {
        self.kind == SourceKind::PackageJson && syntax.sort_package_json
    }

    fn syntax(&self, mut options: SyntaxOptions) -> SyntaxOptions {
        options.trailing_commas &= self.kind == SourceKind::Jsonc;
        options
    }

    fn print<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
        position: Option<Position<'a>>,
    ) -> Result<String, Error> {
        match self.kind {
            SourceKind::Json | SourceKind::Jsonc => {
                Formatter::print(context, source, self.kind, self.syntax(syntax), position)
            }
            SourceKind::JsonStringify | SourceKind::PackageJson => stringify::print(
                source,
                self.sort_package_json(syntax),
                context.print_options(),
            ),
        }
    }

    /// Write layout instructions in source order, stopping on the first error.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        match self.kind {
            SourceKind::Json | SourceKind::Jsonc => {
                Formatter::write(context, source, self.kind, self.syntax(options), true)
            }
            SourceKind::JsonStringify | SourceKind::PackageJson => {
                let mut writer =
                    stringify::write(context, source, self.sort_package_json(options))?;
                writer.hard_line();
                Ok(writer)
            }
        }
    }
}

impl DocumentProducer for JsonDocumentProducer {
    type Options = SyntaxOptions;
    type Error = Error;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, Error> {
        self.write(context, source, *options).map(Writer::finish)
    }
}

struct Formatter<'a> {
    source: &'a str,
    options: SyntaxOptions,
    writer: Writer<'a>,
    scopes: Vec<Container>,
    previous: Option<Event>,
    pending_key: Option<Event>,
}

struct Container {
    group: GroupScope,
    indent: IndentScope,
    items: Items,
}

#[derive(Default)]
struct Items {
    count: usize,
    /// Set while every item is a multi-entry container of the same kind.
    row: Option<EventKind>,
}

impl Items {
    fn push(&mut self, row: Option<EventKind>) {
        if self.count == 0 {
            self.row = row;
        } else if self.row != row {
            self.row = None;
        }
        self.count += 1;
    }

    fn is_matrix(&self) -> bool {
        self.count > 1 && self.row.is_some()
    }
}

#[derive(Default)]
struct PendingSeparator {
    comma: Option<Event>,
    comments: Vec<Event>,
    ignore: Ignore,
}

struct DocBuilder<'a> {
    formatter: Formatter<'a>,
    prefix: NumericPrefix,
    separator: PendingSeparator,
}

impl<'a> DocBuilder<'a> {
    fn new(context: FormatContext<'a, '_>, source: &'a str, options: SyntaxOptions) -> Self {
        Self {
            formatter: Formatter::new(context, source, options),
            prefix: NumericPrefix::default(),
            separator: PendingSeparator::default(),
        }
    }

    fn finish(
        mut self,
        result: Result<(), Error>,
        kind: SourceKind,
        final_line: bool,
    ) -> Result<Writer<'a>, Error> {
        if let Err(error) = result {
            // Until the first value, file comments are still pending. A missing
            // value inside a container must always remain a syntax error.
            if self.formatter.previous.is_some()
                || self.separator.ignore.in_value()
                || !missing_value_at_eof(self.formatter.source, error)
            {
                return Err(error);
            }
            if self.separator.comments.is_empty() {
                return Ok(self.formatter.writer);
            }
            if kind != SourceKind::Jsonc {
                return Err(error);
            }
            self.formatter.comments_only(&self.separator.comments);
        }
        if final_line {
            self.formatter.writer.hard_line();
        }
        Ok(self.formatter.writer)
    }

    // A nested container disqualifies its parent, so only one numeric
    // prefix can be pending, regardless of nesting depth.
    fn array_item(&mut self, event: Event) {
        use EventKind::*;
        let Self {
            formatter,
            prefix,
            separator: pending,
        } = self;
        if prefix.try_push(formatter.source, event) {
            return;
        }
        let count = std::mem::take(&mut prefix.numbers);
        if event.kind == ArrayEnd && count > 1 {
            formatter.numeric_array(&prefix.events, count);
            prefix.events.clear();
            formatter.token(event);
            return;
        }
        for item in prefix.events.drain(..) {
            formatter.event(item, pending);
        }
        formatter.event(event, pending);
    }
}

impl Sink for DocBuilder<'_> {
    fn event(&mut self, event: Event) {
        if self
            .formatter
            .previous
            .is_some_and(|e| e.kind == EventKind::ArrayStart)
            && self.separator.comments.is_empty()
        {
            return self.array_item(event);
        }
        self.formatter.event(event, &mut self.separator);
    }
}

impl<'a> Formatter<'a> {
    fn new(context: FormatContext<'a, '_>, source: &'a str, options: SyntaxOptions) -> Self {
        Self {
            source,
            options,
            writer: Writer::new(context.allocator()),
            scopes: Vec::new(),
            previous: None,
            pending_key: None,
        }
    }

    fn write(
        context: FormatContext<'a, '_>,
        source: &'a str,
        kind: SourceKind,
        options: SyntaxOptions,
        final_line: bool,
    ) -> Result<Writer<'a>, Error> {
        let mut doc = DocBuilder::new(context, source, options);
        let result = parse_with(source, ParseOptions::JSONC, &mut doc);
        doc.finish(result, kind, final_line)
    }

    fn print(
        context: FormatContext<'a, '_>,
        source: &'a str,
        kind: SourceKind,
        syntax: SyntaxOptions,
        position: Option<Position<'a>>,
    ) -> Result<String, Error> {
        let layout = context.print_options();
        // Only the general printer accounts for tab stops in the original line.
        let writer = if position.is_some_and(|pos| pos.prefix.contains('\t')) {
            Self::write(context, source, kind, syntax, false)?
        } else {
            let mut tree = layout::Builder::new(context, source, syntax);
            let result = parse_with(source, ParseOptions::JSONC, &mut tree);
            let Some(doc) = tree.doc else {
                if let Err(error) = result {
                    if tree.nodes.is_empty() && missing_value_at_eof(source, error) {
                        return Ok(String::new());
                    }
                    return Err(error);
                }
                return Ok(printer::print(
                    &tree.nodes,
                    source,
                    layout,
                    syntax.bracket_spacing,
                    syntax.trailing_commas,
                    position,
                ));
            };
            doc.finish(result, kind, position.is_none())?
        };
        Ok(match position {
            Some(position) => writer
                .finish()
                .print_with_line_prefix(position.prefix, position.indent, layout)
                .expect("JSON documents contain no cursor markers"),
            None => writer.with_doc(|doc| doc.print_with_capacity(layout, source.len())),
        })
    }

    /// The next key, value or closing delimiter decides whether the comma is
    /// required. Keep adjacent comments until that decision is known.
    #[inline(always)]
    fn event(&mut self, event: Event, pending: &mut PendingSeparator) {
        use EventKind::*;

        if !pending.comments.is_empty() || matches!(event.kind, LineComment | BlockComment) {
            return self.commented(event, pending);
        }
        if !self.scopes.is_empty() && self.previous.is_some_and(|e| ends_value(e.kind)) {
            match event.kind {
                Comma => {
                    pending.comma = Some(event);
                    return;
                }
                ObjectEnd | ArrayEnd => {
                    pending.comma = None;
                    if self.options.trailing_commas {
                        self.writer.if_break(",");
                    }
                }
                _ => {
                    self.previous = pending.comma.take();
                    self.writer.text(",");
                }
            }
        }
        self.token(event);
    }

    // Keep the directive in the queue until the last token of the ignored
    // item. Ordinary events never need to inspect the suppression state.
    fn commented(&mut self, event: Event, pending: &mut PendingSeparator) {
        use EventKind::*;

        // Comments between a value and its comma belong to that value.
        // Only a leading comment can suppress the next item.
        if pending.comma.is_some() || self.previous.is_none_or(|e| !ends_value(e.kind)) {
            match pending.ignore.observe(self.source, event) {
                Action::Format => {}
                Action::Skip => return,
                Action::Verbatim(first) => return self.verbatim(first, event, pending),
            }
        }
        match event.kind {
            Comma => {
                pending.comma = Some(event);
                return;
            }
            LineComment | BlockComment => {
                if self.scopes.is_empty() && self.previous.is_some() {
                    return self.token(event);
                }
                pending.comments.push(event);
                return;
            }
            ObjectEnd | ArrayEnd => {
                pending.comma = None;
                if self
                    .previous
                    .is_some_and(|e| matches!(e.kind, ObjectStart | ArrayStart))
                {
                    self.writer.soft_line();
                    self.comments_only(&pending.comments);
                    pending.comments.clear();
                    let group = self.close_group(event.kind);
                    self.writer.soft_line();
                    self.writer.text(span_text(self.source, event.span));
                    self.writer.end_group(group);
                    self.previous = Some(event);
                    return;
                }
            }
            _ => {}
        }
        self.flush_comments(pending);
        self.token(event);
    }

    fn verbatim(&mut self, first: Event, last: Event, pending: &mut PendingSeparator) {
        let start = if let Some(key) = self.pending_key
            && let [comment] = pending.comments.as_slice()
            && ends_line_after(self.source, *comment, ':')
        {
            // The separator before the key is already written.
            self.pending_key = None;
            pending.comments.clear();
            key.span.start
        } else {
            self.flush_comments(pending);
            if let Some(previous) = self.previous {
                self.separator(previous, first);
            }
            first.span.start
        };
        self.previous = Some(last);
        if let Some(container) = self.scopes.last_mut() {
            container.items.push(None);
        }
        let text = span_text(self.source, (start..last.span.end).into());
        if text.contains('\r') {
            self.writer
                .text(text.replace("\r\n", "\n").replace('\r', "\n"));
        } else {
            self.writer.text(text);
        }
    }

    fn flush_comments(&mut self, pending: &mut PendingSeparator) {
        if self.previous.is_some_and(|e| ends_value(e.kind)) {
            self.finish_value(pending.comma.take(), &pending.comments);
            pending.comments.clear();
        } else {
            for comment in pending.comments.drain(..) {
                self.token(comment);
            }
        }
    }

    fn comments_only(&mut self, comments: &[Event]) {
        for (index, &comment) in comments.iter().enumerate() {
            if index != 0 {
                self.writer.hard_line();
                if has_blank_line(gap(self.source, comments[index - 1], comment)) {
                    self.writer.hard_line();
                }
            }
            if comment.kind == EventKind::LineComment {
                self.writer.break_parent();
            }
            write_token_text(&mut self.writer, self.source, comment);
        }
    }

    fn finish_value(&mut self, comma: Option<Event>, mut comments: &[Event]) {
        // Inline block comments belong to the value. Line comments and
        // comments on their own line follow the comma.
        while let Some((&comment, rest)) = comments.split_first() {
            if comment.kind != EventKind::BlockComment
                || (comma.is_some_and(|comma| comma.span.start < comment.span.start)
                    && !ends_line_after(self.source, comment, ','))
                || has_newline(gap(self.source, self.previous.unwrap(), comment))
            {
                break;
            }
            self.writer.space();
            write_token_text(&mut self.writer, self.source, comment);
            self.previous = Some(comment);
            comments = rest;
        }
        match comma {
            // Moving a separator before a line comment must not advance the
            // source cursor past the comment.
            Some(comma)
                if comments
                    .first()
                    .is_some_and(|c| c.span.start < comma.span.start) =>
            {
                self.writer.text(",")
            }
            Some(comma) => self.token(comma),
            None if self.options.trailing_commas => self.writer.if_break(","),
            None => {}
        }
        for &comment in comments {
            self.token(comment);
        }
    }

    fn token(&mut self, event: Event) {
        use EventKind::*;

        let previous = self.previous.replace(event);
        // Keep the key and colon until the value arrives. A comment on
        // either side of the colon ends the run of ordinary property text.
        if let Some(key) = self.pending_key {
            if event.kind == Colon {
                return;
            }
            self.pending_key = None;
            if !matches!(event.kind, LineComment | BlockComment) {
                return self.property(key, event);
            }
            self.writer.text(span_text(self.source, key.span));
            if previous.is_some_and(|e| e.kind == Colon) {
                self.writer.text(":");
            }
        }
        if matches!(event.kind, ObjectEnd | ArrayEnd) {
            let group = self.close_group(event.kind);
            self.separator(previous.unwrap(), event);
            self.writer.text(span_text(self.source, event.span));
            self.writer.end_group(group);
            return;
        }
        if let Some(previous) = previous {
            if event.kind == Comma {
                self.writer.text(",");
                return;
            }
            // The comment can extend past the print width without forcing a
            // preceding object or array onto multiple lines.
            if event.kind == LineComment
                && !matches!(previous.kind, ObjectStart | ArrayStart)
                && !has_newline(gap(self.source, previous, event))
            {
                self.writer.line_suffix(|writer| {
                    writer.space();
                    writer.text(span_text(self.source, event.span));
                });
                return;
            }
            self.separator(previous, event);
        }
        self.write_token(event);
    }

    // Only join text separated by a fixed space. Nested groups and numbers
    // that may need normalization still own their value instructions.
    fn property(&mut self, key: Event, value: Event) {
        use EventKind::*;

        if gap(self.source, key, value) != ": " {
            self.writer.text(span_text(self.source, key.span));
            self.writer.text(": ");
        } else if matches!(value.kind, String | Integer | True | False | Null) {
            self.scopes.last_mut().unwrap().items.push(None);
            self.writer.text(span_text(
                self.source,
                (key.span.start..value.span.end).into(),
            ));
            return;
        } else {
            self.writer.text(span_text(
                self.source,
                (key.span.start..value.span.start).into(),
            ));
        }
        self.write_token(value);
    }

    fn write_token(&mut self, event: Event) {
        use EventKind::*;

        match event.kind {
            Key => self.pending_key = Some(event),
            ObjectStart | ArrayStart => {
                self.open_group(event.kind == ObjectStart);
            }
            _ => {
                if ends_value(event.kind)
                    && let Some(container) = self.scopes.last_mut()
                {
                    container.items.push(None);
                }
                write_token_text(&mut self.writer, self.source, event);
            }
        }
    }

    fn open_group(&mut self, object: bool) {
        let group = self.writer.begin_group(GroupRequest::Auto, None);
        self.writer.text(if object { "{" } else { "[" });
        let indent = self.writer.begin_indent();
        self.scopes.push(Container {
            group,
            indent,
            items: Items::default(),
        });
    }

    fn close_group(&mut self, kind: EventKind) -> GroupScope {
        use EventKind::*;
        let container = self
            .scopes
            .pop()
            .expect("parser matched a closing delimiter");
        // Keep rows of a matrix on separate lines even when it fits.
        if kind == ArrayEnd && container.items.is_matrix() {
            self.writer.break_parent();
        }
        if let Some(parent) = self.scopes.last_mut() {
            parent
                .items
                .push((container.items.count > 1).then_some(kind));
        }
        self.writer.end_indent(container.indent);
        container.group
    }

    fn group_edge(&mut self, object: bool) {
        if object && self.options.bracket_spacing {
            self.writer.line();
        } else {
            self.writer.soft_line();
        }
    }

    fn blank_line(&mut self, array_item: bool) {
        // Ordinary array separators preserve blank lines only when the array breaks.
        if array_item {
            self.writer.line();
            self.writer.soft_line();
        } else {
            self.writer.hard_line();
            self.writer.hard_line();
        }
    }

    /// Decide spacing once per gap. The opening gap belongs to the inner
    /// indentation and the closing gap to the outer one.
    fn separator(&mut self, previous: Event, next: Event) {
        use EventKind::*;

        let gap = || gap(self.source, previous, next);
        let newline = || has_newline(gap());
        match (previous.kind, next.kind) {
            (ObjectStart, ObjectEnd) | (ArrayStart, ArrayEnd) => {}
            (LineComment | BlockComment, _) | (_, LineComment | BlockComment) => {
                self.comment_separator(previous, next);
            }
            // Keep objects that the author opened over multiple lines expanded.
            (ObjectStart, _) if self.options.preserve_object_breaks && newline() => {
                self.writer.hard_line()
            }
            (ObjectStart, _) | (_, ObjectEnd) => self.group_edge(true),
            (ArrayStart, _) | (_, ArrayEnd) => self.group_edge(false),
            (_, Colon) => {}
            (Comma, _) if has_blank_line(gap()) => self.blank_line(next.kind != Key),
            (Comma, _) => self.writer.line(),
            _ => self.writer.space(),
        }
    }

    fn comment_separator(&mut self, previous: Event, next: Event) {
        use EventKind::*;

        let text = gap(self.source, previous, next);
        let closing = matches!(next.kind, ObjectEnd | ArrayEnd);
        if previous.kind == LineComment {
            self.writer.hard_line();
            // A comma moved before the comment still occupied its own
            // source line. Count only blank lines after the original comma.
            if !closing && has_blank_line(text.split_once(',').map_or(text, |(_, after)| after)) {
                self.writer.hard_line();
            }
            return;
        }
        if closing {
            return self.group_edge(next.kind == ObjectEnd);
        }
        if (matches!(previous.kind, Comma | BlockComment) || ends_value(previous.kind))
            && next.kind != Colon
            && has_blank_line(text)
        {
            return self.blank_line(false);
        }
        match (previous.kind, next.kind) {
            (ArrayStart, BlockComment) => self.writer.soft_line(),
            (Comma, BlockComment) => self.writer.line(),
            (BlockComment, _) if ends_line_after(self.source, previous, '[') => self.writer.space(),
            _ if has_newline(text) => self.writer.hard_line(),
            (ObjectStart, _) => self.group_edge(true),
            (ArrayStart, _) => self.group_edge(false),
            (_, Colon) => {}
            _ => self.writer.space(),
        }
    }
}

fn gap(source: &str, previous: Event, next: Event) -> &str {
    span_text(source, (previous.span.end..next.span.start).into())
}

fn ends_line_after(source: &str, comment: Event, punctuation: char) -> bool {
    source[..comment.span.start as usize]
        .trim_end_matches([' ', '\t'])
        .ends_with(punctuation)
        && source[comment.span.end as usize..]
            .trim_start_matches([' ', '\t'])
            .starts_with(['\r', '\n'])
}

fn write_token_text<'a>(writer: &mut Writer<'a>, source: &'a str, event: Event) {
    let text = span_text(source, event.span);
    match event.kind {
        EventKind::Number => writer.text(format_number(text)),
        EventKind::BlockComment => writer.literal_text(text),
        _ => writer.text(text),
    }
}

fn ends_value(kind: EventKind) -> bool {
    use EventKind::*;

    matches!(
        kind,
        ObjectEnd | ArrayEnd | String | Integer | Number | True | False | Null
    )
}

fn has_newline(gap: &str) -> bool {
    gap.bytes().any(|b| matches!(b, b'\r' | b'\n'))
}

fn has_blank_line(gap: &str) -> bool {
    if gap.len() < 2 {
        return false;
    }
    let mut bytes = gap.as_bytes().iter();
    let Some(&first) = bytes.find(|&&b| matches!(b, b'\r' | b'\n')) else {
        return false;
    };
    if first == b'\r' && bytes.as_slice().first() == Some(&b'\n') {
        bytes.next();
    }
    bytes.any(|&b| matches!(b, b'\r' | b'\n'))
}
