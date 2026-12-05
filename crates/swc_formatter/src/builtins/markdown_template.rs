//! Adapt Markdown text and its returned Doc to JavaScript template delimiters.

use std::borrow::Cow;

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{EmbeddedError, FormatContext, TemplateDocument, TemplateLayout};
use swc_next_formatter_markdown::{MarkdownDocumentProducer, SyntaxOptions};

pub(super) fn format<'a>(
    context: FormatContext<'a, '_>,
    raw: &'a str,
    options: SyntaxOptions,
) -> Result<TemplateDocument<'a>, EmbeddedError> {
    let mut writer = Writer::new(context.allocator());
    if raw.trim().is_empty() {
        writer.text("``");
        return Ok(TemplateDocument {
            doc: writer.finish(),
            layout: TemplateLayout::Ordinary,
        });
    }
    let text = unescape_backticks(raw);
    let indent = text
        .lines()
        .find(|s| !s.trim().is_empty())
        .map_or("", |s| &s[..s.len() - s.trim_start().len()]);
    let indented = !indent.is_empty();
    let source = if indented {
        let lines: Vec<_> = text
            .split('\n')
            .map(|s| s.strip_prefix(indent).unwrap_or(s))
            .collect();
        context.allocator().alloc_str(&lines.join("\n"))
    } else {
        match text {
            Cow::Borrowed(text) => text,
            Cow::Owned(text) => context.allocator().alloc_str(&text),
        }
    };
    let doc = context
        .produce(&MarkdownDocumentProducer, source, &options)?
        .strip_trailing_hardline()
        .map_text(escape_template_text);
    writer.text("`");
    if indented {
        writer.indent(|w| {
            w.soft_line();
            w.write_doc(&doc);
        });
    } else {
        writer.literal_line();
        writer.dedent_to_root(|w| w.write_doc(&doc));
    }
    writer.soft_line();
    writer.text("`");
    Ok(TemplateDocument {
        doc: writer.finish(),
        layout: TemplateLayout::Hug,
    })
}

fn unescape_backticks(raw: &str) -> Cow<'_, str> {
    if !raw.contains('`') {
        return Cow::Borrowed(raw);
    }
    let mut text = String::with_capacity(raw.len());
    let mut start = 0;
    for (index, _) in raw.match_indices('`') {
        let prefix = &raw[start..index];
        let before = prefix.trim_end_matches('\\');
        text.push_str(before);
        text.extend(std::iter::repeat_n('\\', (prefix.len() - before.len()) / 2));
        text.push('`');
        start = index + 1;
    }
    text.push_str(&raw[start..]);
    Cow::Owned(text)
}

fn escape_template_text(source: &str) -> Cow<'_, str> {
    if !source.contains('`') && !source.contains("${") {
        return Cow::Borrowed(source);
    }
    let mut text = String::with_capacity(source.len());
    let mut slashes = 0;
    for (index, c) in source.char_indices() {
        if c == '`' {
            text.extend(std::iter::repeat_n('\\', slashes + 1));
        } else if c == '$' && source[index..].starts_with("${") && slashes.is_multiple_of(2) {
            text.push('\\');
        }
        text.push(c);
        slashes = if c == '\\' { slashes + 1 } else { 0 };
    }
    Cow::Owned(text)
}
