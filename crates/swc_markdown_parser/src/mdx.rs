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
    BlockEvent, Ignore, InlineExtension, SourceLine,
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

/// A run of adjacent tags and expressions is flow content only if the
/// closing line has no trailing prose. Do not trim past its line ending.
fn jsx_run(text: &str) -> Option<(usize, bool)> {
    let mut rest = text;
    loop {
        let end = if starts_tag(rest) {
            tag_end(rest)?
        } else if rest.starts_with('{') {
            expression_end(rest)?
        } else {
            break;
        };
        rest = rest[end..].trim_start_matches([' ', '\t']);
    }
    Some((
        text.len() - rest.len(),
        !rest.is_empty() && !rest.starts_with(['\r', '\n']),
    ))
}

pub(super) fn continues_paragraph(source: &str, lines: &[SourceLine]) -> Option<bool> {
    let text = lines[0]
        .content_text(source)
        .trim_start_matches([' ', '\t']);
    if starts_tag(text) {
        let start = lines[0].content.end as usize - text.len();
        let tail = &source[start..lines.last()?.content.end as usize];
        return Some(jsx_run(tail).is_some_and(|(_, prose)| prose));
    }
    if text.starts_with('{') {
        return Some(expression_lines(source, lines).is_none());
    }
    None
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

#[inline(never)]
fn expression_end(text: &str) -> Option<usize> {
    // A lone block comment contains no JS tokens. Check only the first
    // possible terminator and let the parser handle any interior stars or
    // trailing expression. Without a star the comment cannot close.
    if let Some(body) = text.strip_prefix("{/*") {
        let star = memchr::memchr(b'*', body.as_bytes())?;
        if let Some(rest) = body[star..].strip_prefix("*/}") {
            return Some(text.len() - rest.len());
        }
    }

    javascript(&Allocator::default(), text)
        .expression_container_end()
        .map(|end| end as usize)
}

pub(super) fn expression(text: &str) -> Option<(usize, InlineExtension)> {
    let end = expression_end(text)?;
    let kind = if comment(&text[..end]).is_some() {
        InlineExtension::MdxComment
    } else {
        InlineExtension::MdxExpression
    };
    Some((end, kind))
}

/// Read a single tag, without interpreting its Markdown children as JSX.
pub(super) fn tag_end(text: &str) -> Option<usize> {
    const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"<>'\"{");
    let bytes = text.as_bytes();
    let mut pos = 1;
    while let Some(offset) = SPECIAL.find(&bytes[pos..]) {
        pos += offset;
        match bytes[pos] {
            b'>' => return Some(pos + 1),
            quote @ (b'\'' | b'"') => pos += memchr::memchr(quote, &bytes[pos + 1..])? + 2,
            b'{' => pos += expression_end(&text[pos..])?,
            _ => return None,
        }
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
                pos = ticks.closing(bytes, pos, width, bytes.len()).unwrap_or(pos) + width;
            }
            b'<' if starts_tag(&tail[pos..]) => pos += tag_end(&tail[pos..])?,
            b'{' => pos += expression_end(&tail[pos..])?,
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

/// JSX flow children can themselves be Markdown, including fenced code.
/// Keep those lines in the host grammar. Only group consecutive tag and
/// expression lines for the JSX printer.
fn jsx_lines(source: &str, lines: &[SourceLine]) -> Option<(usize, BlockEvent)> {
    let mut n = 0;
    let mut has_text = false;
    while let Some(line) = lines.get(n) {
        let raw = line.content_text(source);
        let text = raw.trim_start_matches([' ', '\t']);
        let start = line.content.end as usize - text.len();
        let tail = &source[start..lines.last()?.content.end as usize];
        let run = if starts_tag(text) || text.starts_with('{') && ignore(text).is_none() {
            jsx_run(tail)
        } else if let Some((words, tag)) = text.split_once('<')
            && words
                .chars()
                .all(|ch| ch.is_alphanumeric() || ch.is_whitespace())
            && tag.starts_with(|ch: char| ch.is_alphabetic())
            && let Some(end) = tag_end(&text[words.len()..])
            && text[words.len() + end..]
                .chars()
                .all(|ch| ch.is_alphanumeric() || ch.is_whitespace())
        {
            // Keep an isolated JSX child between plain words in its parent.
            Some((text.len(), true))
        } else {
            break;
        };
        let Some((end, prose)) = run else {
            n += 1;
            break;
        };
        let next = n + through(&lines[n..], start + end);
        if prose {
            // Only fold single-line JSX children into a surrounding block.
            // Reflowing text after a multiline tag can turn an inline component
            // into a flow element followed by a separate paragraph.
            if next > n + 1 || text.starts_with('{') {
                break;
            }
            if n == 0
                && !lines
                    .get(next)
                    .is_some_and(|line| line.content_text(source).trim_start().starts_with("</"))
            {
                return None;
            }
            has_text = true;
        }
        n = next;
    }
    (n != 0).then_some((n, BlockEvent::MdxJsx { has_text }))
}

pub(super) fn block(
    source: &str,
    lines: &[SourceLine],
    document: Option<(PreviousModules<'_>, &mut Option<Box<Imports>>)>,
) -> Option<(usize, BlockEvent)> {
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
        return jsx_lines(source, lines);
    }
    if !text.starts_with('{') {
        return None;
    }
    if let Some(ignore) = ignore(text) {
        return Some((1, BlockEvent::Ignore(ignore)));
    }
    let (n, is_comment) = expression_lines(source, lines)?;
    Some((
        n,
        if is_comment {
            BlockEvent::Paragraph
        } else {
            BlockEvent::MdxExpression
        },
    ))
}

fn expression_lines(source: &str, lines: &[SourceLine]) -> Option<(usize, bool)> {
    let raw = lines[0].content_text(source);
    let start =
        lines[0].content.start as usize + raw.len() - raw.trim_start_matches([' ', '\t']).len();
    let end = start + expression_end(&source[start..lines.last()?.content.end as usize])?;
    let n = through(lines, end);
    if !source[end..lines[n - 1].content.end as usize]
        .trim()
        .is_empty()
    {
        return None;
    }
    Some((n, comment(&source[start..end]).is_some()))
}
