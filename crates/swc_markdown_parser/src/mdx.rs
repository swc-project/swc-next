//! MDX leaves keep their original spelling. Only the host knows whether to
//! format JavaScript, but it needs an unambiguous boundary before Markdown
//! delimiters and reference definitions can be recognized.
use swc_next_allocator::Allocator;
use swc_next_ecma_parser::{
    CommentMode, Lang, ModuleStatus, NoTokenParserConfig, Options, Parser, TokenParserConfig,
    TokenReader, TokenTag,
};
use swc_next_simd::memchr::{AsciiByteSet, memchr4};

use crate::{
    BlockEvent, Dialect, Ignore, InlineExtension, MdxJsxContent, SourceLine,
    block::PreviousModules,
    inline::{self, RunClosers},
};

/// A container prefix (in particular the `>` of a quote) is not part
/// of a multiline JSX tag or a JavaScript expression. Project at most once
/// per container. Only line counts escape this view, so events still use
/// the original physical rows.
pub(super) struct Projection {
    text: String,
    lines: Vec<SourceLine>,
}

impl Projection {
    pub(super) fn new(source: &str, lines: &[SourceLine]) -> Option<Self> {
        if lines.len() < 2
            || !lines[..lines.len() - 1]
                .iter()
                .any(|line| memchr::memchr2(b'<', b'{', line.content_bytes(source)).is_some())
            || crate::source::contiguous_content(source, lines).is_some()
        {
            return None;
        }
        let mut text = String::new();
        let mut rows = Vec::with_capacity(lines.len());
        for line in lines {
            let start = text.len() as u32;
            text.push_str(line.content_text(source));
            let content = (start..text.len() as u32).into();
            rows.push(SourceLine {
                content,
                raw: content,
                ending_offsets: 1,
                ..*line
            });
            text.push('\n');
        }
        Some(Self { text, lines: rows })
    }

    pub(super) fn from(&self, start: usize) -> (&str, &[SourceLine]) {
        (&self.text, &self.lines[start..])
    }
}

pub(super) fn starts_tag(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('<') else {
        return false;
    };
    let name = rest.strip_prefix('/').unwrap_or(rest);
    name.starts_with('>')
        || name.starts_with(|ch: char| ch.is_alphabetic() || matches!(ch, '_' | '$'))
}

struct FlowRun {
    end: usize,
    prose: bool,
    has_tag: bool,
    depth_change: isize,
    content: MdxJsxContent,
    /// The only tag in this run, if it opens an element at the start.
    opening: Option<Tag>,
}

impl MdxJsxContent {
    // A later text line must not erase an earlier explicit space child.
    fn include(&mut self, child: Self) {
        if *self == Self::Flow || child == Self::SignificantWhitespace {
            *self = child;
        }
    }

    fn after<'a>(&mut self, tail: &'a str, after_opening_or_expression: bool) -> &'a str {
        let rest = tail.trim_start_matches([' ', '\t']);
        if rest.len() != tail.len() && rest.starts_with(['<', '{']) {
            // JSX printers may turn layout gaps at element boundaries
            // into explicit space expressions, adding children in MDX.
            if after_opening_or_expression || rest.starts_with("</") {
                *self = Self::SignificantWhitespace;
            } else if *self == Self::Flow {
                *self = Self::InlineText;
            }
        }
        rest
    }
}

/// A flow tag can be followed by another tag or an expression. After an
/// expression only a tag can continue the run on the same line.
fn flow_run(text: &str) -> Option<FlowRun> {
    let mut rest = text;
    let mut opening = None;
    let mut has_tag = false;
    let mut depth_change = 0;
    let mut content = MdxJsxContent::Flow;
    loop {
        if rest.starts_with('{') {
            let expr = scan_expression(rest)?;
            content.include(expr.content);
            rest = content.after(&rest[expr.end..], true);
        }
        if !starts_tag(rest) {
            break;
        }
        has_tag = true;
        let tag = scan_tag(rest)?;
        let (head, tail) = rest.split_at(tag.end);
        let closes = head.starts_with("</");
        let opens = !closes && !head.ends_with("/>");
        depth_change += isize::from(opens) - isize::from(closes);
        opening = (rest.len() == text.len() && opens).then_some(tag);
        rest = content.after(tail, opens);
    }
    Some(FlowRun {
        end: text.len() - rest.len(),
        prose: !rest.is_empty() && !rest.starts_with(['\r', '\n']),
        has_tag,
        depth_change,
        content,
        opening,
    })
}

/// A container can inspect a single projected row before it has the whole
/// paragraph. Avoid parsing JavaScript when the row is unambiguous.
pub(super) fn continues_on_line(source: &str, line: SourceLine, liquid: bool) -> Option<bool> {
    let text = line.content_text(source);
    if text.starts_with('{') {
        let text = text.trim_end_matches([' ', '\t']);
        if !text.ends_with(['}', '>']) {
            // No complete flow run. Liquid can still span rows.
            return None;
        }
        // When the first closing brace is the final Liquid delimiter, both
        // grammars agree on the boundary, even if the JavaScript is invalid.
        if liquid
            && text.starts_with("{{")
            && let Some(body) = text.strip_suffix("}}")
            && !body.contains('}')
        {
            return Some(false);
        }
    }
    continues_paragraph(source, std::slice::from_ref(&line))
}

/// An MDX flow run can start on a lazy continuation. Subsequent rows must
/// carry the container prefix. Return the number of protected rows after
/// the opener and whether prose resumes on the closing row.
pub(super) fn container_flow(
    source: &str,
    text: &str,
    following: impl Iterator<Item = SourceLine>,
) -> (usize, bool) {
    if let Some(run) = flow_run(text) {
        return (0, run.prose);
    }
    let mut projected = text.to_owned();
    let mut next_probe = 0;
    let mut count = 0;
    let mut rows = following.take_while(|line| !line.lazy).peekable();
    while let Some(row) = rows.next() {
        count += 1;
        projected.push('\n');
        projected.push_str(row.content_text(source));
        // Grow the probe geometrically even when a long JS expression
        // contains many potential tag closers.
        if projected.len() < next_probe && rows.peek().is_some() {
            continue;
        }
        if let Some(run) = flow_run(&projected) {
            let rows = memchr::memchr_iter(b'\n', &projected.as_bytes()[..run.end]).count();
            return (rows, run.prose);
        }
        next_probe = projected.len().saturating_mul(2);
    }
    // An unclosed run cannot accept a lazy row. Keep the projected suffix
    // opaque so malformed openers in it do not rescan the same lines.
    (count, false)
}

pub(super) fn continues_paragraph(source: &str, lines: &[SourceLine]) -> Option<bool> {
    let text = lines[0]
        .content_text(source)
        .trim_start_matches([' ', '\t']);
    let tag = starts_tag(text);
    if !tag && !text.starts_with('{') {
        return None;
    }
    let start = lines[0].content.end as usize - text.len();
    let tail = &source[start..lines.last()?.content.end as usize];
    match flow_run(tail) {
        Some(run) => Some(run.prose),
        None => tag.then_some(false),
    }
}

fn comment(text: &str) -> Option<&str> {
    let body = text
        .strip_prefix('{')?
        .strip_suffix('}')?
        .trim()
        .strip_prefix("/*")?;
    let comment = body.strip_suffix("*/")?;
    (!comment.contains("*/")).then(|| comment.trim())
}

fn ignore(text: &str) -> Option<Ignore> {
    match comment(text.trim_end())? {
        "prettier-ignore" => Some(Ignore::Next),
        "prettier-ignore-start" => Some(Ignore::Start),
        "prettier-ignore-end" => Some(Ignore::End),
        _ => None,
    }
}

fn javascript<'a>(allocator: &'a Allocator, text: &'a str) -> Parser<'a> {
    let options = Options {
        lang: Lang::Jsx,
        comments: CommentMode::None,
        ..Default::default()
    };
    Parser::init(allocator, text, options, NoTokenParserConfig)
}

struct Expression {
    end: usize,
    content: MdxJsxContent,
}

#[inline(never)]
fn scan_expression(text: &str) -> Option<Expression> {
    // A lone block comment contains no JS tokens. Check only the first
    // possible terminator and let the parser handle any interior stars or
    // trailing expression. Without a star the comment cannot close.
    if let Some(body) = text.strip_prefix("{/*") {
        let star = memchr::memchr(b'*', body.as_bytes())?;
        if let Some(rest) = body[star..].strip_prefix("*/}") {
            return Some(Expression {
                end: text.len() - rest.len(),
                content: MdxJsxContent::Flow,
            });
        }
    }

    let allocator = Allocator::default();
    let (end, string) = javascript(&allocator, text).expression_container()?;
    Some(Expression {
        end: end as usize,
        content: if string == Some(" ") {
            MdxJsxContent::SignificantWhitespace
        } else {
            MdxJsxContent::Flow
        },
    })
}

pub(super) fn expression(text: &str) -> Option<(usize, InlineExtension)> {
    let end = scan_expression(text)?.end;
    let kind = if comment(&text[..end]).is_some() {
        InlineExtension::MdxComment
    } else {
        InlineExtension::MdxExpression
    };
    Some((end, kind))
}

pub(super) fn tag_end(text: &str) -> Option<usize> {
    Some(scan_tag(text)?.end)
}

struct Tag {
    end: usize,
    first_value: Option<std::ops::Range<usize>>,
}

impl Tag {
    /// A name and at most one attribute. Skip the scanned attribute value
    /// so whitespace in strings or expressions never counts as a separator.
    fn simple_opening(&self, text: &str) -> bool {
        let mut head = &text[1..self.end - 1];
        if let Some(value) = &self.first_value {
            if !text[value.end..self.end - 1].trim().is_empty() {
                return false;
            }
            head = text[1..value.start].trim_end();
            let Some(named) = head.strip_suffix('=') else {
                return !head.contains([' ', '\t']);
            };
            head = named;
        }
        head.split_ascii_whitespace().nth(2).is_none()
    }
}

/// Read a single tag, without interpreting its Markdown children as JSX.
fn scan_tag(text: &str) -> Option<Tag> {
    const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"<>'\"{");
    let bytes = text.as_bytes();
    let mut pos = 1;
    let mut first_value = None;
    while let Some(offset) = SPECIAL.find(&bytes[pos..]) {
        pos += offset;
        let start = pos;
        match bytes[pos] {
            b'>' => {
                return Some(Tag {
                    end: pos + 1,
                    first_value,
                });
            }
            quote @ (b'\'' | b'"') => pos += memchr::memchr(quote, &bytes[pos + 1..])? + 2,
            b'{' => pos += scan_expression(&text[pos..])?.end,
            _ => return None,
        }
        first_value.get_or_insert(start..pos);
    }
    None
}

/// Scan only when a line would interrupt the paragraph. Resume after the
/// last protected token, even if another tag starts on its closing line.
pub(super) fn continued_inline(
    source: &str,
    lines: &[SourceLine],
    next: usize,
    cursor: &mut usize,
) -> Option<usize> {
    let start = *cursor;
    let stop = lines[next - 1].content.end as usize;
    *cursor = lines[next].content.start as usize;
    // Markdown code spans must close within the candidate paragraph.
    // JSX and JS can instead consume the prospective block opener.
    let tail = &source[start..lines.last()?.content.end as usize];
    let bytes = &tail.as_bytes()[..stop - start];
    let mut ticks = RunClosers::<b'\x60'>::default();
    let mut pos = 0;
    while let Some(offset) = memchr4(b'<', b'{', b'\\', b'\x60', &bytes[pos..]) {
        pos += offset;
        match bytes[pos] {
            b'\\' => {
                pos += 1 + usize::from(bytes.get(pos + 1).is_some_and(u8::is_ascii_punctuation))
            }
            b'\x60' => {
                let width = inline::run(bytes, pos, bytes.len());
                pos = ticks
                    .closing(tail, pos, width, bytes.len(), None)
                    .unwrap_or(pos)
                    + width;
            }
            b'<' if starts_tag(&tail[pos..]) => pos += tag_end(&tail[pos..])?,
            b'{' => pos += scan_expression(&tail[pos..])?.end,
            _ => pos += 1,
        }
        if pos > bytes.len() {
            *cursor = start + pos;
            return Some(next + through(&lines[next..], *cursor));
        }
    }
    None
}

/// Whether a new block at the document margin opens an MDX module.
/// The separator must be an ASCII space, even when a tab would be valid JavaScript.
#[inline]
pub fn starts_mdx_esm(text: &str) -> bool {
    text.starts_with("import ") || text.starts_with("export ")
}

fn through(lines: &[SourceLine], offset: usize) -> usize {
    if offset <= lines[0].content.end as usize {
        return 1;
    }
    lines.partition_point(|line| (line.content.end as usize) < offset) + 1
}

// Each MDX module sees imports from earlier modules, but not their
// other declarations. Build the index only for a potentially local
// export and inspect each preceding document block at most once.
#[derive(Default)]
pub(super) struct Imports {
    through: u32,
    names: std::collections::HashSet<String>,
}

#[inline(never)]
fn imported(
    modules: PreviousModules<'_>,
    imports: &mut Option<Box<Imports>>,
    start: u32,
    name: &str,
) -> bool {
    if start == 0 {
        return false;
    }
    let imports = imports.get_or_insert_default();
    if imports.through < start {
        for text in modules.since(imports.through) {
            if text.contains("import") {
                imports.extend(text);
            }
        }
        imports.through = start;
    }
    imports.names.contains(name)
}

impl Imports {
    fn extend(&mut self, text: &str) {
        let allocator = Allocator::default();
        let parsed = javascript(&allocator, text).parse();
        parsed.import_bindings(&mut |name| {
            self.names.insert(name.to_owned());
        });
    }
}

// A forward export can be completed by a source clause or another
// declaration. Keep unrelated Markdown after a malformed module. Do
// not scan through comments here: a later probe owns their contents.
fn module_complete(status: ModuleStatus, tail: &str) -> bool {
    match status {
        ModuleStatus::Complete => true,
        ModuleStatus::Incomplete => false,
        ModuleStatus::UnresolvedExport => {
            let next = tail.trim_start();
            if next.starts_with("//") || next.starts_with("/*") {
                return false;
            }
            let allocator = Allocator::default();
            let mut tokens = TokenReader::new(&allocator, next, Default::default());
            match tokens.read(0) {
                Some(token) if token.tag() == TokenTag::From => !next[token.end() as usize..]
                    .trim_start()
                    .starts_with(['\'', '"', '/']),
                Some(token) => !matches!(
                    token.tag(),
                    TokenTag::Import | TokenTag::Export | TokenTag::Semicolon
                ),
                None => true,
            }
        }
    }
}

// One JavaScript parse rules out separators inside tokens, comments and
// nested expressions. Check only the ambiguous prefixes, in source order.
fn module_end(
    source: &str,
    end: usize,
    earlier: &mut [std::ops::Range<u32>],
    bytes: u64,
    probed: &mut u64,
    is_bound: &mut dyn FnMut(&str) -> bool,
) -> Result<Option<u32>, crate::RecoveryReason> {
    let mut charge = |size| {
        *probed += size;
        (*probed <= 8 * bytes.max(1024))
            .then_some(())
            .ok_or(crate::RecoveryReason::EmbeddedWork)
    };
    charge(bytes)?;
    let (text, tail) = source.split_at(end);
    let allocator = Allocator::default();
    if earlier.is_empty() {
        let status = javascript(&allocator, text).module_prefixes(&mut [], is_bound);
        return Ok(module_complete(status, tail).then_some(text.len() as u32));
    }

    let options = Options {
        lang: Lang::Jsx,
        ..Default::default()
    };
    let status = Parser::init(&allocator, text, options, TokenParserConfig)
        .module_prefixes(earlier, is_bound);
    for range in earlier.iter().filter(|r| !r.is_empty()) {
        let prefix = &text[range.start as usize..range.end as usize];
        // Charge only the statement that still needs a parse.
        let crlf = memchr::memchr_iter(b'\r', prefix.as_bytes())
            .filter(|&i| prefix.as_bytes().get(i + 1) == Some(&b'\n'))
            .count();
        charge((prefix.len() - crlf) as u64)?;
        let allocator = Allocator::default();
        let parser = javascript(&allocator, prefix);
        let complete = if range.start == 0 {
            module_complete(
                parser.module_prefixes(&mut [], is_bound),
                &source[range.end as usize..],
            )
        } else {
            !parser.module_needs_more_input()
        };
        if complete {
            return Ok(Some(range.end));
        }
    }
    Ok(module_complete(status, tail).then_some(text.len() as u32))
}

// Probe the first two separators directly. After that, double the
// window in bytes so the sum of full probes stays linear, even for an
// unterminated declaration. Never look ahead by more than one window.
fn module_lines(
    source: &str,
    lines: &[SourceLine],
    is_bound: &mut dyn FnMut(&str) -> bool,
) -> (usize, BlockEvent) {
    let start = lines[0].content.start;
    let mut direct = 2;
    let mut probed = 0;
    let mut prefix = 0u64;
    let mut bytes = 0;
    let mut limit = 0;
    let mut after_blank = false;
    let mut candidates = smallvec::SmallVec::<[std::ops::Range<u32>; 4]>::new();
    for (n, line) in lines.iter().enumerate() {
        let first = line.first_content_byte(source);
        let blank = first.is_none();
        if !after_blank
            && (blank
                || first == Some(b'{') && ignore(line.content_text(source).trim_start()).is_some())
        {
            if direct != 0 {
                direct -= 1;
                probed += prefix;
                let text = &source[start as usize..line.content.start as usize];
                let status =
                    javascript(&Allocator::default(), text).module_prefixes(&mut [], is_bound);
                if module_complete(status, &source[line.content.start as usize..]) {
                    return (n, BlockEvent::MdxEsm);
                }
            } else {
                if candidates.is_empty() {
                    limit = prefix * 2;
                }
                candidates.push(0..line.content.start - start);
                bytes = prefix;
            }
        }
        // Count each line ending once so normalizing CRLF cannot change
        // the recovery decision on the next formatting pass.
        prefix += u64::from(line.content.end - line.content.start) + 1;
        after_blank = blank;
        if candidates.is_empty() || prefix < limit && n + 1 < lines.len() {
            continue;
        }
        let end = candidates.pop().unwrap().end;
        match module_end(
            &source[start as usize..],
            end as usize,
            &mut candidates,
            bytes,
            &mut probed,
            is_bound,
        ) {
            Ok(Some(offset)) => {
                let len = lines[..=n].partition_point(|line| line.content.start < start + offset);
                return (len, BlockEvent::MdxEsm);
            }
            Ok(None) => candidates.clear(),
            Err(reason) => return (lines.len(), BlockEvent::Recovery(reason)),
        }
    }
    (lines.len(), BlockEvent::MdxEsm)
}

impl FlowRun {
    /// Keep a simple text element inside its JSX parent only when all of its
    /// text is plain under every Markdown extension. Include character
    /// references, which can be emitted separately by a syntax sink.
    fn text_child(&self, text: &str) -> Option<MdxJsxContent> {
        const MARKERS: AsciiByteSet = inline::INLINE_CANDIDATES.with_bytes(b"&");
        let tag = self.opening.as_ref()?;
        if !tag.simple_opening(text) {
            return None;
        }
        let mut content = self.content;
        content.include(MdxJsxContent::InlineText);
        let rest = &text[self.end..];
        let mut tail = &rest[MARKERS.find(rest.as_bytes())?..];
        if tail.starts_with('{') {
            // The flow prefix may already contain an expression. A second
            // expression makes the gap between them a Markdown text child.
            if !text[tag.end..self.end].trim().is_empty() {
                return None;
            }
            let expr = scan_expression(tail)?;
            content.include(expr.content);
            let rest = &tail[expr.end..];
            tail = &rest[MARKERS.find(rest.as_bytes())?..];
        }
        (tail.starts_with("</") && tag_end(tail) == Some(tail.len())).then_some(content)
    }
}

/// Open elements span Markdown blocks, but never cross container boundaries.
/// Only a parent opened within the current run can absorb a text child.
#[derive(Default)]
pub(super) struct JsxFlow {
    depth: isize,
    next: NextJsx,
}

impl JsxFlow {
    fn advance(&mut self, change: isize) {
        // Each tag uses at least two of at most u32::MAX bytes, so the sum fits in
        // isize even on 32-bit targets. Ignore unmatched closing tags.
        self.depth = (self.depth + change).max(0);
    }

    fn finish(&mut self, content: MdxJsxContent, change: isize) -> BlockEvent {
        self.advance(change);
        BlockEvent::MdxJsx {
            content,
            has_open_parent: self.depth != 0,
        }
    }
}

/// A run inspected at the end of the previous block. Its tags and
/// JavaScript attributes need not be scanned again to start this block.
#[derive(Default)]
enum NextJsx {
    #[default]
    Unknown,
    Prose,
    SignificantWhitespace {
        lines: usize,
        depth_change: isize,
    },
}

/// JSX flow children can themselves be Markdown, including fenced code.
/// Keep those lines in the host grammar.
fn jsx_lines(
    source: &str,
    lines: &[SourceLine],
    first: &str,
    jsx: &mut JsxFlow,
) -> Option<(usize, BlockEvent)> {
    let mut n = 0;
    let mut content = MdxJsxContent::Flow;
    let mut depth = 0;
    let mut pending = None;
    while let Some(line) = lines.get(n) {
        let text = if n == 0 {
            first
        } else {
            let text = line.content_text(source).trim_start_matches([' ', '\t']);
            if !starts_tag(text) && (!text.starts_with('{') || ignore(text).is_some()) {
                break;
            }
            text
        };
        let start = line.content.end as usize - text.len();
        let tail = &source[start..lines.last()?.content.end as usize];
        let Some(run) = flow_run(tail) else {
            n += 1;
            break;
        };
        // An expression followed by a tag forms its own MDX flow run.
        if text.starts_with('{') && run.has_tag {
            break;
        }
        let next = n + through(&lines[n..], start + run.end);
        if run.prose {
            if n == 0 {
                return None;
            }
            // Until the next flow boundary, another line can continue the
            // paragraph or turn the whole run into a setext heading.
            let (first, children) = pending.get_or_insert((n, MdxJsxContent::Flow));
            if depth <= 0 || next > n + 1 {
                break;
            }
            let Some(child) = run.text_child(text.trim_end_matches([' ', '\t'])) else {
                break;
            };
            children.include(child);
            // A line break between text elements belongs to Markdown.
            // Only a verbatim group can retain a soft break unchanged.
            if n != *first
                && (*children != MdxJsxContent::SignificantWhitespace
                    || inline::hard_break_spaces(lines[n - 1].content_bytes(source), Dialect::Mdx)
                        > 0)
            {
                break;
            }
            n = next;
            continue;
        }
        if run.content == MdxJsxContent::SignificantWhitespace {
            // Keep the distinction between literal and layout whitespace
            // local to the flow run in which it occurs.
            if n != 0 {
                if run.has_tag {
                    jsx.next = NextJsx::SignificantWhitespace {
                        lines: next - n,
                        depth_change: run.depth_change,
                    };
                }
                break;
            }
            content = run.content;
            depth = run.depth_change;
            n = next;
            break;
        }
        if let Some((_, children)) = pending.take() {
            content.include(children);
        }
        content.include(run.content);
        depth += run.depth_change;
        n = next;
    }
    if let Some((first, _)) = pending {
        jsx.next = NextJsx::Prose;
        n = first;
    }
    Some((n, jsx.finish(content, depth)))
}

pub(super) fn block(
    source: &str,
    lines: &[SourceLine],
    document: Option<(PreviousModules<'_>, &mut Option<Box<Imports>>)>,
    jsx: &mut JsxFlow,
) -> Option<(usize, BlockEvent)> {
    match std::mem::take(&mut jsx.next) {
        NextJsx::Unknown => {}
        NextJsx::Prose => return None,
        NextJsx::SignificantWhitespace {
            lines,
            depth_change,
        } => {
            return Some((
                lines,
                jsx.finish(MdxJsxContent::SignificantWhitespace, depth_change),
            ));
        }
    }
    let line = lines[0];
    let raw = line.content_text(source);
    if let Some((modules, imports)) = document
        && starts_mdx_esm(raw)
    {
        return Some(module_lines(source, lines, &mut |name| {
            imported(modules, imports, line.content.start, name)
        }));
    }
    let text = raw.trim_start_matches([' ', '\t']);
    if starts_tag(text) {
        return jsx_lines(source, lines, text, jsx);
    }
    if !text.starts_with('{') {
        return None;
    }
    if let Some(ignore) = ignore(text) {
        return Some((1, BlockEvent::Ignore(ignore)));
    }
    let start = line.content.end as usize - text.len();
    let tail = &source[start..lines.last()?.content.end as usize];
    let run = flow_run(tail)?;
    if run.prose {
        return None;
    }
    // A following tag can close a component opened before this block.
    // Preserve the run as MDX instead of treating it as standalone JSX.
    jsx.advance(run.depth_change);
    let kind = if comment(tail[..run.end].trim_end()).is_some() {
        BlockEvent::Paragraph
    } else {
        BlockEvent::MdxExpression
    };
    Some((through(lines, start + run.end), kind))
}
