//! Format JSON and JSONC with [`format()`] or [`format_range`]. Choose a
//! [`SourceKind`] before parsing because the file kind controls both accepted
//! syntax and output. Use [`JsonDocumentProducer`] for an unprinted document.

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
    self as parser, ErrorKind, Event, EventKind, ParseOptions, Sink, events, span_text,
};

use ignore::{Action, Ignore};
use numeric_array::NumericPrefix;
use range::Position;
pub use range::{FormatRangeError, format_range};

/// Selects the JSON grammar and formatting conventions for a source.
/// Both stringify variants use strict JSON. Only a package manifest is
/// eligible for field sorting.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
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
    /// Match the basename before the extension, ignoring ASCII case.
    /// Only `package.json` is eligible for sorting. The stringify layout
    /// also applies to `package-lock.json`, `composer.json` and files ending
    /// in `.importmap`.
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
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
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

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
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
    let producer = JsonDocumentProducer::new(kind);
    let mut output = producer.print(&session, source, options.syntax, None)?;
    if source.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    Ok(output)
}

// All formatting paths require valid tokens, including the unselected
// suffix of a range. Keep the diagnostic check in the parser's event loop.
fn parse_tokens(source: &str, options: ParseOptions, mut sink: impl Sink) -> Result<(), Error> {
    parser::parse(
        source,
        options,
        events(
            #[inline(always)]
            |event| {
                if let EventKind::Error(kind) = event.kind {
                    return Err(Error {
                        kind,
                        span: event.span,
                    });
                }
                sink.event(event);
                Ok(())
            },
        ),
    )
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
    /// Select the same grammar and layout rules for whole files and selections.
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
        session: &'a FormatSession,
        source: &'a str,
        syntax: SyntaxOptions,
        position: Option<Position<'a>>,
    ) -> Result<String, Error> {
        match self.kind {
            SourceKind::Json | SourceKind::Jsonc => {
                Formatter::print(session, source, self.kind, self.syntax(syntax), position)
            }
            SourceKind::JsonStringify | SourceKind::PackageJson => stringify::print(
                source,
                self.sort_package_json(syntax),
                session.print_options(),
            ),
        }
    }

    /// Write layout instructions in source order, stopping on the first error.
    /// An enclosing document supplies the final line break for embedded JSON.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let final_line = !context.is_embedded();
        match self.kind {
            SourceKind::Json | SourceKind::Jsonc => {
                Formatter::write(context, source, self.kind, self.syntax(options), final_line)
            }
            SourceKind::JsonStringify | SourceKind::PackageJson => {
                let mut writer =
                    stringify::write(context, source, self.sort_package_json(options))?;
                if final_line {
                    writer.hard_line();
                }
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
    value_indent: Option<IndentScope>,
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
    fn finish_numeric_prefix(&mut self, event: Event) {
        use EventKind::*;
        let Self {
            formatter,
            prefix,
            separator: pending,
        } = self;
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
    // Collect numeric items in the parser loop. Only the first event
    // outside the prefix needs to decide between a fill and normal items.
    #[inline(always)]
    fn event(&mut self, event: Event) {
        if self
            .formatter
            .previous
            .is_some_and(|e| e.kind == EventKind::ArrayStart)
            && self.separator.comments.is_empty()
        {
            if !self.prefix.try_push(self.formatter.source, event) {
                self.finish_numeric_prefix(event);
            }
            return;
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
        let result = parse_tokens(source, ParseOptions::JSONC, &mut doc);
        doc.finish(result, kind, final_line)
    }

    fn print(
        session: &'a FormatSession,
        source: &'a str,
        kind: SourceKind,
        syntax: SyntaxOptions,
        position: Option<Position<'a>>,
    ) -> Result<String, Error> {
        let layout = session.print_options();
        let mut tree = layout::Builder::new(session.context(), source, syntax);
        let result = parse_tokens(source, ParseOptions::JSONC, &mut tree);
        let Some(doc) = tree.take_doc() else {
            if let Err(error) = result {
                if tree.nodes.is_empty() && missing_value_at_eof(source, error) {
                    return Ok(String::new());
                }
                return Err(error);
            }
            return Ok(printer::print(
                &tree.nodes,
                &tree.comments,
                source,
                layout,
                syntax.bracket_spacing,
                syntax.trailing_commas,
                position,
            ));
        };
        let writer = doc.finish(result, kind, position.is_none())?;
        Ok(match position {
            Some(position) => {
                writer
                    .finish()
                    .print_with_line_prefix(position.prefix, position.indent, layout)
            }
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
        if !self.scopes.is_empty()
            && let Some(previous) = self.previous
            && ends_value(previous.kind)
        {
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
                    let comma = pending.comma.take().unwrap();
                    self.writer.text(",");
                    let before = if event.kind == Key { previous } else { comma };
                    self.item_separator(gap(self.source, before, event), event.kind != Key);
                    self.previous = Some(event);
                    return self.write_token(event);
                }
            }
        }
        self.token(event);
    }

    // Keep the directive in the queue until the last token of the ignored
    // item. Ordinary events never need to inspect the suppression state.
    #[cold]
    fn commented(&mut self, event: Event, pending: &mut PendingSeparator) {
        use EventKind::*;

        // Comments between a value and its comma belong to that value.
        // Only a leading comment can suppress the next item.
        if pending.comma.is_some() || self.previous.is_none_or(|e| !ends_value(e.kind)) {
            match pending.ignore.observe(self.source, event) {
                Action::Format => {}
                Action::Skip => return,
                Action::Verbatim(target) => return self.verbatim(target, event, pending),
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
                    self.close_group(event.kind, |f| f.writer.soft_line());
                    self.previous = Some(event);
                    return;
                }
            }
            _ => {}
        }
        let indent = self.flush_comments(pending, event, event.span.start);
        self.token(event);
        if let Some(indent) = indent {
            // A container's value ends only after its matching delimiter.
            if matches!(event.kind, ArrayStart | ObjectStart) {
                self.scopes.last_mut().unwrap().value_indent = Some(indent);
            } else {
                self.writer.end_indent(indent);
            }
        }
    }

    fn property_prefix(
        &mut self,
        key: Event,
        colon: Event,
        comments: &[Event],
        value: Event,
        leading_limit: u32,
    ) -> Option<IndentScope> {
        let mut breaks = comments
            .iter()
            .enumerate()
            .filter(|&(_, &comment)| ends_line(self.source, comment));
        // A comment ending the key's line can move above the property only
        // if the entire line precedes any directive protecting the value.
        let (leading, own_line) = match breaks.next() {
            Some((index, comment))
                if comment.span.end <= leading_limit
                    && !has_newline(gap(self.source, colon, comments[0])) =>
            {
                (index + 1, breaks.next().is_some())
            }
            Some(_) => (0, true),
            None => (0, false),
        };
        let (leading, comments) = comments.split_at(leading);
        if let Some(&last) = leading.last() {
            self.write_comments(leading);
            self.writer.hard_line();
            let next = comments.first().copied().unwrap_or(value);
            if has_blank_line(gap(self.source, last, next)) {
                self.writer.hard_line();
            }
        }
        self.writer.text(span_text(self.source, key.span));
        self.writer.text(":");
        let indent = if own_line {
            let indent = self.writer.begin_indent();
            self.writer.hard_line();
            Some(indent)
        } else {
            self.writer.space();
            None
        };
        if let Some(&last) = comments.last() {
            self.write_comments(comments);
            self.comment_separator(last, value);
        }
        indent
    }

    fn write_comments(&mut self, comments: &[Event]) {
        for (index, &comment) in comments.iter().enumerate() {
            if index != 0 {
                self.comment_separator(comments[index - 1], comment);
            }
            write_token_text(&mut self.writer, self.source, comment);
        }
    }

    fn verbatim(&mut self, target: ignore::Target, last: Event, pending: &mut PendingSeparator) {
        let first = target.first;
        let (start, indent) = if let Some(key) = self.pending_key
            && let [comment] = pending.comments.as_slice()
            && ends_line_after(self.source, *comment, ':')
        {
            // The separator before the key is already written.
            self.pending_key = None;
            pending.comments.clear();
            (key.span.start, None)
        } else {
            let indent = self.flush_comments(pending, first, target.directive);
            if let Some(previous) = self.previous {
                self.separator(previous, first);
            }
            (first.span.start, indent)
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
        if let Some(indent) = indent {
            self.writer.end_indent(indent);
        }
    }

    fn flush_comments(
        &mut self,
        pending: &mut PendingSeparator,
        next: Event,
        leading_limit: u32,
    ) -> Option<IndentScope> {
        if let Some(colon) = self.previous
            && colon.kind == EventKind::Colon
            && let Some(key) = self.pending_key.take()
        {
            let indent = self.property_prefix(key, colon, &pending.comments, next, leading_limit);
            pending.comments.clear();
            // The property prefix already includes the separator before the value.
            self.previous = None;
            return indent;
        }
        if self.previous.is_some_and(|e| ends_value(e.kind)) {
            self.finish_value(pending.comma.take(), &pending.comments);
            pending.comments.clear();
        } else {
            for comment in pending.comments.drain(..) {
                self.token(comment);
            }
        }
        None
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
            Some(mut comma) => {
                // A block moved before its comma has already consumed its source
                // lines. Only the gap after both can contain a blank line.
                comma.span.end = comma.span.end.max(self.previous.unwrap().span.end);
                self.token(comma);
            }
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
            self.close_group(event.kind, |f| f.separator(previous.unwrap(), event));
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
        if gap(self.source, key, value) != b": " {
            self.writer.text(span_text(self.source, key.span));
            self.writer.text(": ");
        } else if is_verbatim_scalar(value.kind) {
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
            value_indent: None,
            items: Items::default(),
        });
    }

    fn close_group(&mut self, kind: EventKind, edge: impl FnOnce(&mut Self)) {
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
        edge(self);
        self.writer.text(if kind == ObjectEnd { "}" } else { "]" });
        self.writer.end_group(container.group);
        if let Some(indent) = container.value_indent {
            self.writer.end_indent(indent);
        }
    }

    fn group_edge(&mut self, object: bool) {
        if object && self.options.bracket_spacing {
            self.writer.line();
        } else {
            self.writer.soft_line();
        }
    }

    fn item_separator(&mut self, gap: &[u8], array_item: bool) {
        if has_blank_line(gap) {
            self.blank_line(array_item);
        } else {
            self.writer.line();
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
            (Comma, _) => self.item_separator(gap(), next.kind != Key),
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
            if !closing
                && has_blank_line(text.splitn(2, |&byte| byte == b',').nth(1).unwrap_or(text))
            {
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

fn gap(source: &str, previous: Event, next: Event) -> &[u8] {
    &source.as_bytes()[previous.span.end as usize..next.span.start as usize]
}

fn ends_line_after(source: &str, comment: Event, punctuation: char) -> bool {
    source[..comment.span.start as usize]
        .trim_end_matches([' ', '\t'])
        .ends_with(punctuation)
        && ends_line(source, comment)
}

fn ends_line(source: &str, comment: Event) -> bool {
    starts_with_line_break(&source.as_bytes()[comment.span.end as usize..])
}

fn starts_with_line_break(bytes: &[u8]) -> bool {
    for &byte in bytes {
        match byte {
            b' ' | b'\t' => continue,
            b'\r' | b'\n' => return true,
            _ => return false,
        }
    }
    false
}

fn write_token_text<'a>(writer: &mut Writer<'a>, source: &'a str, event: Event) {
    let text = span_text(source, event.span);
    match event.kind {
        EventKind::Number => writer.text(format_number(text)),
        EventKind::BlockComment => {
            let Some(end) = memchr::memchr2(b'\n', b'\r', text.as_bytes()) else {
                return writer.text(text);
            };
            write_multiline_comment(writer, text, end);
        }
        _ => writer.text(text),
    }
}

// Keep multiline layout out of the path shared by all commented JSON tokens.
#[inline(never)]
fn write_multiline_comment<'a>(writer: &mut Writer<'a>, text: &'a str, first_end: usize) {
    let (first, mut rest) = text.split_at(first_end);
    let whitespace = |ch: char| ch == '\u{feff}' || (ch.is_whitespace() && ch != '\u{85}');
    let skip_newline = |s: &'a str| &s[1 + usize::from(s.starts_with("\r\n"))..];
    // Reuse the first match. Each continuation starts at its preceding CR, LF or CRLF.
    let lines = std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let tail = skip_newline(rest);
        let end = memchr::memchr2(b'\n', b'\r', tail.as_bytes()).unwrap_or(tail.len());
        let (line, next) = tail.split_at(end);
        rest = next;
        let mut line = line.trim_ascii_start();
        if !line.starts_with('*') {
            // Vertical tabs and non-ASCII whitespace use the full JSON predicate.
            line = line.trim_start_matches(whitespace);
        }
        Some(line.starts_with('*').then_some(line))
    });

    let doc = first.starts_with("/**") && !first.starts_with("/***");
    let mut hard_break = false;
    let aligned = writer.try_write_sequence(
        lines,
        4, // Break, space, content and optional trailing spaces.
        |writer| {
            writer.line_suffix_boundary();
            writer.text(first.trim_end_matches(whitespace));
        },
        |writer, line| {
            if hard_break {
                writer.literal_line_with_indent();
            } else {
                writer.hard_line();
            }
            writer.space();
            let content = line.trim_end_matches(whitespace);
            writer.text(content);
            // Two trailing spaces mark a Markdown hard break in a doc comment.
            hard_break = doc && content != "*" && line.ends_with("  ");
            if hard_break {
                writer.text("  ");
            }
        },
    );
    if !aligned {
        writer.text(first);
        writer.literal_line();
        writer.literal_text(skip_newline(rest));
    }
}

// Joining a scalar to adjacent text requires its entire source spelling.
// A normalized number can borrow only a prefix of the original token.
fn is_verbatim_scalar(kind: EventKind) -> bool {
    use EventKind::*;

    matches!(kind, String | Integer | True | False | Null)
}

fn ends_value(kind: EventKind) -> bool {
    use EventKind::*;

    matches!(
        kind,
        ObjectEnd | ArrayEnd | String | Integer | Number | True | False | Null
    )
}

fn has_newline(gap: &[u8]) -> bool {
    gap.iter().any(|&b| matches!(b, b'\r' | b'\n'))
}

fn has_blank_line(gap: &[u8]) -> bool {
    if gap.len() < 2 {
        return false;
    }
    let mut bytes = gap.iter();
    let Some(&first) = bytes.find(|&&b| matches!(b, b'\r' | b'\n')) else {
        return false;
    };
    if first == b'\r' && bytes.as_slice().first() == Some(&b'\n') {
        bytes.next();
    }
    starts_with_line_break(bytes.as_slice())
}
