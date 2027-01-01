mod autolink;
pub use autolink::has_literal_autolink_prefix;

use std::{
    borrow::Cow,
    cell::{Cell, OnceCell},
    collections::HashMap,
    range::Range,
};

use smallvec::SmallVec;
use swc_next_simd::memchr::AsciiByteSet;
use swc_next_simd::prelude::{SimdPartialEq, SimdPartialOrd, u8x16};
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::inline_store::{Checkpoint, InlineStore};
use crate::link;
use crate::{
    DefinitionIndex, Dialect, Inline, InlineExtension, InlineKind, InlineMath, Link, LinkTarget,
    ParseOptions, RecoveryReason, ReferenceKind, SourceLine, Span, Strikethrough, span_text,
};

// A page contains at most this many line starts, even in a paragraph of empty lines.
const PAGE_BYTES: usize = 256;

/// Index for lookbehind in long paragraphs. A page points to the line containing
/// its first byte in the normalized text. The forward cursor stays monotonic.
struct EarlierLines {
    pages: Vec<usize>,
    last: Cell<usize>,
}

impl EarlierLines {
    fn new(lines: &[(usize, SourceLine)], text_len: usize) -> Self {
        let mut index = 0;
        let pages = (0..=text_len / PAGE_BYTES)
            .map(|page| {
                while lines
                    .get(index + 1)
                    .is_some_and(|&(start, _)| start <= page * PAGE_BYTES)
                {
                    index += 1;
                }
                index
            })
            .collect();
        Self {
            pages,
            last: Cell::new(0),
        }
    }

    fn line_index(&self, lines: &[(usize, SourceLine)], offset: usize) -> usize {
        let last = self.last.get();
        if lines[last].0 <= offset {
            if lines.get(last + 1).is_none_or(|&(start, _)| start > offset) {
                return last;
            }
            if lines.get(last + 2).is_none_or(|&(start, _)| start > offset) {
                self.last.set(last + 1);
                return last + 1;
            }
        }
        let page = offset / PAGE_BYTES;
        let first = self.pages[page];
        let end = self.pages.get(page + 1).copied().unwrap_or(lines.len() - 1) + 1;
        let index = first + lines[first + 1..end].partition_point(|&(start, _)| start <= offset);
        self.last.set(index);
        index
    }
}

/// One normalized paragraph and the original byte ranges contributing to it.
pub(crate) struct Input<'a> {
    pub(crate) text: Cow<'a, str>,
    base: u32,
    lines: Vec<(usize, SourceLine)>,
    last_line: Cell<usize>,
    earlier: OnceCell<Box<EarlierLines>>,
}
impl<'a> Input<'a> {
    fn direct(text: &'a str, base: u32) -> Self {
        Self {
            text: Cow::Borrowed(text),
            base,
            lines: Vec::new(),
            last_line: Cell::new(0),
            earlier: OnceCell::new(),
        }
    }

    pub(crate) fn for_inlines(
        source: &'a str,
        lines: &[SourceLine],
        scratch: &mut Projection,
    ) -> Self {
        if let Some(span) = crate::source::contiguous_content(source, lines) {
            return Self::direct(span_text(source, span), span.start);
        }
        // The paragraph is known to be discontinuous. Fill the scratch buffers
        // directly. Only a growing definition can switch from borrowed to owned.
        let Projection {
            mut text,
            lines: mut offsets,
        } = std::mem::take(scratch);
        offsets.reserve(lines.len());
        for &line in lines {
            if !offsets.is_empty() {
                text.push('\n');
            }
            offsets.push((text.len(), line));
            line.append(source, &mut text);
        }
        Self {
            text: Cow::Owned(text),
            lines: offsets,
            ..Self::direct("", 0)
        }
    }

    fn recycle(self, scratch: &mut Projection) {
        if let Cow::Owned(mut text) = self.text {
            text.clear();
            scratch.text = text;
            scratch.lines = self.lines;
            scratch.lines.clear();
        }
    }

    pub(crate) fn push_line(&mut self, source: &'a str, first: SourceLine, line: SourceLine) {
        // A one-line definition borrows the source directly. Start its offset map
        // only when a label, destination or title actually continues on a new line.
        if self.lines.is_empty() {
            self.lines.push((0, first));
        }
        let offset = self.text.len() + 1;
        if line.virtual_spaces == 0
            && matches!(self.text, Cow::Borrowed(_))
            && self.lines.last().is_some_and(|(_, previous)| {
                previous.content.end + 1 == line.content.start
                    && source.as_bytes().get(previous.content.end as usize) == Some(&b'\n')
            })
        {
            self.text = Cow::Borrowed(span_text(source, self.base..line.content.end));
        } else {
            let text = self.text.to_mut();
            text.push('\n');
            line.append(source, text);
        }
        self.lines.push((offset, line));
        // New page boundaries fall in the appended line, including an empty line at EOF.
        if let Some(earlier) = self.earlier.get_mut() {
            earlier
                .pages
                .resize(self.text.len() / PAGE_BYTES + 1, self.lines.len() - 1);
        }
    }

    fn line_index(&self, offset: usize) -> usize {
        // Inline nodes are normally visited in source order. Lookbehind for a
        // delimiter must not rewind the cursor through already mapped lines.
        let mut index = self.last_line.get();
        if offset < self.lines[index].0 {
            return self.earlier_line(offset, index);
        }
        while self
            .lines
            .get(index + 1)
            .is_some_and(|&(start, _)| start <= offset)
        {
            index += 1;
        }
        self.last_line.set(index);
        index
    }

    #[inline(never)]
    fn earlier_line(&self, offset: usize, high: usize) -> usize {
        // The known prefix already fits within the search bound of a single page.
        if high <= PAGE_BYTES {
            return self.lines[..high].partition_point(|&(start, _)| start <= offset) - 1;
        }
        self.earlier
            .get_or_init(|| Box::new(EarlierLines::new(&self.lines, self.text.len())))
            .line_index(&self.lines, offset)
    }

    fn byte_on_line(&self, offset: usize, index: usize) -> Span {
        let (start, line) = self.lines[index];
        let within = offset - start;
        let spaces = usize::from(line.virtual_spaces);
        if within < spaces {
            Span::from(line.content.start - 1..line.content.start)
        } else if within - spaces < line.content_len() {
            let physical = line.content.start + (within - spaces) as u32;
            Span::from(physical..physical + 1)
        } else if offset < self.text.len() {
            line.ending()
        } else {
            Span::from(line.content.end..line.content.end)
        }
    }

    #[inline]
    pub(crate) fn span(&self, start: usize, end: usize) -> Span {
        if matches!(self.text, Cow::Borrowed(_)) {
            Span::from(self.base + start as u32..self.base + end as u32)
        } else {
            self.projected_span(start, end)
        }
    }

    #[inline]
    fn projected_span(&self, start: usize, end: usize) -> Span {
        // Most spans stay on the current line. Its contents alone prove that
        // both offsets belong to it, without a search for the next line.
        let index = self.last_line.get();
        let (base, line) = self.lines[index];
        let content = base + usize::from(line.virtual_spaces);
        let line_end = content + line.content_len();
        if start < end && start >= content && end <= line_end {
            let begin = line.content.start + (start - content) as u32;
            return Span::from(begin..begin + (end - start) as u32);
        }
        // Each logical newline joins two rows, even when its spelling is CRLF.
        if start == line_end && end - start == 1 {
            self.last_line.set(index + 1);
            return line.ending();
        }
        self.span_from_endpoints(start, end)
    }

    #[inline(never)]
    fn span_from_endpoints(&self, start: usize, end: usize) -> Span {
        let first = self.byte_on_line(start, self.line_index(start));
        match end - start {
            0 => Span::from(first.start..first.start),
            // One logical newline can cover both bytes of a CRLF.
            1 => first,
            _ => {
                let last = self.byte_on_line(end - 1, self.line_index(end - 1));
                Span::from(first.start..last.end)
            }
        }
    }
}

impl DefinitionIndex<'_> {
    fn resolves_footnote(&self, label: &str) -> bool {
        !self.footnotes.is_empty() && self.footnotes.contains(link::lookup_key(label).as_ref())
    }
}

// Keep the text, opener and body of a label like [see *here*] inline
// until the closing delimiter folds the last two nodes into one.
type PendingNodes = SmallVec<[Inline; 3]>;

#[derive(Default)]
pub(super) struct Scratch {
    nodes: PendingNodes,
    projection: Projection,
}

// Only storage survives across paragraphs. Offsets, lookup cursors and
// lookbehind indexes belong to the current input.
#[derive(Default)]
pub(super) struct Projection {
    text: String,
    lines: Vec<(usize, SourceLine)>,
}

pub(crate) struct Options<'a, 'scratch> {
    pub parse: &'a ParseOptions,
    pub store: &'a mut InlineStore,
    pub scratch: &'scratch mut Scratch,
    pub table_cell: bool,
    pub references: &'a DefinitionIndex<'a>,
}

// Markdown counts the final spaces. MDX follows micromark and requires
// the entire trailing whitespace run to consist of spaces.
pub(super) fn hard_break_spaces(text: &[u8], dialect: Dialect) -> usize {
    let Some(mut prefix) = text.strip_suffix(b"  ") else {
        return 0;
    };
    while let Some(rest) = prefix.strip_suffix(b" ") {
        prefix = rest;
    }
    if dialect != Dialect::Markdown && prefix.ends_with(b"\t") {
        0
    } else {
        text.len() - prefix.len()
    }
}

// A trailing space belongs to the break even when it isn't enough
// to make the break hard. Keep the original bytes available to visitors.
fn line_break(text: &[u8], dialect: Dialect) -> (usize, InlineKind) {
    let spaces = hard_break_spaces(text, dialect);
    if spaces != 0 {
        (spaces, InlineKind::HardBreak)
    } else {
        let space = dialect == Dialect::Markdown && text.ends_with(b" ");
        (usize::from(space), InlineKind::SoftBreak)
    }
}

/// Emit fully scanned lines and return their length in the projected paragraph.
fn push_plain_lines(
    source: &str,
    lines: &[SourceLine],
    count: usize,
    dialect: Dialect,
    nodes: &mut PendingNodes,
) -> usize {
    let mut bytes = 0;
    nodes.reserve(count * 2 - usize::from(count == lines.len()));
    for (index, line) in lines[..count].iter().enumerate() {
        let text = line.content_bytes(source);
        let last = index + 1 == lines.len();
        // The projection uses one logical newline even for CRLF.
        bytes += text.len() + usize::from(!last);
        let ending = (!last).then(|| line_break(text, dialect));
        let end = line.content.end - ending.as_ref().map_or(0, |(spaces, _)| *spaces as u32);
        if end > line.content.start {
            nodes.push(Inline {
                span: Span::from(line.content.start..end),
                kind: InlineKind::Text,
            });
        }
        if let Some((_, kind)) = ending {
            nodes.push(Inline {
                span: Span::from(end..line.ending().end),
                kind,
            });
        }
    }
    bytes
}

/// Check for non-ASCII bytes and email candidates together on short inputs.
/// The last vector can overlap the previous one because both flags use OR.
fn ascii_and_at(bytes: &[u8]) -> (bool, bool) {
    // On long inputs the unrolled library scans can also stop independently.
    if bytes.len() >= 512 {
        return (bytes.is_ascii(), memchr::memchr(b'@', bytes).is_some());
    }
    let Some((rest, last)) = bytes.split_last_chunk::<16>() else {
        return (bytes.is_ascii(), bytes.contains(&b'@'));
    };
    let mut high = u8x16::from_array(*last);
    let at = u8x16::splat(b'@');
    let mut matches = high.simd_eq(at);
    for offset in (0..rest.len()).step_by(16) {
        let chunk = u8x16::from_slice(&bytes[offset..]);
        high = high | chunk;
        matches = matches | chunk.simd_eq(at);
    }
    (!high.simd_ge(u8x16::splat(128)).any(), matches.any())
}

pub(crate) fn parse<'s>(
    source: &str,
    lines: &[SourceLine],
    options: Options<'_, 's>,
) -> &'s [Inline] {
    let dialect = options.parse.syntax.dialect;
    let urls = options.parse.syntax.extensions.autolink_literals;
    let first_marker = |bytes: &[u8]| {
        if urls {
            marker_or_url(bytes, &INLINE_CANDIDATES)
        } else {
            INLINE_MARKERS.find(bytes)
        }
    };
    let nodes = &mut options.scratch.nodes;
    nodes.clear();
    let mut complete = 0;
    let mut prefix = 0;
    if let [line] = lines
        && line.virtual_spaces == 0
        && options.parse.limits.max_nesting > 0
        && options
            .parse
            .limits
            .max_inline_steps
            .is_none_or(|limit| limit >= line.content_len())
    {
        let bytes = line.content_bytes(source);
        if bytes.is_empty() {
            return &[];
        }
        if let Some(pos) = first_marker(bytes) {
            prefix = pos;
        } else {
            nodes.push(Inline {
                span: line.content,
                kind: InlineKind::Text,
            });
            return nodes;
        }
    } else if lines.len() > 1
        && options.parse.limits.max_nesting > 0
        && options.parse.limits.max_inline_steps.is_none()
    {
        for line in lines {
            if line.virtual_spaces != 0 {
                break;
            }
            if let Some(pos) = first_marker(line.content_bytes(source)) {
                prefix = pos;
                break;
            }
            complete += 1;
        }
        if complete == lines.len() {
            push_plain_lines(source, lines, complete, dialect, nodes);
            return nodes;
        }
    }
    let input = Input::for_inlines(source, lines, &mut options.scratch.projection);
    if input.text.is_empty() {
        return &[];
    }
    let bytes = input.text.as_bytes();
    let (ascii, has_at) = if urls {
        ascii_and_at(bytes)
    } else {
        (bytes.is_ascii(), false)
    };
    let autolinks = LiteralAutolinks {
        urls,
        emails: has_at && autolink::has_email_candidate(bytes),
    };
    let budget = bytes
        .len()
        .saturating_mul(24)
        .saturating_add(128)
        .min(options.parse.limits.max_inline_steps.unwrap_or(usize::MAX));
    // An email can begin before the first '@'. Its lookahead also consumes work.
    if autolinks.emails {
        complete = 0;
        prefix = 0;
    }
    let start = if complete == 0 {
        0
    } else {
        push_plain_lines(source, lines, complete, dialect, nodes)
    };
    // The precheck only runs when the budget covers the entire plain prefix.
    let scanned = start + prefix;
    let cost = if ascii {
        scanned
    } else {
        input.text[..scanned].chars().count()
    };
    let work = budget - cost;
    let mut parser = Parser {
        input: &input,
        store: options.store,
        source,
        ticks: RunClosers::default(),
        dollars: RunClosers::default(),
        html_misses: HtmlMisses::default(),
        needs_text_merge: false,
        ascii,
        label_angles: HashMap::new(),
        link_openers: SmallVec::new(),
        inactive_links: HashMap::new(),
        url_end: bytes.len(),
        options: options.parse,
        table_cell: options.table_cell,
        references: options.references,
        work,
    };
    // Resume at the candidate, keeping preceding text on that line pending.
    let remaining = (start..bytes.len()).into();
    parser.nodes(remaining, prefix, 0, None, autolinks, nodes);
    let group = if parser.needs_text_merge {
        merged_text(source, nodes)
    } else {
        nodes
    };
    input.recycle(&mut options.scratch.projection);
    group
}

/// Like ordinary inline text, a scan costs one step per Unicode scalar.
/// Return byte offsets, and never accept a budget boundary as a terminator.
fn scan_until(text: &str, work: &mut usize, stop: impl Fn(char) -> bool) -> Option<usize> {
    for (offset, ch) in text.char_indices() {
        *work = work.checked_sub(1)?;
        if stop(ch) {
            return Some(offset);
        }
    }
    Some(text.len())
}

/// The last match ends at the forward scan cursor. A miss leaves an empty
/// range at that cursor. Only earlier openers need the index.
#[derive(Default)]
pub(super) struct RunClosers<const MARK: u8> {
    last: Range<usize>,
    index: Option<Box<RunIndex>>,
}

impl<const MARK: u8> RunClosers<MARK> {
    pub(super) fn closing(
        &mut self,
        text: &str,
        start: usize,
        width: usize,
        end: usize,
        mut steps: Option<&mut usize>,
    ) -> Option<usize> {
        let bytes = text.as_bytes();
        let mut pos = start + width;
        if pos < self.last.end {
            if matches!(steps, Some(0)) {
                return None;
            }
            if start == self.last.start {
                return (self.last.end <= end).then_some(self.last.end - width);
            }
            if let Some(close) = self.indexed(bytes, start) {
                return (close + width <= end).then_some(close);
            }
            pos = self.last.end;
        }
        while pos < end {
            // Forward scans are disjoint. Only an explicit limit needs
            // to count the Unicode scalars in the skipped text.
            let next = match steps.as_deref_mut() {
                Some(work) => Self::limited_run(text, pos, end, work),
                None => memchr::memchr(MARK, &bytes[pos..end])
                    .map(|n| (pos + n, run(bytes, pos + n, end))),
            };
            let Some((close, size)) = next else {
                self.last = (end..end).into();
                return None;
            };
            pos = close + size;
            if bytes.get(pos) == Some(&MARK) {
                // Neither a range nor a budget can truncate a closing run.
                self.last = (close..close).into();
                return None;
            }
            if size == width {
                self.last = (start..pos).into();
                return Some(close);
            }
            self.last = (pos..pos).into();
        }
        None
    }

    #[cold]
    fn limited_run(text: &str, pos: usize, end: usize, work: &mut usize) -> Option<(usize, usize)> {
        let at = pos + scan_until(&text[pos..end], work, |ch| ch == char::from(MARK))?;
        (at < end).then(|| (at, inline_run(text.as_bytes(), at, end, work)))
    }

    #[cold]
    fn indexed(&mut self, bytes: &[u8], start: usize) -> Option<usize> {
        let index = self.index.get_or_insert_with(Box::default);
        index.extend::<MARK>(&bytes[..self.last.end]);
        index.pairs.get(&start).copied()
    }
}

#[derive(Default)]
struct RunIndex {
    through: usize,
    pairs: HashMap<usize, usize>,
    pending: HashMap<usize, SmallVec<[usize; 1]>>,
}

impl RunIndex {
    #[cold]
    fn extend<const MARK: u8>(&mut self, bytes: &[u8]) {
        while let Some(offset) = memchr::memchr(MARK, &bytes[self.through..]) {
            let start = self.through + offset;
            let width = run(bytes, start, bytes.len());
            let openers = self.pending.entry(width).or_default();
            for opener in openers.drain(..) {
                self.pairs.insert(opener, start);
            }
            openers.push(start);
            // An escape can consume the first byte of an opener. Only full
            // runs can close a span because its contents are literal.
            if width > 1 && start > 0 && bytes[start - 1] == b'\\' {
                self.pending.entry(width - 1).or_default().push(start + 1);
            }
            self.through = start + width;
        }
        self.through = bytes.len();
    }
}

#[derive(Clone, Copy)]
enum InactiveLink {
    All,
    Shortcut,
}

struct LinkCandidate<'a> {
    label_end: usize,
    next: usize,
    target: CandidateTarget<'a>,
}

enum CandidateTarget<'a> {
    Inline {
        destination: Range<usize>,
        title: Option<Range<usize>>,
    },
    Reference {
        raw: &'a str,
        kind: ReferenceKind,
    },
}

impl CandidateTarget<'_> {
    fn may_resolve(&self, references: &DefinitionIndex<'_>) -> bool {
        match self {
            Self::Inline { .. } => true,
            Self::Reference { raw, .. } => references.links.lookup(raw).is_some(),
        }
    }
}

struct InlineRange<'a> {
    end: usize,
    extensions: &'a mut ExtensionLookahead,
}

#[derive(Default)]
struct ExtensionLookahead {
    // Overlapping wiki openers share both the next bracket or line
    // boundary and its eligibility in this inline range.
    wiki: WikiLookahead,
    single_math: Option<SingleMathLookahead>,
    // Overlapping Liquid openers share the first possible closer.
    liquid_misses: [Range<usize>; 2],
}

#[derive(Default)]
struct WikiLookahead {
    body: Range<usize>,
    closes: bool,
}

struct SingleMathLookahead {
    /// No single-dollar closer starts at or after this boundary.
    limit: usize,
    /// From the first checked body offset to the next matching closer.
    matched: Range<usize>,
    in_code: bool,
    /// First possible label marker after the cached closer.
    next_label_marker: Option<usize>,
}

impl InlineRange<'_> {
    fn reborrow(&mut self) -> InlineRange<'_> {
        InlineRange {
            end: self.end,
            extensions: self.extensions,
        }
    }
}

struct LabelLookahead<'a> {
    emphasis_closers: SmallVec<[Span; 2]>,
    crossed_closes: SmallVec<[usize; 1]>,
    range: InlineRange<'a>,
}

struct LinkContext {
    start: usize,
    end: usize,
    depth: usize,
    image: bool,
    plain_label: bool,
    autolinks: LiteralAutolinks,
}

/// Length of each suffix known to contain no matching HTML terminator.
#[derive(Default)]
struct HtmlMisses {
    comment: usize,
    instruction: usize,
    cdata: usize,
    declaration: usize,
}

struct Parser<'a> {
    store: &'a mut InlineStore,
    input: &'a Input<'a>,
    source: &'a str,
    ticks: RunClosers<b'\x60'>,
    dollars: RunClosers<b'$'>,
    html_misses: HtmlMisses,
    /// Only the outer group can skip merging. Nested groups are folded as they close.
    needs_text_merge: bool,
    ascii: bool,
    /// Complete tokens found during label lookahead are reused when parsing its children.
    label_angles: HashMap<usize, (usize, AngleKind)>,
    /// Open non-image link labels while parsing their contents.
    link_openers: SmallVec<[usize; 2]>,
    /// Openers deactivated by an inner link or lacking a closing bracket.
    inactive_links: HashMap<usize, InactiveLink>,
    /// A still-open label suppresses bare URLs for the rest of the paragraph.
    url_end: usize,
    work: usize,
    options: &'a ParseOptions,
    table_cell: bool,
    references: &'a DefinitionIndex<'a>,
}
const INLINE_MARKER_BYTES: &[u8] = b"\\\n\x60*_~[$!<{";
const INLINE_MARKERS: AsciiByteSet = AsciiByteSet::new(INLINE_MARKER_BYTES);
const URL_MARKERS: AsciiByteSet = INLINE_MARKERS.with_bytes(b":.");
pub(super) const INLINE_CANDIDATES: AsciiByteSet = URL_MARKERS.with_bytes(b"@");
const PLAIN_LABEL_MARKERS: AsciiByteSet = INLINE_MARKERS.with_bytes(b"@]");
const LABEL_MARKERS: AsciiByteSet = AsciiByteSet::new(b"\\\x60<[]");
const LABEL_AND_EXTENSIONS: AsciiByteSet = LABEL_MARKERS.with_bytes(b"{$");
const LABEL_WITH_ALL: AsciiByteSet = LABEL_AND_EXTENSIONS.with_bytes(b"*_~");
const INLINE_STARTS_WITH_EMAIL: AsciiByteSet =
    autolink::EMAIL_LOCAL_BYTES.with_bytes(INLINE_MARKER_BYTES);

// Scan for punctuation, so ordinary words containing H or W don't
// interrupt the vectorized text scan. A URL prefix cannot cross a marker.
#[inline]
fn marker_or_url(bytes: &[u8], candidates: &AsciiByteSet) -> Option<usize> {
    let pos = candidates.find(bytes)?;
    if INLINE_MARKERS.contains(bytes[pos]) {
        return Some(pos);
    }
    scan_autolink_punctuation(bytes, pos, candidates)
}

// Keep the initial marker search small enough to inline in the text loop.
#[inline(never)]
fn scan_autolink_punctuation(
    bytes: &[u8],
    mut pos: usize,
    candidates: &AsciiByteSet,
) -> Option<usize> {
    // Only the plain-line check can encounter '@'. An email
    // requires a dot, so an isolated mention still counts as text.
    if bytes[pos] == b'@' {
        return URL_MARKERS.find(&bytes[pos + 1..]).map(|_| pos);
    }
    while matches!(bytes[pos], b'.' | b':') {
        if let Some(begin) = autolink::url_start(bytes, pos) {
            return Some(begin);
        }
        let next = pos + 1;
        pos = next + candidates.find(&bytes[next..])?;
    }
    Some(pos)
}

#[derive(Clone, Copy)]
struct LiteralAutolinks {
    urls: bool,
    emails: bool,
}

impl LiteralAutolinks {
    fn starts(self) -> &'static AsciiByteSet {
        if self.emails {
            &INLINE_STARTS_WITH_EMAIL
        } else {
            &INLINE_MARKERS
        }
    }

    #[inline]
    fn plain_len(self, bytes: &[u8], limit: usize) -> usize {
        if !self.urls || self.emails {
            return self.starts().find(&bytes[..limit]).unwrap_or(limit);
        }
        // The last byte within budget can start a URL. Look ahead through
        // its prefix, but only charge text within the original limit.
        let scan_end = bytes
            .len()
            .min(limit.saturating_add(autolink::MAX_PREFIX - 1));
        // Emails were ruled out for this range. Skip all mentions in the
        // same scan instead of probing the suffix at each '@'.
        marker_or_url(&bytes[..scan_end], &URL_MARKERS)
            .unwrap_or(limit)
            .min(limit)
    }
}

impl<'a> Parser<'a> {
    fn nodes(
        &mut self,
        span: Range<usize>,
        prefix: usize,
        depth: usize,
        link_opener: Option<usize>,
        mut autolinks: LiteralAutolinks,
        nodes: &mut PendingNodes,
    ) -> SmallVec<[Opening; 2]> {
        let Range { start, end } = span;
        if start == end {
            return SmallVec::new();
        }
        if depth >= self.options.limits.max_nesting || self.work == 0 {
            nodes.push(Inline {
                span: self.input.span(start, end),
                kind: InlineKind::Recovery(if self.work == 0 {
                    RecoveryReason::InlineWork
                } else {
                    RecoveryReason::Nesting
                }),
            });
            return SmallVec::new();
        }
        let bytes = self.input.text.as_bytes();
        let starts = autolinks.starts();
        let mut openings = SmallVec::new();
        let mut extensions = ExtensionLookahead::default();
        let mut wiki_targets = true;
        let mut range = InlineRange {
            end,
            extensions: &mut extensions,
        };
        let mut text_start = start;
        let mut p = start + prefix;
        while p < end {
            if link_opener.is_some() && self.link_openers.last().copied() != link_opener {
                nodes.clear();
                return SmallVec::new();
            }
            if self.work == 0 {
                if text_start < p {
                    nodes.push(Inline {
                        span: self.input.span(text_start, p),
                        kind: InlineKind::Text,
                    });
                }
                nodes.push(Inline {
                    span: self.input.span(p, end),
                    kind: InlineKind::Recovery(RecoveryReason::InlineWork),
                });
                return SmallVec::new();
            }
            if !starts.contains(bytes[p]) {
                // A literal character consumes one step, including a multibyte scalar.
                let limit = end.min(p.saturating_add(self.work));
                let limit = if self.ascii {
                    limit
                } else {
                    self.input.text.ceil_char_boundary(limit)
                };
                let len = autolinks.plain_len(&bytes[p..end], limit - p);
                self.work -= if self.ascii {
                    len
                } else {
                    self.input.text[p..p + len].chars().count()
                };
                p += len;
                // A match before the scan limit has at least one step left.
                // Dispatch it directly, including a possible URL prefix.
                if p == limit {
                    continue;
                }
            }
            self.work -= 1;
            let value = match bytes[p] {
                b'\\' if bytes.get(p + 1) == Some(&b'\n') && p + 1 < end => {
                    Some((p, p + 2, InlineKind::HardBreak))
                }
                b'\\' if p + 1 < end && bytes[p + 1].is_ascii_punctuation() => {
                    Some((p, p + 2, InlineKind::Escape))
                }
                b'\n' => {
                    let (spaces, kind) =
                        line_break(&bytes[text_start..p], self.options.syntax.dialect);
                    Some((p - spaces, p + 1, kind))
                }
                b'\x60' => {
                    let size = inline_run(bytes, p, end, &mut self.work);
                    if let Some(close) = self.code_closer(p, size, end) {
                        let code = crate::CodeSpan {
                            width: size as u32,
                            table_cell: self.table_cell,
                            dialect: self.options.syntax.dialect,
                        };
                        Some((p, close + size, InlineKind::CodeSpan(code)))
                    } else {
                        p += size;
                        continue;
                    }
                }
                b'*' | b'_' | b'~' => {
                    let size = inline_run(bytes, p, end, &mut self.work);
                    if self.can_delimit(bytes[p], size) {
                        let flanks = self.delimiter_flanks(p, size, bytes[p]);
                        if flanks == (false, false) {
                            p += size;
                            continue;
                        }
                        if text_start < p {
                            nodes.push(Inline {
                                span: self.input.span(text_start, p),
                                kind: InlineKind::Text,
                            });
                        }
                        self.delimiter(p, size, flanks, depth, &mut openings, nodes);
                        text_start = p + size;
                    }
                    p += size;
                    continue;
                }
                b'{' | b'$' => {
                    let (next, kind) = self.delimited_inline(p, range.reborrow());
                    let Some(kind) = kind else {
                        p = next;
                        continue;
                    };
                    Some((p, next, kind))
                }
                b'!' if p + 1 < end && bytes[p + 1] == b'[' => {
                    self.link(p, range.reborrow(), depth, true, &openings, autolinks)
                }
                b'[' => match bytes[..end].get(p + 1) {
                    Some(b'^') if self.options.syntax.extensions.footnotes => {
                        self.footnote_or_link(p, range.reborrow(), depth, &openings, autolinks)
                    }
                    Some(b'[')
                        if self.options.syntax.extensions.wiki_links
                            && let Some(wiki) = self.wiki_link(p, range.reborrow()) =>
                    {
                        let (_, next, _) = wiki;
                        if wiki_targets && matches!(bytes[..end].get(next), Some(b'(' | b']')) {
                            self.wiki_or_link(p, next, end, depth, autolinks, &mut wiki_targets)
                        } else {
                            Some(wiki)
                        }
                    }
                    _ => self.link(p, range.reborrow(), depth, false, &openings, autolinks),
                },
                b'<' => self.angle(p, end).map(|(next, kind)| {
                    let kind = match kind {
                        #[cfg(feature = "mdx")]
                        AngleKind::Jsx => InlineKind::Extension(InlineExtension::MdxJsx),
                        AngleKind::Html => InlineKind::Html,
                        AngleKind::Autolink => InlineKind::Autolink,
                    };
                    (p, next, kind)
                }),
                b if autolink::EMAIL_LOCAL_BYTES.contains(b) => {
                    // An opening underscore is still tentative. Parse the
                    // address after it, then attach any unpaired prefix when
                    // the surrounding delimiter stack is settled.
                    let previous = (p > start).then(|| bytes[p - 1]).filter(|&ch| {
                        ch != b'_'
                            || p != text_start
                            || !nodes
                                .last()
                                .is_some_and(|node| matches!(node.kind, InlineKind::Text))
                    });
                    autolink::literal(
                        &self.input.text[p..end],
                        previous,
                        autolinks,
                        || {
                            nodes.last().and_then(|node| {
                                (p == text_start + 1 && matches!(node.kind, InlineKind::Autolink))
                                    .then(|| span_text(self.source, node.span))
                            })
                        },
                        &mut self.work,
                    )
                    .filter(|link| {
                        if link.underscores == 0 {
                            return true;
                        }
                        let (opens, closes) =
                            self.delimiter_flanks(p + link.len, link.underscores, b'_');
                        closes
                            && self
                                .opener(&openings, b'_', link.underscores, opens)
                                .is_some()
                    })
                    .map(|link| (p, p + link.len, InlineKind::Autolink))
                }
                _ => None,
            };
            if let Some((begin, next, kind)) = value {
                if text_start < begin {
                    nodes.push(Inline {
                        span: self.input.span(text_start, begin),
                        kind: InlineKind::Text,
                    });
                }
                nodes.push(Inline {
                    span: self.input.span(begin, next),
                    kind,
                });
                text_start = next;
                p = next;
            } else {
                // Only ASCII start bytes reach the token dispatch above.
                if p >= self.url_end {
                    autolinks.urls = false;
                }
                p += 1;
                // literal() rejects every start preceded by an ASCII letter.
                // Charge the rest of this word without probing each letter.
                if bytes[p - 1].is_ascii_alphabetic() {
                    let limit = end.min(p.saturating_add(self.work));
                    let letters = bytes[p..limit]
                        .iter()
                        .take_while(|b| b.is_ascii_alphabetic())
                        .count();
                    self.work -= letters;
                    p += letters;
                }
            }
        }
        if text_start < end {
            nodes.push(Inline {
                span: self.input.span(text_start, end),
                kind: InlineKind::Text,
            });
        }
        openings
    }

    fn find(&mut self, start: usize, end: usize, needle: &str) -> Option<usize> {
        let hay = &self.input.text.as_bytes()[start..end];
        let limit = self.work.min(hay.len());
        let hit = hay[..limit]
            .windows(needle.len())
            .position(|w| w == needle.as_bytes());
        self.work = self.work.saturating_sub(hit.map_or(limit, |n| n + 1));
        hit.map(|n| start + n)
    }

    #[cold]
    fn footnote_or_link(
        &mut self,
        start: usize,
        range: InlineRange<'_>,
        depth: usize,
        openings: &SmallVec<[Opening; 2]>,
        autolinks: LiteralAutolinks,
    ) -> Option<(usize, usize, InlineKind)> {
        let bytes = self.input.text.as_bytes();
        let end = range.end;
        let body = start + 2;
        let limit = end.min(body.saturating_add(self.work));
        let length = match crate::footnote::scan_label(&bytes[body..limit]) {
            Ok(length) => length,
            Err(length) => {
                self.work -= length;
                return self.link(start, range, depth, false, openings, autolinks);
            }
        };
        self.work -= length;
        let next = body + length;
        let label = self.input.span(body, next - 1);
        if next < end
            && matches!(bytes[next], b'(' | b'[')
            && !matches!(self.inactive_links.get(&start), Some(InactiveLink::All))
            && !self
                .references
                .resolves_footnote(span_text(self.source, label))
            && let Some(link) = self.explicit_link_at(next - 1, end).or_else(|| {
                self.reference_link_at(start + 1, next - 1, end, false)
                    .filter(|link| link.target.may_resolve(self.references))
            })
        {
            return self.finish_link(
                LinkContext {
                    start,
                    end,
                    depth,
                    image: false,
                    plain_label: false,
                    autolinks,
                },
                link,
                &[],
            );
        }
        Some((
            start,
            next,
            InlineKind::Extension(InlineExtension::Footnote { label }),
        ))
    }

    fn wiki_or_link(
        &mut self,
        start: usize,
        next: usize,
        end: usize,
        depth: usize,
        autolinks: LiteralAutolinks,
        wiki_targets: &mut bool,
    ) -> Option<(usize, usize, InlineKind)> {
        let wiki = Some((
            start,
            next,
            InlineKind::Extension(InlineExtension::WikiLink),
        ));
        let bytes = self.input.text.as_bytes();
        // The final bracket of a nested label may follow the wiki closer.
        let extra = run(bytes, next - 1, end.min(next.saturating_add(self.work))) - 1;
        self.work -= extra;
        let close = next + extra - 1;
        let before = self.work;
        let Some(link) = self.explicit_link_at(close, end) else {
            // A failed target may have scanned the entire suffix. If it held
            // no closing parenthesis, later wiki links cannot own a target.
            let scanned = before - self.work;
            if close + 2 + scanned == end && !bytes[close + 2..end].contains(&b')') {
                *wiki_targets = false;
            }
            return wiki;
        };
        if matches!(self.inactive_links.get(&start), Some(InactiveLink::All)) {
            return None;
        }
        // A complete explicit link takes precedence only if the opening
        // bracket owns this target. An inner label can still own it instead.
        let mut lookahead = LabelLookahead {
            emphasis_closers: SmallVec::new(),
            crossed_closes: SmallVec::new(),
            range: InlineRange {
                end: close + 1,
                extensions: &mut ExtensionLookahead::default(),
            },
        };
        let (label_end, _) = self.scan_link_label(start + 1, &SmallVec::new(), &mut lookahead)?;
        if label_end != close {
            return if label_end < close { wiki } else { None };
        }
        self.finish_link(
            LinkContext {
                start,
                end,
                depth,
                image: false,
                plain_label: false,
                autolinks,
            },
            link,
            &[],
        )
    }

    fn wiki_link(
        &mut self,
        start: usize,
        range: InlineRange<'_>,
    ) -> Option<(usize, usize, InlineKind)> {
        let body = start + 2;
        let end = range.end;
        if body >= end {
            return None;
        }
        let bytes = self.input.text.as_bytes();
        let scan = &mut range.extensions.wiki;
        if !(scan.body.start..=scan.body.end).contains(&body) {
            let limit = end.min(body.saturating_add(self.work));
            let stop = memchr::memchr2(b']', b'\n', &bytes[body..limit]);
            self.work -= stop.map_or(limit - body, |n| n + 1);
            let close = body + stop.unwrap_or(limit - body);
            scan.body = (body..close).into();
            scan.closes = stop.is_some()
                && close + 2 <= end
                && &bytes[close..close + 2] == b"]]"
                && !self.closes_in_code(body, close, end, false);
        }
        let close = scan.body.end;
        (scan.closes
            && bytes[body..close]
                .iter()
                .any(|b| !matches!(b, b' ' | b'\t')))
        .then_some((
            start,
            close + 2,
            InlineKind::Extension(InlineExtension::WikiLink),
        ))
    }

    fn code_closer(&mut self, pos: usize, width: usize, end: usize) -> Option<usize> {
        let steps = self.options.limits.max_inline_steps.map(|_| &mut self.work);
        self.ticks.closing(&self.input.text, pos, width, end, steps)
    }

    fn delimited_inline(
        &mut self,
        p: usize,
        range: InlineRange<'_>,
    ) -> (usize, Option<InlineKind>) {
        let end = range.end;
        let bytes = self.input.text.as_bytes();
        let syntax = &self.options.syntax;
        if bytes[p] == b'$' {
            let width = inline_run(bytes, p, end, &mut self.work);
            let next = match (syntax.extensions.inline_math, width) {
                (InlineMath::Off, _) | (InlineMath::DoubleOrMore, 1) => None,
                (InlineMath::SingleOrMore, 1) => self.single_math(p, range),
                _ => self
                    .dollars
                    .closing(
                        &self.input.text,
                        p,
                        width,
                        end,
                        self.options.limits.max_inline_steps.map(|_| &mut self.work),
                    )
                    .filter(|&close| !self.closes_in_code(p + width, close, end, false))
                    .map(|close| close + width),
            };
            return match next {
                Some(next) => (
                    next,
                    Some(InlineKind::Extension(InlineExtension::Math {
                        width: width as u32,
                    })),
                ),
                None => (p + width, None),
            };
        }

        let liquid = syntax.extensions.liquid;
        #[cfg(feature = "mdx")]
        if syntax.dialect == Dialect::Mdx {
            let text = &self.input.text[p..end];
            if let Some((size, kind)) = crate::mdx::expression(text) {
                self.work = self.work.saturating_sub(size);
                return (p + size, Some(InlineKind::Extension(kind)));
            }
            if !liquid || !text.starts_with("{{") && !text.starts_with("{%") {
                // Protect the rest of the group on malformed JavaScript.
                self.work = self.work.saturating_sub(text.len());
                return (
                    end,
                    Some(InlineKind::Extension(InlineExtension::MdxExpression)),
                );
            }
        }
        if !liquid || p + 2 > end {
            return (p + 1, None);
        }
        let (index, close) = match bytes[p + 1] {
            b'{' => (0, "}}"),
            b'%' => (1, "%}"),
            _ => return (p + 1, None),
        };
        let misses = &mut range.extensions.liquid_misses[index];
        if misses.contains(&p) {
            return (p + 1, None);
        }
        let next = self.find(p + 2, end, close);
        if let Some(next) = next
            && !self.closes_in_code(p + 2, next, end, true)
        {
            return (
                next + close.len(),
                Some(InlineKind::Extension(InlineExtension::Liquid)),
            );
        }
        *misses = (p..next.unwrap_or(end)).into();
        (p + 1, None)
    }

    // Documentation often quotes the closing delimiter in a code span.
    // A complete pair inside the extension is harmless, but consuming just
    // its opener would change every subsequent backtick pairing.
    fn closes_in_code(&mut self, mut pos: usize, close: usize, end: usize, liquid: bool) -> bool {
        let bytes = self.input.text.as_bytes();
        if !bytes[pos..close].contains(&b'\x60') {
            return false;
        }
        while pos < close && self.work > 0 {
            self.work -= 1;
            match bytes[pos] {
                b'\\' => pos += 2,
                quote @ (b'\'' | b'"') if liquid => {
                    // A quoted Liquid argument can itself contain backticks.
                    pos += 1;
                    if let Some(n) = memchr::memchr(quote, &bytes[pos..close]) {
                        pos += n + 1;
                    }
                }
                b'\x60' => {
                    let width = inline_run(bytes, pos, close, &mut self.work);
                    if let Some(next) = self.code_closer(pos, width, end) {
                        if next > close {
                            return true;
                        }
                        pos = next + width;
                    } else {
                        pos += width;
                    }
                }
                _ => pos += 1,
            }
        }
        false
    }

    fn single_math(&mut self, p: usize, range: InlineRange<'_>) -> Option<usize> {
        let end = range.end;
        let bytes = self.input.text.as_bytes();
        let body = p + 1;
        if body >= end || bytes[body].is_ascii_whitespace() {
            return None;
        }
        let scan = range
            .extensions
            .single_math
            .get_or_insert(SingleMathLookahead {
                limit: end,
                matched: Range::default(),
                in_code: false,
                next_label_marker: None,
            });
        // A later single-dollar opener inside the checked interval was
        // already consumed as a run, an escape or a rejected closer.
        if scan.matched.contains(&body) {
            return (!scan.in_code).then_some(scan.matched.end + 1);
        }
        let limit = scan.limit;
        if body >= limit {
            return None;
        }
        let mut i = body;
        while i < limit && self.work > 0 {
            self.work -= 1;
            match bytes[i] {
                b'\\' => i = (i + 2).min(end),
                b'$' => {
                    let count = inline_run(bytes, i, end, &mut self.work);
                    let after = i + count;
                    if count == 1
                        && i > body
                        && !bytes[i - 1].is_ascii_whitespace()
                        && !bytes.get(after).is_some_and(u8::is_ascii_digit)
                    {
                        scan.matched = (body..i).into();
                        scan.in_code = self.closes_in_code(body, i, end, false);
                        scan.next_label_marker = None;
                        return (!scan.in_code).then_some(after);
                    }
                    i = after;
                }
                _ => i += 1,
            }
        }
        // A search from an earlier opener resumes at this body after consuming
        // the dollar as the end of a run or as an escaped byte.
        if i >= limit && self.work != 0 {
            scan.limit = body;
        }
        None
    }

    fn angle(&mut self, p: usize, end: usize) -> Option<(usize, AngleKind)> {
        if let Some(&(next, kind)) = self.label_angles.get(&p) {
            return (next <= end).then_some((next, kind));
        }
        let src = &self.input.text[p..end];
        let special = if let Some(body) = src.strip_prefix("<!--") {
            if body.starts_with('>') {
                return Some((p + 5, AngleKind::Html));
            }
            if body.starts_with("->") {
                return Some((p + 6, AngleKind::Html));
            }
            Some((b"-->".as_slice(), 4, &mut self.html_misses.comment))
        } else if src.starts_with("<?") {
            Some((b"?>".as_slice(), 2, &mut self.html_misses.instruction))
        } else if src.starts_with("<![CDATA[") {
            Some((b"]]>".as_slice(), 9, &mut self.html_misses.cdata))
        } else if starts_html_declaration(src) {
            Some((b">".as_slice(), 2, &mut self.html_misses.declaration))
        } else {
            None
        };
        if let Some((close, opening, missing)) = special {
            let start = p + opening;
            let suffix = self.input.text.len() - start;
            if suffix <= *missing {
                return None;
            }
            let limit = self.work.min(end - start);
            let bytes = &self.input.text.as_bytes()[start..start + limit];
            // All four terminators end in '>'. Charge through the first
            // byte of the match, as for other inline delimiter searches.
            for at in memchr::memchr_iter(b'>', bytes) {
                if bytes[..=at].ends_with(close) {
                    self.work -= at + 2 - close.len();
                    return Some((start + at + 1, AngleKind::Html));
                }
            }
            self.work -= limit;
            // A label can reuse a failed paragraph search. Only a search
            // that reached the end of the paragraph can rule out a closer.
            if limit == suffix {
                *missing = suffix;
            }
            return None;
        }

        let limit = src.len().min(self.work.saturating_add(1));
        #[cfg(feature = "mdx")]
        if self.options.syntax.dialect == Dialect::Mdx && crate::mdx::starts_tag(src) {
            let size = crate::mdx::tag_end(src).unwrap_or(src.len());
            self.work = self.work.saturating_sub(size);
            return Some((p + size, AngleKind::Jsx));
        }
        match html_tag(&src.as_bytes()[..limit]) {
            Ok(length) => {
                self.work = self.work.saturating_sub(length - 1);
                return Some((p + length, AngleKind::Html));
            }
            Err(inspected) => self.work = self.work.saturating_sub(inspected.saturating_sub(1)),
        }

        autolink::angle(src, &mut self.work).map(|length| (p + length, AngleKind::Autolink))
    }
    fn delimiter(
        &mut self,
        start: usize,
        width: usize,
        (can_open, can_close): (bool, bool),
        depth: usize,
        openings: &mut SmallVec<[Opening; 2]>,
        nodes: &mut PendingNodes,
    ) {
        let mark = self.input.text.as_bytes()[start];
        let mut right = start;
        while can_close && right < start + width && self.work != 0 {
            let Some(index) = self.opener(openings, mark, width, can_open) else {
                break;
            };
            let opening = &mut openings[index];
            let count = if mark == b'~' {
                width
            } else {
                opening.remaining.min(start + width - right).min(2)
            };
            opening.remaining -= count;
            right += count;
            let span = self.input.span(opening.start + opening.remaining, right);
            let first_child = opening.node + 1;
            let too_deep = nodes[first_child..].iter().any(|node| {
                inline_depth(self.store, node) + depth >= self.options.limits.max_nesting
            });
            let kind = if too_deep {
                self.store.rewind(opening.checkpoint);
                InlineKind::Recovery(RecoveryReason::Nesting)
            } else {
                let children = self
                    .store
                    .append(merged_text(self.source, &mut nodes[first_child..]));
                if mark == b'~' {
                    InlineKind::Delete(children)
                } else if count == 2 {
                    InlineKind::Strong(children)
                } else {
                    InlineKind::Emphasis(children)
                }
            };
            nodes.truncate(first_child);
            if opening.remaining == 0 {
                nodes.pop();
                openings.truncate(index);
            } else {
                nodes[opening.node].span = self
                    .input
                    .span(opening.start, opening.start + opening.remaining);
                openings.truncate(index + 1);
            }
            nodes.push(Inline { span, kind });
        }
        if right != start + width {
            // A delimiter left as text can meet the literal on either side.
            // Other tokens already separate the plain runs emitted by nodes().
            self.needs_text_merge = true;
            if can_open {
                openings.push(Opening {
                    mark,
                    start: right,
                    width,
                    remaining: start + width - right,
                    can_close,
                    node: nodes.len(),
                    checkpoint: self.store.checkpoint(),
                });
            }
            nodes.push(Inline {
                span: self.input.span(right, start + width),
                kind: InlineKind::Text,
            });
        }
    }

    fn can_delimit(&self, mark: u8, width: usize) -> bool {
        mark != b'~'
            || match self.options.syntax.extensions.strikethrough {
                Strikethrough::Off => false,
                Strikethrough::Double => width == 2,
                Strikethrough::SingleOrDouble => width <= 2,
            }
    }

    fn delimiter_flanks(&self, start: usize, width: usize, mark: u8) -> (bool, bool) {
        let flank_mark = if mark == b'~' && width == 1 {
            b'_'
        } else {
            mark
        };
        let text = &self.input.text;
        if self.ascii {
            let bytes = text.as_bytes();
            let before = start.checked_sub(1).map_or(b' ', |pos| bytes[pos]);
            let after = bytes.get(start + width).copied().unwrap_or(b' ');
            return flanking(
                char::from(flank_mark),
                classify_ascii_delimiter_neighbor(before),
                classify_ascii_delimiter_neighbor(after),
            );
        }
        delimiter_flanking(
            char::from(flank_mark),
            text[..start].chars().next_back(),
            text[start + width..].chars().next(),
        )
    }

    fn opener(
        &mut self,
        openings: &[Opening],
        mark: u8,
        width: usize,
        can_open: bool,
    ) -> Option<usize> {
        for (index, opening) in openings.iter().enumerate().rev() {
            self.work = self.work.checked_sub(1)?;
            if opening.mark != mark {
                continue;
            }
            let matches = if mark == b'~' {
                opening.width == width
            } else {
                emphasis_runs_match(opening.width, opening.can_close, width, can_open)
            };
            if matches {
                return Some(index);
            }
        }
        None
    }

    fn scan_link_label(
        &mut self,
        start: usize,
        openings: &SmallVec<[Opening; 2]>,
        lookahead: &mut LabelLookahead<'_>,
    ) -> Option<(usize, bool)> {
        let end = lookahead.range.end;
        let bytes = self.input.text.as_bytes();
        let limit = end.min(start.saturating_add(self.work));
        let plain = &bytes[start..limit];
        let length = PLAIN_LABEL_MARKERS.find(plain).unwrap_or(plain.len());
        let pos = start + length;
        self.work -= length;
        if pos == end {
            return Some((pos, false));
        }
        if self.work == 0 {
            return None;
        }
        if bytes[pos] == b']' {
            // The same scan found the boundary and ruled out inline syntax.
            self.work -= 1;
            return Some((pos, true));
        }
        let openings = openings.as_slice();
        let markers = if openings.is_empty() {
            &LABEL_AND_EXTENSIONS
        } else {
            &LABEL_WITH_ALL
        };
        self.scan_label_markers(pos, end, 0, openings, lookahead, markers)
            .map(|close| (close, false))
    }

    #[inline(never)]
    fn scan_label_markers(
        &mut self,
        mut pos: usize,
        end: usize,
        mut nested: usize,
        openings: &[Opening],
        lookahead: &mut LabelLookahead<'_>,
        markers: &AsciiByteSet,
    ) -> Option<usize> {
        let bytes = self.input.text.as_bytes();
        let mut pending = SmallVec::<[usize; 4]>::new();
        while pos < end {
            if self.work == 0 {
                return None;
            }
            if !markers.contains(bytes[pos]) {
                let limit = end.min(pos.saturating_add(self.work));
                let plain = &bytes[pos..limit];
                let n = markers.find(plain).unwrap_or(plain.len());
                pos += n;
                self.work -= n;
                continue;
            }
            self.work -= 1;
            match bytes[pos] {
                b'\\' => {
                    pos = (pos + 2).min(end);
                    continue;
                }
                b'\x60' => {
                    let n = inline_run(bytes, pos, end, &mut self.work);
                    pos = self.code_closer(pos, n, end).map_or(pos + n, |c| c + n);
                    continue;
                }
                mark @ (b'*' | b'_' | b'~') => {
                    let width = inline_run(bytes, pos, end, &mut self.work);
                    if self.can_delimit(mark, width) {
                        let (can_open, can_close) = self.delimiter_flanks(pos, width, mark);
                        if can_close && self.opener(openings, mark, width, can_open).is_some() {
                            lookahead
                                .emphasis_closers
                                .push(self.input.span(pos, pos + width));
                        }
                    }
                    pos += width;
                    continue;
                }
                b'<' => {
                    if let Some((next, kind)) = self.angle(pos, end) {
                        self.label_angles.insert(pos, (next, kind));
                        pos = next;
                        continue;
                    }
                }
                b'{' | b'$' => {
                    debug_assert_eq!(end, lookahead.range.end);
                    pos = self.skip_label_extension(pos, nested, lookahead)?;
                    continue;
                }
                b'[' => {
                    pending.push(pos);
                    nested += 1;
                }
                b']' if nested == 0 => break,
                b']' => {
                    pending.pop();
                    nested -= 1;
                    // Brackets in a nested link's destination or title cannot
                    // close the enclosing label.
                    if let Some(link) = self.explicit_link_at(pos, end) {
                        pos = link.next;
                        continue;
                    }
                }
                _ => {}
            }
            pos += 1;
        }
        if pos == bytes.len() && lookahead.crossed_closes.is_empty() {
            // The same scan proved that none of these inner openers can
            // close. Do not scan the suffix again for each literal bracket.
            for open in pending {
                self.inactive_links.insert(open, InactiveLink::All);
                if bytes[open - 1] == b'!' {
                    self.inactive_links.insert(open - 1, InactiveLink::All);
                }
            }
        }
        Some(pos)
    }

    #[cold]
    fn skip_label_extension(
        &mut self,
        pos: usize,
        nested: usize,
        lookahead: &mut LabelLookahead<'_>,
    ) -> Option<usize> {
        let (next, kind) = self.delimited_inline(pos, lookahead.range.reborrow());
        if kind.is_some() && self.find(pos, next, "]").is_some() {
            // An extension can extend beyond the link label. Find the bracket
            // that would close it if the extension were ordinary inline text.
            let literal =
                self.scan_label_markers(pos, next, nested, &[], lookahead, &LABEL_MARKERS)?;
            if literal < next {
                lookahead.crossed_closes.push(literal);
                if matches!(
                    kind,
                    Some(InlineKind::Extension(InlineExtension::Math { width: 1 }))
                ) && let Some(scan) = &mut lookahead.range.extensions.single_math
                {
                    // Candidate labels can resume after the same math closer.
                    // Share the plain run even when their label stacks differ.
                    return Some(*scan.next_label_marker.get_or_insert_with(|| {
                        let end = lookahead.range.end.min(next.saturating_add(self.work));
                        let bytes = &self.input.text.as_bytes()[next..end];
                        let plain = LABEL_WITH_ALL.find(bytes).unwrap_or(bytes.len());
                        self.work -= plain;
                        next + plain
                    }));
                }
            }
        }
        Some(next)
    }

    fn explicit_link_at(&mut self, label_end: usize, end: usize) -> Option<LinkCandidate<'a>> {
        let after = label_end + 1;
        if after >= end || self.input.text.as_bytes()[after] != b'(' {
            return None;
        }
        let (next, destination, title) = self.inline_link_fields(after + 1, end)?;
        Some(LinkCandidate {
            label_end,
            next,
            target: CandidateTarget::Inline { destination, title },
        })
    }

    fn link(
        &mut self,
        p: usize,
        range: InlineRange<'_>,
        depth: usize,
        image: bool,
        openings: &SmallVec<[Opening; 2]>,
        autolinks: LiteralAutolinks,
    ) -> Option<(usize, usize, InlineKind)> {
        let inactive = self.inactive_links.get(&p).copied();
        if matches!(inactive, Some(InactiveLink::All)) {
            return None;
        }
        let open = p + usize::from(image);
        let end = range.end;
        let mut lookahead = LabelLookahead {
            emphasis_closers: SmallVec::new(),
            crossed_closes: SmallVec::new(),
            range,
        };
        let (label_end, plain_label) = self.scan_link_label(open + 1, openings, &mut lookahead)?;
        if label_end == self.input.text.len() && lookahead.crossed_closes.is_empty() {
            self.url_end = self.url_end.min(p);
            if image {
                self.inactive_links.insert(open, InactiveLink::All);
            }
            return None;
        }
        let link = self.select_link_target(
            open + 1,
            label_end,
            end,
            &lookahead.crossed_closes,
            !matches!(inactive, Some(InactiveLink::Shortcut)),
        )?;
        self.finish_link(
            LinkContext {
                start: p,
                end,
                depth,
                image,
                plain_label,
                autolinks,
            },
            link,
            &lookahead.emphasis_closers,
        )
    }

    fn select_link_target(
        &mut self,
        label_start: usize,
        label_end: usize,
        end: usize,
        crossed_closes: &[usize],
        allow_shortcut: bool,
    ) -> Option<LinkCandidate<'a>> {
        if let Some(link) = self.explicit_link_at(label_end, end) {
            return Some(link);
        }
        if !crossed_closes.is_empty() {
            return self.select_crossed_target(
                label_start,
                label_end,
                end,
                crossed_closes,
                allow_shortcut,
            );
        }
        self.reference_link_at(label_start, label_end, end, allow_shortcut)
    }

    #[cold]
    fn select_crossed_target(
        &mut self,
        label_start: usize,
        label_end: usize,
        end: usize,
        crossed_closes: &[usize],
        allow_shortcut: bool,
    ) -> Option<LinkCandidate<'a>> {
        if let Some(link) = crossed_closes
            .iter()
            .find_map(|&close| self.explicit_link_at(close, end))
        {
            return Some(link);
        }
        let primary = self.reference_link_at(label_start, label_end, end, allow_shortcut);
        // Keep a resolvable reference after the opaque label. Otherwise a
        // reference at a crossed bracket can win if it has a definition.
        if primary
            .as_ref()
            .is_none_or(|link| !link.target.may_resolve(self.references))
        {
            for &close in crossed_closes {
                if let Some(link) = self.reference_link_at(label_start, close, end, allow_shortcut)
                    && link.target.may_resolve(self.references)
                {
                    return Some(link);
                }
            }
        }
        primary
    }

    fn finish_link(
        &mut self,
        context: LinkContext,
        link: LinkCandidate<'a>,
        mut emphasis_closers: &[Span],
    ) -> Option<(usize, usize, InlineKind)> {
        let LinkContext {
            start,
            end,
            depth,
            image,
            plain_label,
            autolinks,
        } = context;
        let LinkCandidate {
            label_end: pos,
            next,
            ref target,
        } = link;
        let open = start + usize::from(image);
        let bytes = self.input.text.as_bytes();
        let label = self.input.span(open + 1, pos);
        let mut children = PendingNodes::new();
        let raw = &self.input.text[open + 1..pos];
        let references = self.references;
        let mut resolved = None;
        let mut may_resolve = || *resolved.get_or_insert_with(|| target.may_resolve(references));
        // GFM skips bare URLs in bracketed labels. Emails can still become links
        // in ordinary text when a reference fails, or in an image description.
        let label_autolinks = LiteralAutolinks {
            urls: false,
            emails: !plain_label
                && autolinks.emails
                && autolink::has_email_candidate(raw.as_bytes())
                && (image || !may_resolve()),
        };
        let (label_openers, checkpoint) = if plain_label
            && !raw.is_empty()
            && depth + 1 < self.options.limits.max_nesting
            && self.work >= raw.len()
        {
            // The label scan already mapped the source span. Plain text charges
            // the same scalar budget as the ordinary inline traversal.
            self.work -= if self.ascii {
                raw.len()
            } else {
                raw.chars().count()
            };
            children.push(Inline {
                span: label,
                kind: InlineKind::Text,
            });
            (SmallVec::new(), None)
        } else {
            // Only the label's descendants need speculative storage.
            let checkpoint = self.store.checkpoint();
            let opener = (!image).then_some(open);
            if let Some(open) = opener {
                self.link_openers.push(open);
            }
            let openers = self.nodes(
                (open + 1..pos).into(),
                0,
                depth + 1,
                opener,
                label_autolinks,
                &mut children,
            );
            if let Some(open) = opener {
                if self.link_openers.last() != Some(&open) {
                    self.store.rewind(checkpoint);
                    return None;
                }
                self.link_openers.pop();
            }
            (openers, Some(checkpoint))
        };
        if let CandidateTarget::Reference { kind, raw } = target {
            let after = pos + 1;
            let full_reference = *kind == ReferenceKind::Full;
            let crosses_left = has_label_closer(self.store, &children, &mut emphasis_closers);
            let crosses_right = next < end && !label_openers.is_empty();
            let adjacent_target = *kind != ReferenceKind::Shortcut
                && next < end
                && matches!(bytes[next], b'(' | b'[');
            // Use the same candidate set as the ordinary inline scan. A
            // footnote may own the opening bracket itself.
            let competing_target = full_reference
                && (INLINE_CANDIDATES.find(raw.as_bytes()).is_some()
                    || self.options.syntax.extensions.footnotes && raw.starts_with('^'));
            // Only an unresolved reference can yield to another link. Don't
            // spend the inline budget on its neighbor before the lookup.
            let competing = crosses_left || crosses_right || competing_target;
            if (competing || adjacent_target)
                && !may_resolve()
                && (competing || self.overlapping_link(after, next, end))
            {
                // The second label has already failed resolution. It may still
                // introduce its own inline or full link when scanning resumes.
                if full_reference && !competing_target {
                    self.inactive_links
                        .entry(after)
                        .or_insert(InactiveLink::Shortcut);
                }
                if let Some(checkpoint) = checkpoint {
                    self.store.rewind(checkpoint);
                }
                return None;
            }
        }
        if !image && !self.link_openers.is_empty() && may_resolve() {
            self.inactive_links.extend(
                self.link_openers
                    .drain(..)
                    .map(|open| (open, InactiveLink::All)),
            );
        }
        Some(self.commit_link(start, image, label, link, &mut children))
    }

    fn commit_link(
        &mut self,
        start: usize,
        image: bool,
        label: Span,
        link: LinkCandidate<'a>,
        children: &mut [Inline],
    ) -> (usize, usize, InlineKind) {
        let LinkCandidate {
            label_end,
            next,
            target,
        } = link;
        let open = start + usize::from(image);
        let after = label_end + 1;
        let target = match target {
            CandidateTarget::Inline { destination, title } => LinkTarget::Inline {
                destination: self.input.span(destination.start, destination.end),
                title: title.map(|span| self.input.span(span.start, span.end)),
            },
            CandidateTarget::Reference { raw, kind } => LinkTarget::Reference {
                label: (kind != ReferenceKind::Shortcut)
                    .then(|| self.input.span(after + 1, next - 1)),
                identifier: self.store.push_identifier(raw),
                kind,
            },
        };
        let children = self.store.append(merged_text(self.source, children));
        // Each delimiter occupies one source byte, even across projected lines.
        let delimiters = |start, end| {
            let span = self.input.span(start, end);
            [
                Span::from(span.start..span.start + 1),
                Span::from(span.end - 1..span.end),
            ]
        };
        let link = self.store.push_link(Link {
            brackets: delimiters(open, after),
            target_delimiters: (next != after).then(|| delimiters(after, next)),
            label,
            children,
            target,
        });
        (
            start,
            next,
            if image {
                InlineKind::Image(link)
            } else {
                InlineKind::Link(link)
            },
        )
    }

    // A second label, even an empty one, can start a link with its own target.
    // Look up that target before keeping the unresolved reference as a source node.
    fn overlapping_link(&mut self, start: usize, after: usize, end: usize) -> bool {
        if self.input.text.as_bytes()[after] == b'(' {
            return self.inline_link_fields(after + 1, end).is_some();
        }
        self.reference_link_at(start + 1, after - 1, end, false)
            .is_some_and(|link| link.target.may_resolve(self.references))
    }

    fn inline_link_fields(&mut self, begin: usize, end: usize) -> Option<link::InlineTarget> {
        let limit = end.min(begin.saturating_add(self.work));
        match link::inline_target(&self.input.text.as_bytes()[..limit], begin) {
            Ok(fields) => {
                self.work -= fields.0 - begin;
                Some(fields)
            }
            Err(at) => {
                self.work = self.work.saturating_sub(at - begin);
                None
            }
        }
    }

    fn reference_link_at(
        &mut self,
        label_start: usize,
        close: usize,
        end: usize,
        allow_shortcut: bool,
    ) -> Option<LinkCandidate<'a>> {
        if close >= end {
            return None;
        }
        let text: &'a str = &self.input.text;
        let after = close + 1;
        let mut raw = label_start..close;
        let (next, kind) = if text.as_bytes()[after..end].first() == Some(&b'[')
            && let Some(second_close) = self.reference_label_end(after + 1, end)
        {
            let second = after + 1..second_close;
            let kind = if second.is_empty() {
                ReferenceKind::Collapsed
            } else {
                raw = second;
                ReferenceKind::Full
            };
            (second_close + 1, kind)
        } else {
            (after, ReferenceKind::Shortcut)
        };
        let raw = &text[raw];
        let (next, raw, kind) = match link::check_label(raw) {
            Ok(()) => (next, raw, kind),
            Err(_) if kind == ReferenceKind::Full => {
                let first = &text[label_start..close];
                link::check_label(first).ok()?;
                (after, first, ReferenceKind::Shortcut)
            }
            Err(_) => return None,
        };
        if !allow_shortcut && kind == ReferenceKind::Shortcut {
            return None;
        }
        let target = CandidateTarget::Reference { raw, kind };
        Some(LinkCandidate {
            label_end: close,
            next,
            target,
        })
    }

    fn reference_label_end(&mut self, mut pos: usize, end: usize) -> Option<usize> {
        let end = end.min(pos.saturating_add(link::MAX_LABEL_BYTES + 1));
        let bytes = self.input.text.as_bytes();
        while pos < end {
            self.work = self.work.checked_sub(1)?;
            match bytes[pos] {
                b'\\' => pos += 2,
                b'[' => return None,
                b']' => return Some(pos),
                _ => {
                    let start = pos + 1;
                    let limit = end.min(start.saturating_add(self.work));
                    let rest = &bytes[start..limit];
                    let plain = memchr::memchr3(b'\\', b'[', b']', rest).unwrap_or(rest.len());
                    pos = start + plain;
                    self.work -= plain;
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy)]
enum AngleKind {
    #[cfg(feature = "mdx")]
    Jsx,
    Html,
    Autolink,
}

/// A delimiter closes earlier runs before it can open a new one. An
/// unresolved label can hide such a closer inside a tentative emphasis
/// pair. Walk the candidate runs and the children in source order.
fn has_label_closer(store: &InlineStore, children: &[Inline], candidates: &mut &[Span]) -> bool {
    for child in children {
        while candidates
            .first()
            .is_some_and(|span| span.end <= child.span.start)
        {
            *candidates = &candidates[1..];
        }
        let Some(candidate) = candidates.first() else {
            break;
        };
        if candidate.start >= child.span.end {
            continue;
        }
        match child.kind {
            InlineKind::Text => return true,
            InlineKind::Emphasis(group) | InlineKind::Strong(group) | InlineKind::Delete(group)
                if candidate.start <= child.span.start
                    || has_label_closer(store, store.nodes(group), candidates) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

struct Opening {
    mark: u8,
    start: usize,
    width: usize,
    remaining: usize,
    can_close: bool,
    node: usize,
    checkpoint: Checkpoint,
}

fn inline_depth(store: &InlineStore, node: &Inline) -> usize {
    let group = match node.kind {
        InlineKind::Emphasis(nodes) | InlineKind::Strong(nodes) | InlineKind::Delete(nodes) => {
            nodes
        }
        InlineKind::Link(id) | InlineKind::Image(id) => store.link(id).children,
        _ => return 0,
    };
    1 + store
        .nodes(group)
        .iter()
        .map(|child| inline_depth(store, child))
        .max()
        .unwrap_or_default()
}

/// Coalesce adjacent physical text and unpaired email prefixes before
/// publishing a sibling group.
fn merged_text<'a>(source: &str, nodes: &'a mut [Inline]) -> &'a [Inline] {
    if nodes.len() < 2 {
        return nodes;
    }
    let mut written = 1;
    for index in 1..nodes.len() {
        let (before, rest) = nodes.split_at_mut(index);
        let node = &mut rest[0];
        let last = &mut before[written - 1];
        if matches!(last.kind, InlineKind::Text) && last.span.end == node.span.start {
            if matches!(node.kind, InlineKind::Text) {
                last.span.end = node.span.end;
                continue;
            }
            if matches!(node.kind, InlineKind::Autolink)
                && span_text(source, last.span).ends_with('_')
                && autolink::accepts_email_prefix(span_text(source, node.span))
            {
                let prefix = span_text(source, last.span).trim_end_matches('_');
                last.span.end = last.span.start + prefix.len() as u32;
                node.span.start = last.span.end;
                written -= usize::from(prefix.is_empty());
            }
        }
        if written != index {
            before[written] = *node;
        }
        written += 1;
    }
    &nodes[..written]
}

pub(crate) fn starts_html_declaration(source: &str) -> bool {
    matches!(source.as_bytes(), [b'<', b'!', byte, ..] if byte.is_ascii_alphabetic())
}

/// Source offsets of asterisks that prevent an opening tag from parsing.
/// Changing one to an underscore can turn it into an attribute name.
/// Pass the lines and span containing the inline content.
pub fn html_attribute_markers(source: &str, lines: &[SourceLine], span: Span) -> Vec<u32> {
    let mut stops = Vec::new();
    let text = span_text(source, span);
    if !text.contains('<') || !text.contains('>') {
        return stops;
    }
    let input = if text.contains(['\r', '\n']) {
        let first = lines.partition_point(|line| line.raw.end < span.start);
        let last = lines.partition_point(|line| line.raw.start < span.end);
        Input::for_inlines(source, &lines[first..last], &mut Projection::default())
    } else {
        Input::direct(text, span.start)
    };
    let Some(end) = input.text.rfind('>') else {
        return stops;
    };
    // Scan disjoint prefixes even when many tags are incomplete.
    let bytes = input.text.as_bytes();
    let mut openers = memchr::memchr_iter(b'<', &bytes[..end]).peekable();
    while let Some(start) = openers.next() {
        let limit = openers.peek().copied().unwrap_or(end);
        let tag = &bytes[start..limit];
        if let Err(stop) = html_tag(tag)
            && tag.get(stop) == Some(&b'*')
        {
            let offset = start + stop;
            stops.push(input.span(offset, offset + 1).start);
        }
    }
    stops
}

/// Scan one ordinary HTML tag and report its byte length or the inspected prefix.
pub(crate) fn html_tag(bytes: &[u8]) -> Result<usize, usize> {
    let mut pos = 1;
    let closing = bytes.get(pos) == Some(&b'/');
    pos += usize::from(closing);
    if !bytes.get(pos).is_some_and(u8::is_ascii_alphabetic) {
        return Err(pos);
    }
    pos += 1;
    while bytes
        .get(pos)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    {
        pos += 1;
    }
    if closing {
        pos = skip_html_space(bytes, pos);
        return if bytes.get(pos) == Some(&b'>') {
            Ok(pos + 1)
        } else {
            Err(pos)
        };
    }

    loop {
        let before_space = pos;
        pos = skip_html_space(bytes, pos);
        match bytes.get(pos) {
            Some(b'>') => return Ok(pos + 1),
            Some(b'/') if bytes.get(pos + 1) == Some(&b'>') => return Ok(pos + 2),
            Some(byte)
                if pos > before_space
                    && (byte.is_ascii_alphabetic() || matches!(byte, b'_' | b':')) =>
            {
                pos += 1;
            }
            _ => return Err(pos),
        }
        while bytes.get(pos).is_some_and(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':' | b'.' | b'-')
        }) {
            pos += 1;
        }
        let equals = skip_html_space(bytes, pos);
        if bytes.get(equals) != Some(&b'=') {
            continue;
        }
        pos = skip_html_space(bytes, equals + 1);
        if let Some(&quote @ (b'\'' | b'"')) = bytes.get(pos) {
            pos += 1;
            while bytes.get(pos).is_some_and(|&byte| byte != quote) {
                pos += 1;
            }
            if bytes.get(pos) != Some(&quote) {
                return Err(pos);
            }
            pos += 1;
        } else {
            let start = pos;
            while bytes.get(pos).is_some_and(|byte| {
                !matches!(
                    byte,
                    b' ' | b'\t' | b'\r' | b'\n' | b'\'' | b'"' | b'=' | b'<' | b'>' | b'\x60'
                )
            }) {
                pos += 1;
            }
            if pos == start {
                return Err(pos);
            }
        }
    }
}

fn skip_html_space(bytes: &[u8], mut pos: usize) -> usize {
    while matches!(bytes.get(pos), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        pos += 1;
    }
    pos
}

/// Whether a delimiter run between these characters can open and can close, in that order.
/// An underscore also observes CommonMark's restriction on intraword emphasis.
pub fn delimiter_flanking(mark: char, prev: Option<char>, next: Option<char>) -> (bool, bool) {
    flanking(
        mark,
        classify_delimiter_neighbor(prev.unwrap_or(' ')),
        classify_delimiter_neighbor(next.unwrap_or(' ')),
    )
}

fn classify_delimiter_neighbor(ch: char) -> (bool, bool) {
    if ch.is_ascii() {
        return classify_ascii_delimiter_neighbor(ch as u8);
    }
    match ch.general_category_group() {
        GeneralCategoryGroup::Punctuation | GeneralCategoryGroup::Symbol => (false, true),
        GeneralCategoryGroup::Separator => (
            ch.general_category() == GeneralCategory::SpaceSeparator,
            false,
        ),
        _ => (false, false),
    }
}

fn classify_ascii_delimiter_neighbor(byte: u8) -> (bool, bool) {
    (byte.is_ascii_whitespace(), byte.is_ascii_punctuation())
}

fn flanking(mark: char, (pw, pp): (bool, bool), (nw, np): (bool, bool)) -> (bool, bool) {
    let left = !nw && (!np || pw || pp);
    let right = !pw && (!pp || nw || np);
    if mark == '_' {
        (left && (!right || pp), right && (!left || np))
    } else {
        (left, right)
    }
}

/// Apply CommonMark's multiple-of-three rule to two flanking emphasis runs of the same marker.
/// Widths are those of the original runs, including any markers already consumed.
pub fn emphasis_runs_match(
    open: usize,
    open_can_close: bool,
    close: usize,
    close_can_open: bool,
) -> bool {
    !(open_can_close || close_can_open) || open % 3 + close % 3 != 3
}

// The caller has already charged the first marker.
fn inline_run(bytes: &[u8], start: usize, end: usize, work: &mut usize) -> usize {
    let limit = (start + 1).saturating_add(*work).min(end);
    let width = run(bytes, start, limit);
    *work -= width - 1;
    width
}

pub(crate) fn run(bytes: &[u8], start: usize, end: usize) -> usize {
    let Some((&first, rest)) = bytes[start..end].split_first() else {
        return 0;
    };
    1 + rest.iter().take_while(|&&b| b == first).count()
}
