//! Format YAML streams with [`format()`] or [`format_range`]. Use
//! [`YamlDocumentProducer`] to embed YAML in another document. Indentation
//! uses spaces even in a tab-indented host. Tabs in scalar content are data.
//!
//! ```
//! use swc_next_formatter_yaml::format;
//!
//! let output = format("items:  [tea,coffee]", Default::default())?;
//! assert_eq!(output, "items: [tea, coffee]\n");
//! # Ok::<(), swc_next_formatter_yaml::Error>(())
//! ```

#![deny(clippy::all)]
#![deny(unused)]

mod collection;
mod lines;
mod mapping;
mod range;
mod scalar;
mod syntax;

use std::fmt;

pub use swc_next_formatter_core::ProseWrap;
use swc_next_formatter_core::{Doc, PrintOptions, Writer};
use swc_next_formatter_host::{DocumentProducer, FormatContext, FormatSession};
use swc_next_yaml_parser::{CollectionStyle, EventKind as Kind, Span, span_text};

use lines::{last_line_start, split_lines, strip_line_break};
pub use range::{FormatRangeError, format_range};
use syntax::Node;

/// Options independent of the shared document layout.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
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

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    pub layout: PrintOptions,
    pub syntax: SyntaxOptions,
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
    let session = FormatSession::new(options.layout);
    let writer = YamlDocumentProducer.write(session.context(), source, options.syntax)?;
    // Leave room for a final newline and modest growth from normalized spacing.
    let capacity = source.len().saturating_add(source.len() / 16 + 1);
    let mut output = writer.with_doc(|doc| doc.print_with_capacity(options.layout, capacity));
    if source.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    Ok(output)
}

/// Produce a layout document without the file-leading BOM.
/// The document records YAML's indentation constraints. The printer resolves
/// indentation levels using the configured width.
/// An enclosing document supplies the final line break for embedded streams.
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
        let formatter = Formatter::new(context, source, options)?;
        let mut writer = Writer::new(context.allocator());
        // Estimate one token and one spacing instruction per node. Nonempty
        // flow collections also open and close a group and an indentation
        // scope, with one line opportunity inside each delimiter.
        let nodes = formatter.tree.len().saturating_mul(2);
        let flow = formatter.tree.nonempty_flows.saturating_mul(6);
        writer.reserve_instructions(nodes.saturating_add(flow));
        formatter.stream(&mut writer, formatter.tree.roots(), true)?;
        Ok(writer)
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

struct Formatter<'a> {
    tree: syntax::Tree,
    source: &'a str,
    options: SyntaxOptions,
    embedded: bool,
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
    fn new(
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Self, Error> {
        if source.len() > u32::MAX as usize {
            return Err(Error {
                span: (0..0).into(),
                message: "YAML source exceeds u32::MAX bytes",
            });
        }
        Ok(Self {
            tree: syntax::parse(source)?,
            source,
            options,
            embedded: context.is_embedded(),
        })
    }

    fn text(&self, node: &Node) -> &'a str {
        span_text(self.source, node.span)
    }

    fn same_line(&self, left: &Node, right: &Node) -> bool {
        left.span.end >= right.line_start()
    }

    fn blank_line(&self, left: &Node, right: &Node) -> bool {
        // The final line break separates the two nodes. Only earlier breaks count.
        let start = right.line_start();
        start.saturating_sub(left.span.end) > 1
            && strip_line_break(span_text(self.source, left.span.end..start)).contains(['\r', '\n'])
    }

    fn ignore(&self, node: &Node) -> bool {
        node.kind == Kind::Comment && self.text(node)[1..].trim() == "prettier-ignore"
    }

    // A host preserves trailing scalar whitespace. Strip comment padding
    // while the syntax still distinguishes it from scalar content.
    fn comment(&self, w: &mut Writer<'a>, node: &Node) {
        debug_assert_eq!(node.kind, Kind::Comment);
        w.text(self.text(node).trim_end_matches([' ', '\t']));
    }

    // A trailing comment does not participate in the value's width probe.
    fn trailing_comment(&self, w: &mut Writer<'a>, node: &Node) {
        w.line_suffix(|w| {
            w.space();
            self.comment(w, node);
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
        let mut lines = split_lines(text);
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

    fn stream_item_end(&self, nodes: &[Node], start: usize) -> usize {
        let mut i = start + 1;
        if nodes[start].property() {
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
        i
    }

    fn stream(&self, w: &mut Writer<'a>, nodes: &[Node], complete: bool) -> ResultDoc {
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
                    self.comment(w, node);
                    ignored = self.ignore(node);
                }
                _ => {
                    i = self.stream_item_end(nodes, start);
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
                        w.align_spaces(1, write)?;
                    } else {
                        write(w)?;
                    }
                    ignored = false;
                }
            }
        }
        if complete && let Some(last) = nodes.last() {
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
        // A kept scalar owns its blank lines. Discard only the indentation
        // of an empty final line, even when the host supplies the separator.
        let preserve_spaces = self.preserve_spaces(last);
        if kept_block.is_some() {
            if !preserve_spaces {
                w.trim();
            }
        } else if self.ends_with_comment(last) && self.trailing_blank_line(last) {
            // The empty row belongs to the stream. The host supplies only
            // the final separator and may indent its closing delimiter.
            w.hard_line();
            w.trim();
        }
        if self.embedded {
            return;
        }
        if preserve_spaces {
            w.literal_line();
        } else {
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
            self.comment(w, first);
            for comment in rest {
                w.hard_line();
                if self.blank_line(before, comment) {
                    w.hard_line();
                }
                self.comment(w, comment);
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
            self.comment(w, comment);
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
            split_lines(text).any(|line| starts_document_marker(line.trim_start()))
        }
    }

    fn ends_with_comment(&self, node: &Node) -> bool {
        node.block()
            && matches!(self.tree.children(node), [.., prev, last]
                if last.kind == Kind::Comment && (last.column <= node.column || self.same_line(prev, last)))
    }

    fn trailing_blank_line(&self, node: &Node) -> bool {
        let tail = &self.source[node.span.end as usize..];
        split_lines(strip_line_break(tail))
            .skip(1)
            .any(str::is_empty)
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
        prefix.len() - last_line_start(prefix) > body.content_indent as usize
    }

    fn newline(&self, w: &mut Writer<'a>, prev: &Node) {
        if self.preserve_spaces(prev) {
            w.literal_line_with_indent();
        } else {
            w.hard_line();
        }
    }
}
