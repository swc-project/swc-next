//! Lexical kinds, source fields and the children embedded in link fields.
use super::{
    Block, BlockEvent, Inline, InlineExtension, InlineKind, LinkTarget, SourceLine, Span,
    SyntaxKind as K, SyntaxPart, SyntaxRole as R, between, covering_lines, span_bytes,
};
use crate::{Definition, Link, inline_store::InlineStore};

pub(super) fn block_kind(block: &Block) -> Option<crate::EventKind> {
    use crate::EventKind::{Start, Token};

    Some(match &block.kind {
        BlockEvent::Blank => Token(K::Blank),
        BlockEvent::Paragraph => Start(K::Paragraph),
        BlockEvent::Heading(h) => Start(K::Heading {
            level: h.level,
            setext: h.opening().is_none(),
        }),
        BlockEvent::Quote(_) => Start(K::Quote),
        BlockEvent::ThematicBreak => Token(K::ThematicBreak),
        BlockEvent::List { start, .. } => Start(K::List {
            ordered: start.is_some(),
        }),
        BlockEvent::Fence(_) => Token(K::Code { fenced: true }),
        BlockEvent::IndentedCode(_) => Token(K::Code { fenced: false }),
        BlockEvent::Definition(_) => Start(K::LinkDefinition),
        BlockEvent::Table(_) => Start(K::Table),
        BlockEvent::FrontMatter(_) => Token(K::FrontMatter),
        BlockEvent::MdxEsm => Token(K::MdxEsm),
        BlockEvent::MdxJsx { .. } => Token(K::MdxJsx),
        BlockEvent::MdxExpression => Token(K::MdxExpression),
        BlockEvent::Html => Token(K::Html),
        BlockEvent::Ignore(_) => Token(K::Ignore),
        BlockEvent::Recovery(why) => Token(K::Recovery(*why)),
        BlockEvent::Alert { .. } => Start(K::Alert),
        BlockEvent::Footnote { .. } => Start(K::FootnoteDefinition),
        BlockEvent::DescriptionList(_) => Start(K::DescriptionList),
        BlockEvent::Math { .. } => Token(K::Math { block: true }),
        BlockEvent::Liquid { .. } => Token(K::Raw),
        BlockEvent::Term => Start(K::Term),
        BlockEvent::Description { .. } => Start(K::Description),
        BlockEvent::Item { .. } => Start(K::ListItem),
        // Entries group terms and descriptions without their own syntax.
        BlockEvent::Entry { .. } => return None,
    })
}

pub(super) fn inline_kind(store: &InlineStore, inline: &Inline) -> K {
    match &inline.kind {
        InlineKind::Text => K::Text,
        InlineKind::Escape => K::Escape,
        InlineKind::CodeSpan(_) => K::CodeSpan,
        InlineKind::Emphasis(_) => K::Emphasis,
        InlineKind::Strong(_) => K::Strong,
        InlineKind::Delete(_) => K::Delete,
        InlineKind::Image(l) | InlineKind::Link(l) => K::Link {
            image: matches!(inline.kind, InlineKind::Image(_)),
            reference: match store.link(*l).target {
                LinkTarget::Reference { kind, .. } => Some(kind),
                _ => None,
            },
        },
        InlineKind::Autolink => K::Autolink,
        InlineKind::Html => K::InlineHtml,
        InlineKind::HardBreak => K::HardBreak,
        InlineKind::SoftBreak => K::SoftBreak,
        InlineKind::Extension(InlineExtension::WikiLink | InlineExtension::Liquid) => K::Raw,
        InlineKind::Extension(InlineExtension::Footnote { .. }) => K::FootnoteReference,
        InlineKind::Extension(InlineExtension::Math { .. }) => K::Math { block: false },
        InlineKind::Extension(InlineExtension::MdxJsx) => K::MdxJsx,
        InlineKind::Extension(InlineExtension::MdxExpression) => K::MdxExpression,
        InlineKind::Extension(InlineExtension::MdxComment) => K::MdxComment,
        InlineKind::Recovery(why) => K::Recovery(*why),
    }
}
fn field_contents(source: &str, span: Span, role: R) -> (Span, bool) {
    match (role, span_bytes(source, span).first().copied()) {
        (R::Destination, Some(b'<')) => between(source, span, b'<', b'>'),
        (R::Title, Some(b @ (b'"' | b'\''))) => between(source, span, b, b),
        (R::Title, Some(b'(')) => between(source, span, b'(', b')'),
        _ => (span, false),
    }
}

struct Fields<'a>(&'a mut Vec<SyntaxPart>);
impl Fields<'_> {
    fn push(&mut self, role: R, span: impl Into<Span>) {
        self.0.push(SyntaxPart {
            role,
            span: span.into(),
        });
    }
    fn optional(&mut self, role: R, span: Option<Span>) {
        if let Some(s) = span {
            self.push(role, s);
        }
    }
    fn delimiters(&mut self, s: Span, width: u32) {
        if (s.end - s.start) / 2 >= width {
            self.push(R::Marker, s.start..s.start + width);
            self.push(R::Marker, s.end - width..s.end);
        }
    }
    fn field(&mut self, source: &str, span: Span, role: R) {
        let (content, paired) = field_contents(source, span, role);
        if paired {
            self.push(R::Marker, span.start..content.start);
        }
        self.push(role, content);
        if paired {
            self.push(R::Marker, content.end..span.end);
        }
    }
}

pub(super) fn block_parts(
    source: &str,
    b: &Block,
    span: Span,
    dialect: crate::Dialect,
    output: &mut Vec<SyntaxPart>,
) {
    let mut fields = Fields(output);
    match &b.kind {
        BlockEvent::Heading(h) => {
            fields.optional(R::Marker, h.opening());
            fields.optional(R::Marker, h.closing);
        }
        BlockEvent::Quote(_) | BlockEvent::Alert { .. } => {
            for &line in &b.lines {
                if let Some(marker) = crate::block::quote_marker(source, line, dialect) {
                    let start = marker.content.start;
                    fields.push(R::Marker, start..start + 1);
                }
            }
            if let BlockEvent::Alert { label, .. } = b.kind {
                fields.push(R::Marker, label.start - 2..label.start);
                fields.push(R::AlertLabel, label);
                fields.push(R::Marker, label.end..label.end + 1);
                fields.0.sort_by_key(|p| (p.span.start, p.span.end));
            }
        }
        BlockEvent::Description { marker, .. } => fields.push(R::Marker, *marker),
        BlockEvent::Item { marker, task, .. } => {
            fields.push(R::Marker, *marker);
            if let Some(t) = task {
                fields.push(R::Task { checked: t.checked }, t.marker);
            }
        }
        BlockEvent::ThematicBreak => fields.push(R::Marker, span),
        BlockEvent::Fence(f) => {
            fields.push(R::Marker, f.opening);
            fields.optional(R::Info, f.info);
            fields.optional(R::Language, f.lang);
            fields.optional(R::Metadata, f.meta);
            fields.optional(R::Marker, f.closing);
            if f.meta.is_some() {
                fields.0.sort_by_key(|p| (p.span.start, p.span.end));
            }
        }
        BlockEvent::Definition(d) => {
            fields.push(R::Marker, d.brackets[0]);
            fields.push(R::Label, d.label);
            fields.push(R::Marker, d.brackets[1]);
            fields.push(R::Separator, d.separator);
            fields.field(source, d.destination, R::Destination);
            if let Some(t) = d.title {
                fields.field(source, t, R::Title);
            }
        }
        BlockEvent::FrontMatter(f) => {
            fields.push(R::Marker, f.opening);
            fields.push(R::Marker, f.closing);
        }
        BlockEvent::Table(_) => fields.push(R::Separator, b.lines[1].content),
        BlockEvent::Liquid { opening, closing } => {
            fields.push(R::Marker, *opening);
            fields.push(R::Marker, *closing);
        }
        BlockEvent::Footnote { label, .. } => {
            fields.push(R::Marker, label.start - 2..label.start);
            fields.push(R::FootnoteLabel, *label);
            fields.push(R::Marker, label.end..label.end + 2);
        }
        BlockEvent::Math {
            opening_end,
            closing,
            ..
        } => {
            let line = crate::block::trim(source, b.lines[0].content);
            fields.push(R::Marker, line.start..*opening_end);
            fields.optional(R::Metadata, b.math_meta(source));
            fields.optional(R::Marker, *closing);
        }
        _ => {}
    }
}

pub(super) fn inline_parts(
    source: &str,
    store: &InlineStore,
    i: &Inline,
    kind: K,
    output: &mut Vec<SyntaxPart>,
) {
    let mut fields = Fields(output);
    let s = i.span;
    match &i.kind {
        InlineKind::Escape => fields.0.push(escape_marker(s)),
        InlineKind::CodeSpan(code) => fields.delimiters(s, code.width),
        InlineKind::Extension(InlineExtension::Math { width }) => fields.delimiters(s, *width),
        InlineKind::Emphasis(_) | InlineKind::Strong(_) | InlineKind::Delete(_) => {
            let width = match kind {
                K::Strong => 2,
                K::Delete if span_bytes(source, s).starts_with(b"~~") => 2,
                _ => 1,
            };
            fields.delimiters(s, width);
        }
        InlineKind::Link(id) | InlineKind::Image(id) => {
            let l = store.link(*id);
            if matches!(i.kind, InlineKind::Image(_)) {
                fields.push(R::Marker, s.start..s.start + 1);
            }
            fields.push(R::Marker, l.brackets[0]);
            fields.push(R::Label, l.label);
            fields.push(R::Marker, l.brackets[1]);
            fields.optional(R::Marker, l.target_delimiters.map(|ms| ms[0]));
            match &l.target {
                LinkTarget::Reference { label: Some(s), .. } => {
                    fields.field(source, *s, R::Reference)
                }
                LinkTarget::Inline { destination, title } => {
                    fields.field(source, *destination, R::Destination);
                    if let Some(t) = title {
                        fields.field(source, *t, R::Title);
                    }
                }
                _ => {}
            }
            fields.optional(R::Marker, l.target_delimiters.map(|ms| ms[1]));
        }
        InlineKind::Extension(InlineExtension::Liquid) => fields.delimiters(s, 2),
        InlineKind::Extension(InlineExtension::WikiLink) => {
            let content = Span::from(s.start + 2..s.end - 2);
            fields.push(R::Marker, s.start..content.start);
            fields.push(R::Label, content);
            fields.push(R::Marker, content.end..s.end);
        }
        InlineKind::Extension(InlineExtension::Footnote { label }) => {
            fields.push(R::Marker, s.start..label.start);
            fields.push(R::FootnoteLabel, *label);
            fields.push(R::Marker, label.end..s.end);
        }
        InlineKind::Autolink => {
            fields.field(source, s, R::Destination);
        }
        _ => {}
    }
}

pub(super) fn row_parts(source: &str, s: Span, output: &mut Vec<SyntaxPart>) {
    let mut fields = Fields(output);

    let bytes = span_bytes(source, s);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'|' => {
                let start = s.start + i as u32;
                fields.push(R::Marker, start..start + 1);
                i += 1;
            }
            _ => i += 1,
        }
    }
}

fn field_leaves<'a, E>(
    source: &str,
    lines: &'a [SourceLine],
    span: Span,
    role: R,
    entities: bool,
    mut visit: impl FnMut(K, Span, &'a [SourceLine]) -> Result<(), E>,
) -> Result<(), E> {
    let find = |bytes: &[u8]| {
        if entities {
            memchr::memchr2(b'\\', b'&', bytes)
        } else {
            memchr::memchr(b'\\', bytes)
        }
    };
    // Only escapes and entities produce child events. Skip line lookup
    // for ordinary fields and start projection at the first candidate.
    let Some(first) = find(span_bytes(source, span)) else {
        return Ok(());
    };
    let (mut contents, _) = field_contents(source, span, role);
    contents.start = span.start + first as u32;
    for line in covering_lines(lines, contents) {
        let Some(field) = line.clipped(contents) else {
            continue;
        };
        let text = field.content_text(source);
        let bytes = text.as_bytes();
        let mut pos = 0;
        while let Some(offset) = find(&bytes[pos..]) {
            pos += offset;
            let (kind, width) = if bytes[pos] == b'\\'
                && pos + 1 < bytes.len()
                && bytes[pos + 1].is_ascii_punctuation()
            {
                (K::Escape, 2)
            } else if bytes[pos] == b'&'
                && let Some(len) = crate::reference::length(&text[pos..])
            {
                (K::Entity, len)
            } else {
                pos += 1;
                continue;
            };
            let start = field.content.start + pos as u32;
            visit(
                kind,
                (start..start + width as u32).into(),
                std::slice::from_ref(line),
            )?;
            pos += width;
        }
    }
    Ok(())
}

pub(super) fn link_leaves<'a, E>(
    source: &str,
    lines: &'a [SourceLine],
    link: &Link,
    entities: bool,
    mut visit: impl FnMut(K, Span, &'a [SourceLine]) -> Result<(), E>,
) -> Result<(), E> {
    match &link.target {
        LinkTarget::Reference {
            label: Some(span), ..
        } => field_leaves(source, lines, *span, R::Reference, false, visit),
        LinkTarget::Inline { destination, title } => {
            field_leaves(
                source,
                lines,
                *destination,
                R::Destination,
                entities,
                &mut visit,
            )?;
            if let Some(span) = title {
                field_leaves(source, lines, *span, R::Title, entities, visit)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
pub(super) fn definition_leaves<'a, E>(
    source: &str,
    lines: &'a [SourceLine],
    d: &Definition,
    entities: bool,
    mut visit: impl FnMut(K, Span, &'a [SourceLine]) -> Result<(), E>,
) -> Result<(), E> {
    field_leaves(source, lines, d.label, R::Label, false, &mut visit)?;
    field_leaves(
        source,
        lines,
        d.destination,
        R::Destination,
        entities,
        &mut visit,
    )?;
    if let Some(span) = d.title {
        field_leaves(source, lines, span, R::Title, entities, visit)?;
    }
    Ok(())
}

pub(super) fn escape_marker(span: Span) -> SyntaxPart {
    SyntaxPart {
        role: R::Marker,
        span: Span::from(span.start..span.start + 1),
    }
}
