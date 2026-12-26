//! MDX leaves keep their original spelling. Only the host knows whether to
//! format JavaScript, but it needs an unambiguous boundary before Markdown
//! delimiters and reference definitions can be recognized.
use swc_next_allocator::Allocator;
use swc_next_ecma_parser::{CommentMode, Lang, NoTokenParserConfig, Options, Parser};
use swc_next_simd::memchr::{AsciiByteSet, memchr4};

use crate::{
    BlockEvent, Ignore, InlineExtension, SourceLine,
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

fn module_start(text: &str) -> bool {
    (text.starts_with("import") || text.starts_with("export"))
        && text.as_bytes().get(6).is_some_and(u8::is_ascii_whitespace)
}

fn through(lines: &[SourceLine], offset: usize) -> usize {
    if offset <= lines[0].content.end as usize {
        return 1;
    }
    lines.partition_point(|line| (line.content.end as usize) < offset) + 1
}

// A blank line or ignore directive can also occur inside a declaration.
// Ask JavaScript once per candidate boundary, including the preceding line
// ending to distinguish a bad final token from premature EOF.
fn module_lines(source: &str, lines: &[SourceLine]) -> (usize, BlockEvent) {
    let start = lines[0].content.start as usize;
    let mut prefix = 0u64;
    let mut probed = 0;
    let mut after_blank = false;
    for (n, line) in lines.iter().enumerate() {
        let first = line.first_content_byte(source);
        let blank = first.is_none();
        if !after_blank
            && (blank
                || first == Some(b'{') && ignore(line.content_text(source).trim_start()).is_some())
        {
            // Bound re-parsing by the current prefix, with a small allowance
            // for short declarations with many internal separators.
            probed += prefix;
            if probed > 8 * prefix.max(1024) {
                return (
                    lines.len(),
                    BlockEvent::Recovery(crate::RecoveryReason::EmbeddedWork),
                );
            }
            let candidate = &source[start..line.content.start as usize];
            if !javascript(&Allocator::default(), candidate).module_needs_more_input() {
                return (n, BlockEvent::MdxEsm);
            }
        }
        // Count each line ending once so normalizing CRLF cannot change
        // the recovery decision on the next formatting pass.
        prefix += u64::from(line.content.end - line.content.start) + 1;
        after_blank = blank;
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

pub(super) fn block(source: &str, lines: &[SourceLine], root: bool) -> Option<(usize, BlockEvent)> {
    let line = lines[0];
    let raw = line.content_text(source);
    let text = raw.trim_start_matches([' ', '\t']);
    if root && line.indent(source) == 0 && module_start(raw) {
        return Some(module_lines(source, lines));
    }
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
