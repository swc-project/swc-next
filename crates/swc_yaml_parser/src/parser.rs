use std::mem;

use memchr::{memchr, memchr2};
use swc_next_simd::{
    memchr::AsciiByteSet,
    prelude::{SimdPartialEq, u8x16},
};

use crate::{
    BlockBody, BlockIndent, CollectionKind, CollectionStyle, Event, EventKind, Response, Scalar,
    ScalarStyle, Sink, Span, bom_len,
};

/// Parse a YAML stream. A flow delimiter closes the innermost flow
/// collection even on a mismatch. Document boundaries and end of input
/// finish pending scalars and close open collections. Early exit skips
/// those callbacks.
///
/// ```
/// use std::ops::ControlFlow::{Break, Continue};
/// use swc_next_yaml_parser::{EventKind, events, parse, span_text};
///
/// let source = "items: [tea, coffee]\n";
/// let first = parse(source, events(|event| {
///     if matches!(event.kind, EventKind::Scalar(_)) && !event.is_key {
///         return Break(span_text(source, event.span));
///     }
///     Continue(())
/// }));
/// assert_eq!(first, Break("tea"));
/// ```
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse<R: Response>(source: &str, sink: impl Sink<R>) -> R {
    R::from_result(stream(source, crate::emitter(sink)))
}

fn stream<E>(source: &str, emit: impl FnMut(Event) -> Result<(), E>) -> Result<(), E> {
    let eof = u32::try_from(source.len()).expect("YAML source exceeds u32::MAX bytes");
    let bytes = source.as_bytes();
    let mut parser = Parser {
        emit,
        flow: CollectionStack::new(),
        after_json_node: false,
        block_collections: CollectionStack::new(),
        pending_context: BlockContext::default(),
        pending_scalar: PendingScalar::None,
        remaining: &bytes[bom_len(source)..],
    };
    while !parser.remaining.is_empty() {
        let rest = parser.remaining;
        let offset = eof - rest.len() as u32;
        let end = find_either(rest, b'\r', b'\n', None).unwrap_or(rest.len());
        let (line, tail) = rest.split_at(end);
        let next = match tail {
            [b'\r', b'\n', rest @ ..] => rest,
            [_, rest @ ..] => rest,
            [] => tail,
        };
        parser.line(line, offset, eof - next.len() as u32)?;
        parser.remaining = next;
    }
    parser.close_document(eof)
}

// For short scalars, lookahead starts at the same byte but extends past
// the line break. Load full vectors from it and accept hits only in bytes.
// The expanded loop can slow down Wasm even with simd128 enabled.
#[inline]
fn find_either(bytes: &[u8], a: u8, b: u8, lookahead: Option<&[u8]>) -> Option<usize> {
    let mut offset = 0;
    if !cfg!(target_family = "wasm") {
        const PREFIX_BLOCKS: usize = 8;
        let available = lookahead.unwrap_or(bytes);
        for chunk in available.as_chunks::<16>().0.iter().take(PREFIX_BLOCKS) {
            let block = u8x16::from_array(*chunk);
            let hits = block.simd_eq(u8x16::splat(a)) | block.simd_eq(u8x16::splat(b));
            if let Some(lane) = hits.first_set() {
                let at = offset + lane;
                return (lookahead.is_none() || at < bytes.len()).then_some(at);
            }
            offset += u8x16::LEN;
            if lookahead.is_some() && offset >= bytes.len() {
                return None;
            }
        }
    }
    memchr2(a, b, &bytes[offset..]).map(|n| offset + n)
}

// Line indices are relative to a byte slice. The source length check in
// stream ensures both absolute offsets fit in a Span.
fn source_span(offset: u32, start: usize, end: usize) -> Span {
    Span::from(offset + start as u32..offset + end as u32)
}

#[derive(Clone, Copy)]
enum Flow {
    Sequence,
    SequenceKey,
    MappingKey,
    MappingValue,
}

impl Flow {
    fn is_key(self, has_colon: bool) -> bool {
        match self {
            Self::Sequence => has_colon,
            Self::SequenceKey | Self::MappingKey => true,
            Self::MappingValue => false,
        }
    }

    fn indicator(&mut self, byte: u8) {
        *self = match (*self, byte) {
            (Self::Sequence | Self::SequenceKey, b'?') => Self::SequenceKey,
            (Self::Sequence | Self::SequenceKey, _) => Self::Sequence,
            (_, b':') => Self::MappingValue,
            _ => Self::MappingKey,
        };
    }
}

// The owning indicator fixes the indentation and role of its next node,
// even across comments, properties and line breaks. The root can start at zero.
#[derive(Clone, Copy, Default)]
struct BlockContext {
    min_indent: u32,
    key: bool,
}

impl BlockContext {
    fn child(column: usize, key: bool) -> Self {
        Self {
            min_indent: column as u32 + 1,
            key,
        }
    }
}

// Only one scalar can continue on the next line. At a document marker or
// EOF, finish it before closing any surrounding collections.
#[derive(Default)]
enum PendingScalar {
    #[default]
    None,
    Plain(PlainScalar),
    Block(BlockScalar),
    Quoted(QuotedScalar),
}

struct BlockScalar {
    min_indent: u32,
    body: BlockBody,
    span: Span,
}

impl BlockScalar {
    fn new(header: &[u8], context: BlockContext, start: u32) -> Self {
        let body = match header.iter().find(|b| matches!(b, b'1'..=b'9')) {
            Some(&n) => BlockBody {
                // Indicators count from the parent's column, or zero at the root.
                content_indent: context.min_indent.saturating_sub(1) + u32::from(n - b'0'),
                indent_kind: BlockIndent::Explicit,
            },
            None => BlockBody {
                content_indent: 0,
                indent_kind: BlockIndent::Empty,
            },
        };
        Self {
            min_indent: context.min_indent,
            body,
            span: (start..start).into(),
        }
    }

    fn advance(&mut self, indent: u32, blank: bool, end: u32) -> bool {
        if self.body.indent_kind == BlockIndent::Empty {
            if blank {
                self.body.content_indent = self.body.content_indent.max(indent);
            } else if indent < self.min_indent {
                return false;
            } else {
                self.body.content_indent = indent;
                self.body.indent_kind = BlockIndent::Detected;
            }
        } else if !blank && indent < self.body.content_indent {
            return false;
        }
        self.span.end = end;
        true
    }
}

// Delay one plain scalar until the following line establishes its end.
struct PlainScalar {
    multiline: bool,
    continuation: Continuation,
    span: Span,
    key: bool,
}

enum Continuation {
    Block(u32),
    Flow,
}

enum PlainContext<'a> {
    // Input from the start of the current physical line through EOF.
    Block(&'a [u8]),
    Flow,
}

// The source span can end before the scanner reaches a separator or comment.
struct ScalarLine {
    end: usize,
    stop: usize,
}

impl ScalarLine {
    // A plain scan only stops at a colon if it separates a pair. A quoted
    // scalar can end before any colon, even an adjacent one.
    fn colon(&self, line: &[u8]) -> Option<usize> {
        (line.get(self.stop) == Some(&b':')).then_some(self.stop)
    }
}

// Keep plain probes small. Scans that can encounter quotes also record
// the style and escapes so callers never need to inspect the opener again.
struct ScannedScalar {
    line: ScalarLine,
    style: ScalarStyle,
    has_escapes: bool,
}

impl ScannedScalar {
    fn plain(line: ScalarLine) -> Self {
        Self {
            line,
            style: ScalarStyle::Plain,
            has_escapes: false,
        }
    }
}

enum LineProgress {
    Consumed,
    Resume(Option<PlainProbe>),
}

struct PlainProbe {
    start: usize,
    line: ScalarLine,
}

struct QuotedScalar {
    has_escapes: bool,
    first_line: Span,
    mark: u8,
    key: bool,
}

// Keep the current collection next to the parser state. A flat document
// needs no allocation, and only nested collections spill their parents.
struct CollectionStack<T> {
    current: Option<T>,
    parents: Vec<T>,
}

impl<T> CollectionStack<T> {
    fn new() -> Self {
        Self {
            current: None,
            parents: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.current.is_none()
    }

    fn last(&self) -> Option<&T> {
        self.current.as_ref()
    }

    fn last_mut(&mut self) -> Option<&mut T> {
        self.current.as_mut()
    }

    fn push(&mut self, item: T) {
        if let Some(parent) = self.current.replace(item) {
            self.parents.push(parent);
        }
    }

    fn pop(&mut self) -> Option<T> {
        let item = self.current.take()?;
        self.current = self.parents.pop();
        Some(item)
    }
}

struct Parser<'a, S> {
    emit: S,
    flow: CollectionStack<Flow>,
    after_json_node: bool,
    block_collections: CollectionStack<(u32, CollectionKind)>,
    pending_context: BlockContext,
    pending_scalar: PendingScalar,
    remaining: &'a [u8],
}

impl<E, S: FnMut(Event) -> Result<(), E>> Parser<'_, S> {
    // Keep the event kind visible at each call site so a consumer can
    // discard the branches for other kinds.
    #[inline(always)]
    fn event(&mut self, kind: EventKind, span: Span, is_key: bool) -> Result<(), E> {
        (self.emit)(Event { kind, span, is_key })
    }

    fn close_document(&mut self, at: u32) -> Result<(), E> {
        self.finish_scalar(at)?;
        while self.flow.pop().is_some() {
            self.event(EventKind::CollectionEnd, (at..at).into(), false)?;
        }
        self.close_block_collections(at, |_, _| true)
    }

    fn close_block_collections(
        &mut self,
        at: u32,
        close: impl Fn(u32, CollectionKind) -> bool,
    ) -> Result<(), E> {
        while self
            .block_collections
            .last()
            .is_some_and(|&(column, kind)| close(column, kind))
        {
            self.block_collections.pop();
            self.event(EventKind::CollectionEnd, (at..at).into(), false)?;
        }
        Ok(())
    }

    #[inline]
    fn block_collection(
        &mut self,
        offset: u32,
        column: usize,
        kind: CollectionKind,
        key: bool,
    ) -> Result<(), E> {
        let column = column as u32;
        if self.block_collections.last() == Some(&(column, kind)) {
            return Ok(());
        }
        self.start_block_collection(offset, column, kind, key)
    }

    fn start_block_collection(
        &mut self,
        offset: u32,
        column: u32,
        kind: CollectionKind,
        key: bool,
    ) -> Result<(), E> {
        let at = offset + column;
        // A sequence can share the column of the mapping that owns it.
        // On the next key, close the sequence before checking for that map.
        self.close_block_collections(at, |current, previous| {
            current > column
                || (current == column
                    && previous == CollectionKind::Sequence
                    && kind == CollectionKind::Mapping)
        })?;
        if self.block_collections.last() == Some(&(column, kind)) {
            return Ok(());
        }
        self.block_collections.push((column, kind));
        self.event(
            EventKind::CollectionStart {
                kind,
                style: CollectionStyle::Block,
            },
            (at..at).into(),
            key,
        )
    }

    fn mapping_value(&mut self, offset: u32, column: usize) -> Result<(), E> {
        self.item(EventKind::MappingValue, offset, column, column + 1)
    }

    #[inline]
    fn finish_scalar(&mut self, boundary: u32) -> Result<(), E> {
        match mem::take(&mut self.pending_scalar) {
            PendingScalar::None => Ok(()),
            PendingScalar::Block(block) => {
                self.event(EventKind::BlockBody(block.body), block.span, false)
            }
            PendingScalar::Plain(plain) => self.event(
                EventKind::Scalar(Scalar {
                    style: ScalarStyle::Plain,
                    multiline: plain.multiline,
                    has_escapes: false,
                }),
                plain.span,
                plain.key,
            ),
            PendingScalar::Quoted(quote) => self.event(
                EventKind::Scalar(Scalar {
                    style: scalar_style(quote.mark),
                    multiline: boundary > quote.first_line.end,
                    has_escapes: quote.has_escapes,
                }),
                (quote.first_line.start..boundary).into(),
                quote.key,
            ),
        }
    }

    #[inline]
    fn scalar_line(
        &mut self,
        line: &[u8],
        offset: u32,
        start: usize,
        context: PlainContext<'_>,
        key: bool,
    ) -> Option<ScannedScalar> {
        let mark = line[start];
        let style = scalar_style(mark);
        if style == ScalarStyle::Plain {
            return Some(ScannedScalar::plain(plain_end(line, start, context)));
        }
        let mut has_escapes = false;
        match quoted_end(line, start + 1, mark, &mut has_escapes) {
            Some(end) => Some(ScannedScalar {
                line: ScalarLine {
                    end,
                    stop: skip_space(line, end),
                },
                style,
                has_escapes,
            }),
            None => {
                self.pending_scalar = PendingScalar::Quoted(QuotedScalar {
                    has_escapes,
                    first_line: source_span(offset, start, line.len()),
                    mark,
                    key,
                });
                None
            }
        }
    }

    fn continue_scalar(
        &mut self,
        line: &[u8],
        offset: u32,
        next_line: u32,
        indent: u32,
        at: usize,
    ) -> Result<LineProgress, E> {
        let plain = match &mut self.pending_scalar {
            PendingScalar::None => return Ok(LineProgress::Resume(None)),
            PendingScalar::Block(block) => {
                // A tab following the indentation is already scalar content.
                if block.advance(indent, indent as usize == line.len(), next_line) {
                    return Ok(LineProgress::Consumed);
                }
                self.finish_scalar(offset)?;
                return Ok(LineProgress::Resume(None));
            }
            PendingScalar::Quoted(quote) => {
                let Some(end) = quoted_end(line, 0, quote.mark, &mut quote.has_escapes) else {
                    return Ok(LineProgress::Consumed);
                };
                let next = skip_space(line, end);
                if let Some(flow) = self.flow.last() {
                    quote.key = flow.is_key(line.get(next) == Some(&b':'));
                }
                self.finish_scalar(offset + end as u32)?;
                if self.flow.is_empty() {
                    self.comment(line, offset, next)?;
                } else {
                    self.after_json_node = true;
                    self.flow_entries(line, offset, next, false)?;
                }
                return Ok(LineProgress::Consumed);
            }
            PendingScalar::Plain(plain) => plain,
        };

        if at == line.len() {
            return Ok(LineProgress::Consumed);
        }
        let min_indent = match plain.continuation {
            Continuation::Block(min_indent) => min_indent,
            Continuation::Flow => {
                // Flow delimiters end the node regardless of indentation.
                let scalar = plain_end(line, at, PlainContext::Flow);
                if scalar.end > at {
                    plain.multiline = true;
                    plain.span.end = offset + scalar.end as u32;
                }
                if scalar.stop == line.len() {
                    return Ok(LineProgress::Consumed);
                }
                self.finish_scalar(offset)?;
                self.flow_entries(line, offset, scalar.stop, false)?;
                return Ok(LineProgress::Consumed);
            }
        };
        // Once the scalar has started, an indented '-' or '?' is text.
        // A sibling indicator at the owner's column ends the scalar.
        if indent < min_indent || line[at] == b'#' {
            self.finish_scalar(offset)?;
            return Ok(LineProgress::Resume(None));
        }
        // An indented mapping entry cannot be folded into the scalar.
        // Continuation text does not open a fresh quote, tag or anchor.
        let scalar = plain_end(line, at, PlainContext::Block(self.remaining));
        if scalar.end == at || scalar.colon(line).is_some() {
            self.finish_scalar(offset)?;
            return Ok(LineProgress::Resume(Some(PlainProbe {
                start: at,
                line: scalar,
            })));
        }
        plain.multiline = true;
        plain.span.end = offset + scalar.end as u32;
        if scalar.stop < line.len() {
            self.finish_scalar(offset)?;
            self.comment(line, offset, scalar.stop)?;
        }
        Ok(LineProgress::Consumed)
    }

    fn line(&mut self, line: &[u8], offset: u32, next_line: u32) -> Result<(), E> {
        let indent = indentation(line);
        // Indentation consumed every leading space. Only a tab can start more trivia.
        let mut at = if line.get(indent) == Some(&b'\t') {
            skip_space(line, indent + 1)
        } else {
            indent
        };
        let indent = indent as u32;
        let document_end = at == 0 && line.starts_with(b"...") && separated(line, 3, false);
        // A top-level marker is also a recovery boundary for an unclosed flow.
        if document_end || (at == 0 && line.starts_with(b"---") && separated(line, 3, false)) {
            self.close_document(offset)?;
            self.after_json_node = false;
            self.pending_context = BlockContext::default();
            let marker = if document_end {
                EventKind::DocumentEnd
            } else {
                EventKind::DocumentStart
            };
            self.item(marker, offset, at, at + 3)?;
            at = skip_space(line, at + 3);
            if document_end {
                return self.comment(line, offset, at);
            }
        }

        let LineProgress::Resume(probe) =
            self.continue_scalar(line, offset, next_line, indent, at)?
        else {
            return Ok(());
        };

        if !self.flow.is_empty() {
            return self.flow_entries(line, offset, at, false);
        }
        match line.get(at) {
            None => Ok(()),
            Some(b'#') => self.comment(line, offset, at),
            Some(b'%') if at == 0 => self.directive(line, offset),
            _ => {
                self.close_block_collections(offset, |column, _| column > at as u32)?;
                self.block_entry(line, offset, next_line, indent, at, probe)
            }
        }
    }

    fn directive(&mut self, line: &[u8], offset: u32) -> Result<(), E> {
        let end = line
            .iter()
            .enumerate()
            .skip(1)
            .find(|&(idx, &b)| b == b'#' && line[idx - 1].is_ascii_whitespace())
            .map_or(line.len(), |(idx, _)| idx);
        self.item(EventKind::Directive, offset, 0, trimmed_end(line, 0, end))?;
        self.comment(line, offset, end)
    }

    fn block_entry(
        &mut self,
        line: &[u8],
        offset: u32,
        next_line: u32,
        indent: u32,
        mut at: usize,
        probe: Option<PlainProbe>,
    ) -> Result<(), E> {
        let mut context = mem::take(&mut self.pending_context);
        // A block sequence may align with the '?' that owns the key.
        if context.key && line[at] == b'-' && separated(line, at + 1, false) {
            context.min_indent -= 1;
        }
        if indent < context.min_indent {
            context = BlockContext::default();
        }
        // Compact collections can alternate sequence entries and explicit
        // mapping keys or values. Each indicator owns the next node.
        while let Some(&indicator @ (b'-' | b'?' | b':')) = line.get(at)
            && separated(line, at + 1, false)
        {
            let (kind, event) = match indicator {
                b'-' => (CollectionKind::Sequence, EventKind::SequenceEntry),
                b'?' => (CollectionKind::Mapping, EventKind::MappingKey),
                _ => (CollectionKind::Mapping, EventKind::MappingValue),
            };
            self.block_collection(offset, at, kind, context.key)?;
            self.item(event, offset, at, at + 1)?;
            context = BlockContext::child(at, indicator == b'?');
            at = skip_space(line, at + 1);
        }
        // A block map starts at the first property on its key's line. Delay
        // emitting the properties until we know whether a separator follows.
        let properties = at;
        if property_kind(line, at).is_some() {
            at = properties_end(line, at);
        }
        let mut scalar = self.block_scalar_line(line, offset, at, context, probe);
        let separator = match &scalar {
            Some(s) if s.style == ScalarStyle::Plain => s.line.colon(line),
            Some(s) => mapping_separator(line, s.line.stop, false).then_some(s.line.stop),
            None => flow_key_separator(line, at),
        };
        if separator.is_some() {
            // A compact key after an explicit indicator starts a nested
            // mapping at the node, not at the outer indicator's column.
            self.block_collection(offset, properties, CollectionKind::Mapping, context.key)?;
        }
        if properties != at {
            // An alias or a property-only key has no scalar event of its own.
            let key = separator == Some(at) || (context.key && line[properties] == b'*');
            self.properties(line, offset, properties, key)?;
        }

        if let Some(separator) = separator {
            if let Some(scalar) = scalar {
                self.scalar(offset, at, scalar, true)?;
            } else {
                self.flow_entries(line, offset, at, true)?;
            }
            self.mapping_value(offset, separator)?;
            context = BlockContext::child(properties, false);
            at = skip_space(line, separator + 1);
            if property_kind(line, at).is_some() {
                at = self.properties(line, offset, at, false)?;
            }
            scalar = self.block_scalar_line(line, offset, at, context, None);
        }

        if let Some(scalar) = scalar {
            return self.block_plain(line, offset, at, scalar, context);
        }
        match line.get(at).copied() {
            Some(b'[' | b'{') => self.flow_entries(line, offset, at, context.key),
            Some(b'|' | b'>') => self.block_header(line, offset, next_line, context, at),
            Some(b'#') | None => {
                self.pending_context = context;
                self.comment(line, offset, at)
            }
            // A quoted scalar is waiting for its closing quote.
            _ => Ok(()),
        }
    }

    // Keep both key and value probes in their callers, especially on Wasm.
    #[inline(always)]
    fn block_scalar_line(
        &mut self,
        line: &[u8],
        offset: u32,
        at: usize,
        context: BlockContext,
        probe: Option<PlainProbe>,
    ) -> Option<ScannedScalar> {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"[{|>#");
        let mark = *line.get(at)?;
        if SPECIAL.contains(mark) {
            return None;
        }
        if let Some(probe) = probe
            && probe.start == at
            && !matches!(mark, b'\'' | b'"')
        {
            return Some(ScannedScalar::plain(probe.line));
        }
        self.scalar_line(
            line,
            offset,
            at,
            PlainContext::Block(self.remaining),
            context.key,
        )
    }

    fn block_plain(
        &mut self,
        line: &[u8],
        offset: u32,
        at: usize,
        scalar: ScannedScalar,
        context: BlockContext,
    ) -> Result<(), E> {
        let ScalarLine {
            end,
            stop: trailing,
        } = scalar.line;
        if at < end && trailing == line.len() && scalar.style == ScalarStyle::Plain {
            self.pending_scalar = PendingScalar::Plain(PlainScalar {
                multiline: false,
                continuation: Continuation::Block(context.min_indent),
                span: source_span(offset, at, end),
                key: context.key,
            });
        } else {
            self.scalar(offset, at, scalar, context.key)?;
            self.comment(line, offset, trailing)?;
        }
        Ok(())
    }

    fn block_header(
        &mut self,
        line: &[u8],
        offset: u32,
        next_line: u32,
        context: BlockContext,
        at: usize,
    ) -> Result<(), E> {
        let mut end = at + 1;
        while matches!(line.get(end), Some(b'1'..=b'9' | b'+' | b'-')) {
            end += 1;
        }
        self.event(
            EventKind::BlockHeader,
            source_span(offset, at, end),
            context.key,
        )?;
        self.pending_scalar =
            PendingScalar::Block(BlockScalar::new(&line[at + 1..end], context, next_line));
        self.comment(line, offset, skip_space(line, end))
    }

    fn flow_entries(
        &mut self,
        line: &[u8],
        offset: u32,
        mut at: usize,
        key: bool,
    ) -> Result<(), E> {
        // Only a quoted scalar or closing delimiter can precede an adjacent
        // colon. Comments and whitespace preserve that role across lines.
        let mut after_json = std::mem::take(&mut self.after_json_node);
        while let Some(b) = line.get(at).copied() {
            after_json = match b {
                b' ' | b'\t' => {
                    at += 1;
                    continue;
                }
                b'#' => {
                    self.comment(line, offset, at)?;
                    break;
                }
                b'[' | b'{' => {
                    self.event(
                        EventKind::CollectionStart {
                            kind: if b == b'{' {
                                CollectionKind::Mapping
                            } else {
                                CollectionKind::Sequence
                            },
                            style: CollectionStyle::Flow,
                        },
                        source_span(offset, at, at + 1),
                        self.flow.last().map_or(key, |flow| flow.is_key(false)),
                    )?;
                    self.flow.push(if b == b'[' {
                        Flow::Sequence
                    } else {
                        Flow::MappingKey
                    });
                    at += 1;
                    false
                }
                b']' | b'}' => {
                    // Recover from mismatched closers by closing one level.
                    self.event(
                        EventKind::CollectionEnd,
                        source_span(offset, at, at + 1),
                        false,
                    )?;
                    self.flow.pop();
                    at += 1;
                    if self.flow.is_empty() {
                        return self.comment(line, offset, skip_space(line, at));
                    }
                    true
                }
                b',' | b':' | b'?' if flow_indicator(line, at, after_json) => {
                    let event = match b {
                        b',' => EventKind::FlowEntry,
                        b':' => EventKind::MappingValue,
                        _ => EventKind::MappingKey,
                    };
                    self.item(event, offset, at, at + 1)?;
                    if let Some(context) = self.flow.last_mut() {
                        context.indicator(b);
                    }
                    at += 1;
                    false
                }
                b'!' | b'&' | b'*' => {
                    at = self.flow_properties(line, offset, at)?;
                    false
                }
                _ => {
                    let key = self.flow.last().is_some_and(|flow| flow.is_key(false));
                    let Some(scalar) = self.scalar_line(line, offset, at, PlainContext::Flow, key)
                    else {
                        return Ok(());
                    };
                    let ScalarLine { end, stop } = scalar.line;
                    if end == at {
                        after_json = false;
                        at += 1;
                        continue;
                    }
                    let quoted = scalar.style != ScalarStyle::Plain;
                    // Flow sequences can contain implicit mapping pairs, too.
                    let key = key
                        || (matches!(self.flow.last(), Some(Flow::Sequence))
                            && scalar.line.colon(line).is_some());
                    if !quoted && stop == line.len() {
                        self.pending_scalar = PendingScalar::Plain(PlainScalar {
                            multiline: false,
                            continuation: Continuation::Flow,
                            span: source_span(offset, at, end),
                            key,
                        });
                        return Ok(());
                    }
                    self.scalar(offset, at, scalar, key)?;
                    at = stop;
                    quoted
                }
            };
        }
        self.after_json_node = after_json;
        Ok(())
    }

    fn flow_properties(&mut self, line: &[u8], offset: u32, at: usize) -> Result<usize, E> {
        let (kind, end) = property(line, at).unwrap();
        let rest = skip_space(line, end);
        // Only an alias or an empty node needs a property to carry the key
        // role. A scalar or collection after the properties carries its own.
        let key = match self.flow.last() {
            None | Some(Flow::MappingValue) => false,
            Some(flow) => {
                let next = properties_end(line, rest);
                let tail = after_flow_trivia(&self.remaining[next..]);
                let colon = mapping_separator(tail, 0, true);
                flow.is_key(colon)
                    && (kind == EventKind::Alias
                        || colon
                        || matches!(tail.first(), Some(b',' | b'}' | b']')))
            }
        };
        self.event(kind, source_span(offset, at, end), key)?;
        self.properties(line, offset, rest, false)
    }

    fn properties(
        &mut self,
        line: &[u8],
        offset: u32,
        mut at: usize,
        mut key: bool,
    ) -> Result<usize, E> {
        while let Some((kind, end)) = property(line, at) {
            self.event(kind, source_span(offset, at, end), key)?;
            key = false;
            at = skip_space(line, end);
        }
        Ok(at)
    }

    fn comment(&mut self, line: &[u8], offset: u32, at: usize) -> Result<(), E> {
        if line.get(at) == Some(&b'#') {
            self.item(EventKind::Comment, offset, at, line.len())?;
        }
        Ok(())
    }

    fn scalar(
        &mut self,
        offset: u32,
        start: usize,
        scalar: ScannedScalar,
        key: bool,
    ) -> Result<(), E> {
        let end = scalar.line.end;
        if start < end {
            self.event(
                EventKind::Scalar(Scalar {
                    style: scalar.style,
                    multiline: false,
                    has_escapes: scalar.has_escapes,
                }),
                source_span(offset, start, end),
                key,
            )?;
        }
        Ok(())
    }

    fn item(&mut self, kind: EventKind, offset: u32, start: usize, end: usize) -> Result<(), E> {
        self.event(kind, source_span(offset, start, end), false)
    }
}

fn scalar_style(first: u8) -> ScalarStyle {
    match first {
        b'\'' => ScalarStyle::SingleQuoted,
        b'"' => ScalarStyle::DoubleQuoted,
        _ => ScalarStyle::Plain,
    }
}

// A flow delimiter can follow a comment or line break. Look ahead without
// consuming the intervening comments, which still need their own events.
fn after_flow_trivia(mut tail: &[u8]) -> &[u8] {
    loop {
        match tail.first() {
            Some(b' ' | b'\t' | b'\r' | b'\n') => tail = &tail[1..],
            Some(b'#') => {
                let Some(end) = memchr2(b'\r', b'\n', tail) else {
                    return &[];
                };
                tail = &tail[end + 1..];
            }
            _ => return tail,
        }
    }
}

fn properties_end(line: &[u8], mut at: usize) -> usize {
    while let Some((_, end)) = property(line, at) {
        at = skip_space(line, end);
    }
    at
}

// Keep the common path for an untagged node to a single byte check.
#[inline]
fn property_kind(line: &[u8], at: usize) -> Option<EventKind> {
    match line.get(at)? {
        b'&' => Some(EventKind::Anchor),
        b'*' => Some(EventKind::Alias),
        b'!' => Some(EventKind::Tag),
        _ => None,
    }
}

#[inline]
fn property(line: &[u8], at: usize) -> Option<(EventKind, usize)> {
    let kind = property_kind(line, at)?;
    Some((kind, property_end(line, at, kind)))
}

fn property_end(line: &[u8], at: usize, kind: EventKind) -> usize {
    let mut end = at + 1;
    if kind == EventKind::Tag && line.get(end) == Some(&b'<') {
        end = memchr(b'>', &line[end + 1..]).map_or(line.len(), |len| end + 2 + len);
    } else {
        while line
            .get(end)
            .is_some_and(|&c| !c.is_ascii_whitespace() && !flow_delimiter(c))
        {
            end += 1;
        }
    }
    end
}

// An implicit block key must finish on its starting line. Probe only the
// outer flow node, so a nested pair or quoted delimiter cannot open a map.
fn flow_key_separator(line: &[u8], start: usize) -> Option<usize> {
    let closer = match line.get(start)? {
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    // A flow key needs a colon after its closer on the same line. Check
    // after the earliest possible closer to rule out ordinary flow values.
    let content = start + 1;
    let first = content + memchr(closer, &line[content..])?;
    if !line[first + 1..].contains(&b':') {
        return None;
    }

    // Only nesting, quotes, verbatim tags or comments can hide a delimiter.
    const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"[]{}'\"!#");
    let close = if SPECIAL.find(&line[content..first]).is_none() {
        first
    } else {
        flow_key_close(line, content, closer)?
    };
    let at = skip_space(line, close + 1);
    mapping_separator(line, at, false).then_some(at)
}

fn flow_key_close(line: &[u8], mut at: usize, closer: u8) -> Option<usize> {
    let mut nested = 0;
    let mut after_json = false;
    loop {
        at = skip_space(line, at);
        let byte = *line.get(at)?;
        after_json = match byte {
            b'[' | b'{' => {
                nested += 1;
                at += 1;
                false
            }
            b']' | b'}' if nested > 0 => {
                nested -= 1;
                at += 1;
                true
            }
            b']' | b'}' if byte == closer => return Some(at),
            b']' | b'}' | b'#' => return None,
            b',' | b':' | b'?' if flow_indicator(line, at, after_json) => {
                at += 1;
                false
            }
            b'!' | b'&' | b'*' => {
                at = property(line, at)?.1;
                false
            }
            b'\'' | b'"' => {
                let mut ignored = false;
                at = quoted_end(line, at + 1, byte, &mut ignored)?;
                true
            }
            _ => {
                // A quote inside a plain scalar is content, even after a space.
                at = plain_end(line, at, PlainContext::Flow).stop;
                false
            }
        };
    }
}

fn quoted_end(line: &[u8], start: usize, quote: u8, has_escapes: &mut bool) -> Option<usize> {
    // Advance the suffix past each escape. Only the closing quote needs
    // an offset in the original line.
    let mut rest = &line[start..];
    if quote == b'"' {
        loop {
            let pos = memchr2(b'"', b'\\', rest)?;
            if rest[pos] == b'"' {
                return Some(line.len() - rest.len() + pos + 1);
            }
            *has_escapes = true;
            rest = rest.get(pos + 2..)?;
        }
    }
    loop {
        let pos = memchr(b'\'', rest)? + 1;
        if rest.get(pos) != Some(&b'\'') {
            return Some(line.len() - rest.len() + pos);
        }
        *has_escapes = true;
        rest = &rest[pos + 1..];
    }
}

fn indentation(line: &[u8]) -> usize {
    // Only spaces count towards indentation. A tab can still separate tokens.
    let mut at = 0;
    while let Some(chunk) = line[at..].first_chunk::<8>() {
        // Little-endian order puts the first source byte in the lowest bits.
        let different = u64::from_le_bytes(*chunk) ^ u64::from_le_bytes([b' '; 8]);
        if different != 0 {
            return at + different.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    while line.get(at) == Some(&b' ') {
        at += 1;
    }
    at
}

fn skip_space(line: &[u8], mut at: usize) -> usize {
    while matches!(line.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    at
}

fn trimmed_end(line: &[u8], start: usize, mut end: usize) -> usize {
    while end > start && matches!(line[end - 1], b' ' | b'\t') {
        end -= 1;
    }
    end
}

#[inline]
fn flow_indicator(line: &[u8], at: usize, after_json: bool) -> bool {
    line[at] == b',' || (line[at] == b':' && after_json) || separated(line, at + 1, true)
}

const FLOW_DELIMITERS: &[u8] = b",[]{}";

fn flow_delimiter(b: u8) -> bool {
    FLOW_DELIMITERS.contains(&b)
}

fn separated(line: &[u8], at: usize, flow: bool) -> bool {
    line.get(at)
        .is_none_or(|&next| next.is_ascii_whitespace() || (flow && flow_delimiter(next)))
}

fn mapping_separator(line: &[u8], at: usize, flow: bool) -> bool {
    line.get(at) == Some(&b':') && separated(line, at + 1, flow)
}

fn plain_end(line: &[u8], start: usize, context: PlainContext<'_>) -> ScalarLine {
    const FLOW_STOPS: AsciiByteSet = AsciiByteSet::new(FLOW_DELIMITERS).with_bytes(b":#");
    let mut rest = &line[start..];
    let stop = loop {
        let candidate = match context {
            PlainContext::Flow => FLOW_STOPS.find(rest),
            PlainContext::Block(input) => {
                let from = line.len() - rest.len();
                find_either(rest, b':', b'#', input.get(from..))
            }
        };
        let Some(offset) = candidate else {
            break line.len();
        };
        let at = line.len() - rest.len() + offset;
        // A colon or hash inside a scalar may be part of its spelling.
        let delimiter = match line[at] {
            b':' => separated(line, at + 1, matches!(context, PlainContext::Flow)),
            b'#' => at == start || line[at - 1].is_ascii_whitespace(),
            _ => true,
        };
        if delimiter {
            break at;
        }
        rest = &rest[offset + 1..];
    };
    ScalarLine {
        end: trimmed_end(line, start, stop),
        stop,
    }
}
