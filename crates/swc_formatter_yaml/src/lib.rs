//! Prettier-compatible YAML layout built from source-backed parser events.

#![deny(clippy::all)]
#![deny(unused)]

mod collection;
mod mapping;
mod scalar;
mod syntax;

use std::fmt;

pub use swc_next_formatter_core::ProseWrap;
use swc_next_formatter_core::{Doc, PrintOptions, Writer};
use swc_next_formatter_host::{DocumentProducer, FormatContext, FormatSession};
use swc_next_yaml_parser::{CollectionStyle, EventKind as Kind, Span, bom_len, span_text};

use syntax::Node;

/// Options independent of the shared document layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxOptions {
    /// Prefer single quotes when doing so doesn't introduce extra escapes.
    pub single_quote: bool,
    /// Separate flow mappings from their braces with spaces in flat layout.
    pub bracket_spacing: bool,
    /// Print a comma after the last entry of expanded flow collections.
    pub trailing_commas: bool,
    /// Wrapping of inline scalars and folded blocks.
    pub prose_wrap: ProseWrap,
}

impl Default for SyntaxOptions {
    fn default() -> Self {
        Self {
            single_quote: false,
            bracket_spacing: true,
            trailing_commas: true,
            prose_wrap: ProseWrap::Preserve,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FormatOptions {
    pub layout: PrintOptions,
    pub syntax: SyntaxOptions,
    /// Only format streams starting with a format pragma.
    pub require_pragma: bool,
    /// Insert a format pragma when the stream has none.
    pub insert_pragma: bool,
}

/// A parser recovery or unsupported structure that prevents safe printing.
#[derive(Debug, Clone, Copy)]
pub struct Error {
    pub span: Span,
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.span.start)
    }
}

impl std::error::Error for Error {}

/// Format a complete stream, including all documents and the original BOM.
/// The event parser is tolerant. Successful formatting is not YAML validation.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    let (bom, content) = source.split_at(bom_len(source));
    let has_pragma = content
        .trim_start()
        .lines()
        .next()
        .and_then(|line| line.strip_prefix('#'))
        .is_some_and(|pragma| matches!(pragma.trim(), "@prettier" | "@format"));
    if options.require_pragma && !has_pragma {
        return Ok(source.to_owned());
    }
    let session = FormatSession::new(options.layout);
    let writer = YamlDocumentProducer.write(session.context(), source, options.syntax)?;
    // Leave room for a final newline and modest growth from normalized spacing.
    let capacity = source.len().saturating_add(source.len() / 16 + 1);
    let mut output = writer.with_doc(|doc| doc.print_with_capacity(options.layout, capacity));
    if options.insert_pragma && !has_pragma {
        let mut prefix = Writer::new(session.allocator());
        prefix.text("# @format");
        prefix.hard_line();
        prefix.hard_line();
        prefix.with_doc(|doc| output.insert_str(0, &doc.print(options.layout)));
    }
    if !bom.is_empty() {
        output.insert_str(0, bom);
    }
    Ok(output)
}

/// Produce a reusable layout document without the file-leading BOM.
#[derive(Clone, Copy, Debug, Default)]
pub struct YamlDocumentProducer;

impl YamlDocumentProducer {
    /// Build instructions for immediate printing or encoding with [`Writer::with_doc`].
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        if source.len() > u32::MAX as usize {
            return Err(Error {
                span: (0..0).into(),
                message: "YAML source exceeds u32::MAX bytes",
            });
        }
        let original = source;
        let source = if source.contains('\r') {
            context
                .allocator()
                .alloc_str(&source.replace("\r\n", "\n").replace('\r', "\n"))
        } else {
            source
        };
        Formatter::write(context, source, options).map_err(|mut error| {
            if source.len() != original.len() {
                error.span.start = original_offset(original, error.span.start);
                error.span.end = original_offset(original, error.span.end);
            }
            error
        })
    }
}

impl DocumentProducer for YamlDocumentProducer {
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

// Only CRLF normalization changes byte offsets. Map errors back to the input.
fn original_offset(original: &str, offset: u32) -> u32 {
    let mut end = offset as usize;
    for (i, _) in original.match_indices("\r\n") {
        if i >= end {
            break;
        }
        end += 1;
    }
    end as u32
}

struct Formatter<'a> {
    tree: syntax::Tree,
    source: &'a str,
    options: SyntaxOptions,
    width: usize,
}

type ResultDoc = Result<(), Error>;

// Only column zero gives these tokens document-marker semantics.
fn starts_document_marker(text: &str) -> bool {
    matches!(
        text.as_bytes(),
        [b'-', b'-', b'-', ..] | [b'.', b'.', b'.', ..]
    ) && text.as_bytes().get(3).is_none_or(u8::is_ascii_whitespace)
}

impl<'a> Formatter<'a> {
    fn write(
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let formatter = Self {
            tree: syntax::parse(source)?,
            source,
            options,
            // Block structure requires at least one space, even with tabWidth 0.
            width: usize::from(context.print_options().indent_width.value()).max(1),
        };
        let mut writer = Writer::new(context.allocator());
        // Estimate one token and one spacing instruction per node. Long
        // scalar text is borrowed, so its byte length is a poor size hint.
        writer.reserve_instructions(formatter.tree.len().saturating_mul(2));
        formatter.stream(&mut writer, &formatter.tree.roots)?;
        Ok(writer)
    }

    fn text(&self, node: &Node) -> &'a str {
        span_text(self.source, node.span)
    }

    fn same_line(&self, left: &Node, right: &Node) -> bool {
        left.span.end >= right.line_start()
    }

    fn blank_line(&self, left: &Node, right: &Node) -> bool {
        // Columns are byte offsets in the LF-normalized input. Usually the
        // preceding node ends immediately before the last line break.
        let start = right.line_start();
        start.saturating_sub(left.span.end) > 1
            && self.source.as_bytes()[left.span.end as usize..start as usize - 1].contains(&b'\n')
    }

    fn ignore(&self, node: &Node) -> bool {
        node.kind == Kind::Comment && self.text(node)[1..].trim() == "prettier-ignore"
    }

    // A trailing comment does not participate in the value's width probe.
    fn trailing_comment(&self, w: &mut Writer<'a>, node: &Node) {
        w.line_suffix(|w| {
            w.space();
            w.text(self.text(node));
        });
    }

    fn verbatim(&self, w: &mut Writer<'a>, nodes: &[Node]) {
        let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
            return;
        };
        let text = span_text(self.source, first.span.start..last.span.end);
        // Delimiters already bound a complete flow collection. Leave its
        // interior untouched, including the original line indentation.
        if nodes.len() == 1
            && matches!(
                first.kind,
                Kind::CollectionStart {
                    style: CollectionStyle::Flow,
                    ..
                }
            )
        {
            w.literal_text(text);
            return;
        }
        // The layout supplies the first line's indentation. Move subsequent
        // lines with it, keeping any extra indentation and scalar whitespace.
        let mut lines = text.split('\n');
        w.text(lines.next().unwrap());
        for line in lines {
            let indent = line
                .bytes()
                .take(first.column as usize)
                .take_while(|&b| b == b' ')
                .count();
            let content = &line[indent..];
            if content.is_empty() {
                w.literal_line();
            } else {
                w.literal_line_with_indent();
                w.text(content);
            }
        }
    }

    fn stream(&self, w: &mut Writer<'a>, nodes: &[Node]) -> ResultDoc {
        let mut ignored = false;
        let mut i = 0;
        let mut kept_block = None;
        let last_directive = nodes.iter().rposition(|n| n.kind == Kind::Directive);
        while let Some(node) = nodes.get(i) {
            let start = i;
            i += 1;
            if start != 0 {
                let prev = &nodes[start - 1];
                if node.kind == Kind::Comment && self.same_line(prev, node) {
                    self.trailing_comment(w, node);
                    continue;
                }
                self.newline(w, prev);
                if self.blank_line(prev, node) {
                    self.stream_blank_line(w, nodes, start, last_directive);
                }
            }
            match node.kind {
                Kind::Directive => w.text(
                    self.text(node)
                        .split_ascii_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
                Kind::DocumentStart => {
                    kept_block = None;
                    w.text("---");
                }
                Kind::DocumentEnd => i = self.document_end(w, nodes, start),
                Kind::Comment => {
                    w.text(self.text(node));
                    ignored = self.ignore(node);
                }
                _ => {
                    if node.property() {
                        while nodes
                            .get(i)
                            .is_some_and(|n| n.property() || n.kind == Kind::Comment)
                        {
                            i += 1;
                        }
                        if nodes.get(i).is_some_and(Node::content) {
                            i += 1;
                        }
                    }
                    let content = &nodes[i - 1];
                    let last = self.tree.last_content(content);
                    kept_block = (last.kind == Kind::BlockHeader
                        && self.block_header(last).contains('+'))
                    .then_some(last);
                    let write = |w: &mut Writer<'a>| {
                        let value = &nodes[start..i];
                        if ignored {
                            self.verbatim(w, value);
                            Ok(())
                        } else {
                            self.value_inner(w, value, collection::ValuePosition::Root)
                        }
                    };
                    // Tags and anchors can precede a scalar whose continuation
                    // lines would otherwise look like document markers.
                    if matches!(content.kind, Kind::Scalar(_))
                        && self.needs_indent(self.text(content))
                    {
                        w.space();
                        w.align(1, write)?;
                    } else {
                        write(w)?;
                    }
                    ignored = false;
                }
            }
        }
        if let Some(last) = nodes.last() {
            self.finish_stream(w, last, kept_block);
        }
        Ok(())
    }

    fn finish_stream(&self, w: &mut Writer<'a>, last: &Node, kept_block: Option<&Node>) {
        if let Some(block) = kept_block {
            let body = self.tree.children(block).last();
            if block.span.end != last.span.end || body.is_none_or(|n| n.span.is_empty()) {
                return;
            }
        }
        // A file ends with one layout line. A host may replace it with its
        // own separator, leaving the scalar's internal line breaks intact.
        if self.preserve_spaces(last) {
            w.literal_line();
        } else {
            // An empty scalar line must not retain the block's indentation
            // when the final layout line is removed.
            if kept_block.is_some() {
                w.trim();
            }
            w.hard_line();
        }
        if kept_block.is_none() && self.ends_with_comment(last) && self.trailing_blank_line(last) {
            w.hard_line();
        }
    }

    // Only comments at EOF move before the end marker. A same-line
    // comment stays on the marker, even if other comments move.
    fn document_end(&self, w: &mut Writer<'a>, nodes: &[Node], i: usize) -> usize {
        let marker = &nodes[i];
        let prev = nodes[..i].last();
        let tail = &nodes[i + 1..];
        let tail = if tail.iter().all(|n| n.kind == Kind::Comment) {
            tail
        } else {
            &[]
        };
        let inline = tail.first().filter(|c| self.same_line(marker, c));
        let comments = &tail[usize::from(inline.is_some())..];
        if let Some((first, rest)) = comments.split_first() {
            if prev.is_some_and(|n| {
                n.block()
                    && (self.separate_end_comments(n)
                        || self.blank_line(inline.unwrap_or(marker), first))
            }) {
                w.hard_line();
            }
            let mut before = first;
            w.text(self.text(first));
            for comment in rest {
                w.hard_line();
                if self.blank_line(before, comment) {
                    w.hard_line();
                }
                w.text(self.text(comment));
                before = comment;
            }
            w.hard_line();
            if prev.is_some_and(Node::block) && self.trailing_blank_line(before) {
                w.hard_line();
            }
        } else if prev.is_none_or(|n| n.kind == Kind::DocumentEnd) {
            // An empty implicit document still has a body line.
            w.hard_line();
        }
        w.text("...");
        if let Some(comment) = inline {
            w.space();
            w.text(self.text(comment));
        }
        i + 1 + tail.len()
    }

    fn needs_indent(&self, text: &str) -> bool {
        // At column zero a recovered plain scalar could become a directive.
        if text.starts_with('%') {
            return true;
        }
        if self.options.prose_wrap == ProseWrap::Always {
            text.split_ascii_whitespace().any(starts_document_marker)
        } else {
            text.lines()
                .any(|line| starts_document_marker(line.trim_start()))
        }
    }

    fn ends_with_comment(&self, node: &Node) -> bool {
        node.block()
            && matches!(self.tree.children(node), [.., prev, last]
                if last.kind == Kind::Comment && (last.column <= node.column || self.same_line(prev, last)))
    }

    fn trailing_blank_line(&self, node: &Node) -> bool {
        self.source[node.span.end as usize..].contains("\n\n")
    }

    // A block scalar owns its trailing newlines when '+' is present.
    // Otherwise leave a gap before the document's closing comments.
    fn separate_end_comments(&self, node: &Node) -> bool {
        let last = self.tree.last_content(node);
        last.kind == Kind::BlockHeader
            && last.span.end == node.span.end
            && !self.block_header(last).contains('+')
    }

    fn stream_blank_line(
        &self,
        w: &mut Writer<'a>,
        nodes: &[Node],
        i: usize,
        last_directive: Option<usize>,
    ) {
        let prev = &nodes[i - 1];
        let next = &nodes[i];
        match prev.kind {
            Kind::DocumentStart | Kind::DocumentEnd => return,
            Kind::Directive => {
                // A lone directive's soft line stays flat. The last directive
                // in the stream has no following directive to separate.
                if last_directive == Some(i - 1)
                    || next.kind == Kind::DocumentStart
                        && !matches!(&nodes[..i - 1], [.., n] if n.kind == Kind::Directive || n.kind == Kind::Comment)
                {
                    return;
                }
            }
            Kind::Scalar(_) if next.kind == Kind::Comment => {
                // A detached comment before the next document heads that
                // document, so explicitly terminate this scalar first.
                if nodes[i..]
                    .iter()
                    .find(|n| n.kind != Kind::Comment)
                    .is_some_and(|n| n.kind == Kind::DocumentStart)
                {
                    w.text("...");
                    w.hard_line();
                }
                return;
            }
            Kind::Comment => {}
            _ if self.ends_with_comment(prev) => {}
            _ if next.kind == Kind::DocumentEnd => return,
            _ if next.kind == Kind::DocumentStart => {
                // Only a multi-entry block expands the final soft line.
                let Kind::CollectionStart {
                    kind,
                    style: CollectionStyle::Block,
                } = prev.kind
                else {
                    return;
                };
                if self.block_entry_end(prev, kind, 0) == self.tree.children(prev).len() {
                    return;
                }
            }
            _ => {}
        }
        w.hard_line();
    }

    fn preserve_spaces(&self, prev: &Node) -> bool {
        let prefix = &self.source[..prev.span.end as usize];
        if !matches!(prefix.as_bytes().last(), Some(b' ' | b'\t')) {
            return false;
        }
        let block = self.tree.last_content(prev);
        if block.span.end != prev.span.end || block.kind != Kind::BlockHeader {
            return false;
        }
        // Whitespace within the indentation is not scalar content.
        let Some(Kind::BlockBody(body)) = self.tree.children(block).last().map(|n| n.kind) else {
            return false;
        };
        prefix.rsplit('\n').next().unwrap().len() > body.content_indent as usize
    }

    fn newline(&self, w: &mut Writer<'a>, prev: &Node) {
        if self.preserve_spaces(prev) {
            w.literal_line_with_indent();
        } else {
            w.hard_line();
        }
    }
}
