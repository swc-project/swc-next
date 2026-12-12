//! Adapt Markdown text and its returned Doc to JavaScript template delimiters.

use std::borrow::Cow;

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, FallbackReason, FormatContext, TemplateDocument,
    TemplateLayout, TemplateQuasi,
};
use swc_next_formatter_markdown::{MarkdownDocumentProducer, SyntaxOptions};
use swc_next_markdown_parser::{Dialect, front_matter_opener, is_front_matter_closing_line};

pub(super) fn format<'a>(
    context: FormatContext<'a, '_>,
    quasi: TemplateQuasi<'a>,
    options: SyntaxOptions,
) -> DispatchResult<TemplateDocument<'a>> {
    let Some(text) = markdown_text(quasi) else {
        return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
    };
    let mut writer = Writer::new(context.allocator());
    if text.trim().is_empty() {
        writer.text("``");
        return Ok(DispatchOutcome::Formatted(TemplateDocument {
            doc: writer.finish(),
            layout: TemplateLayout::Ordinary,
        }));
    }
    let indent = common_indent(text);
    let indented = !indent.is_empty();
    let source = if indented {
        let mut source = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            source.push_str(line.strip_prefix(indent).unwrap_or(line));
        }
        context.allocator().alloc_str(&source)
    } else {
        text
    };
    // Check the Markdown that the guest will see. A leading layout newline
    // displaces front matter and a second pass would strip any residual code
    // indentation as a new margin. Only a shared margin on its own template
    // lines can account for the original four columns of a code block.
    let shared_margin = text.starts_with('\n') && code_indent(indent);
    if source.starts_with('\u{feff}')
        || has_front_matter(source)
        || indented_code(source)
        || (indented && !shared_margin && indented_code(text))
    {
        return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
    }
    let doc = context
        .produce(&MarkdownDocumentProducer, source, &options)?
        .strip_trailing_hardline()
        .map_text(escape_template_text);
    writer.text("`");
    if indented {
        writer.indent(|w| {
            w.hard_line();
            w.write_doc(&doc);
        });
    } else {
        writer.literal_line();
        writer.dedent_to_root(|w| w.write_doc(&doc));
    }
    writer.hard_line();
    writer.text("`");
    Ok(DispatchOutcome::Formatted(TemplateDocument {
        doc: writer.finish(),
        layout: TemplateLayout::Hug,
    }))
}

// A tag can read its raw input. Pass cooked text to Markdown only when its
// escapes represent a backslash, backtick or literal interpolation delimiter.
fn markdown_text(quasi: TemplateQuasi<'_>) -> Option<&str> {
    let cooked = quasi.cooked?;
    let mut raw = quasi.raw;
    while let Some((_, escaped)) = raw.split_once('\\') {
        raw = escaped
            .strip_prefix(['\\', '`'])
            .or_else(|| escaped.strip_prefix("${"))?;
    }
    Some(cooked)
}

fn code_indent(line: &str) -> bool {
    line.starts_with("    ") || line.trim_start_matches(' ').starts_with('\t')
}

fn indented_code(text: &str) -> bool {
    text.lines()
        .all(|line| line.trim().is_empty() || code_indent(line))
}

fn has_front_matter(text: &str) -> bool {
    let mut lines = text.lines();
    let Some((opening, language)) = lines
        .next()
        .and_then(|line| front_matter_opener(line, Dialect::Markdown))
    else {
        return false;
    };
    lines.any(|line| is_front_matter_closing_line(line, opening, language))
}

fn common_indent(text: &str) -> &str {
    let mut lines = text.split('\n').filter(|line| !line.trim().is_empty());
    let Some(first) = lines.next() else { return "" };
    let mut indent = &first[..first.len() - first.trim_start_matches([' ', '\t']).len()];
    for line in lines {
        if indent.is_empty() {
            break;
        }
        let width = indent
            .bytes()
            .zip(line.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        indent = &indent[..width];
    }
    indent
}

fn escape_template_text(source: &str) -> Cow<'_, str> {
    if !source.contains(['\\', '`', '\r']) && !source.contains("${") {
        return Cow::Borrowed(source);
    }
    let mut text = String::with_capacity(source.len());
    for (index, c) in source.char_indices() {
        if c == '\r' {
            text.push_str("\\r");
            continue;
        }
        if matches!(c, '\\' | '`') || (c == '$' && source[index + 1..].starts_with('{')) {
            text.push('\\');
        }
        text.push(c);
    }
    Cow::Owned(text)
}
