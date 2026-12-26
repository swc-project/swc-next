//! Select a guest from the host element. The dispatcher owns parser and
//! option selection. A declined guest leaves its original source in place.
use super::*;
use swc_next_formatter_host::{DispatchOutcome, write_fenced_body};

impl<'a> Formatter<'a, '_> {
    pub(super) fn guest(
        &self,
        language: &str,
        source: &'a str,
        kind: InputKind,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        match self.context.embed_text(language, kind, source)? {
            DispatchOutcome::Formatted(doc) => Ok(Some(doc)),
            DispatchOutcome::Fallback(_) => Ok(None),
        }
    }

    pub(super) fn raw_body(
        &self,
        tag: Node<'_>,
        raw: &'a str,
        top: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let name = tag.tag_name(self.source);
        let lang = tag.attribute(self.source, "lang").filter(|s| !s.is_empty());
        let script = name.eq_ignore_ascii_case("script");
        // A hashbang has to be the very first source token. Moving the
        // containing program onto a new line changes the guest grammar.
        if script && raw.trim_ascii_start().starts_with("#!") {
            w.literal_text(self.verbatim(tag.span.end, raw));
            return Ok(());
        }
        let style = name.eq_ignore_ascii_case("style");
        // Keep unknown data blocks opaque, even when they have an HTML
        // language attribute. Component blocks can select a preprocessor.
        let custom = top && self.dialect() == Dialect::Vue && !script && !style;
        let html_block = custom && name == "html" && lang.is_none();
        if (style || script) && raw.trim_ascii().is_empty() {
            if self.dialect() == Dialect::Svelte && !raw.is_empty() {
                w.hard_line();
            }
            return Ok(());
        }
        let doc = self.raw_content(tag, raw, top)?.or_else(|| {
            if self.html_layout() && (script || style) {
                self.reindent_raw_body(raw)
            } else {
                None
            }
        });
        let Some(doc) = doc else {
            w.literal_text(self.verbatim(tag.span.end, raw));
            return Ok(());
        };
        if doc.is_empty() {
            return Ok(());
        }
        let doc = doc.replace_end_of_line();
        let write = |w: &mut Writer<'a>| {
            w.hard_line();
            w.write_doc(&doc);
        };
        if top
            && self.dialect() == Dialect::Vue
            && !html_block
            && (!(script || style) || !self.options.vue_indent_script_and_style)
        {
            write(w);
        } else {
            w.indent(write);
        }
        w.hard_line();
        Ok(())
    }

    /// Only move a common margin when the physical lines are independent.
    /// Line continuations and template literals can make indentation part of a value.
    /// Without a guest to identify token boundaries, keep such bodies intact.
    fn reindent_raw_body(&self, raw: &'a str) -> Option<Doc<'a>> {
        if !(raw.contains(['\r', '\n']) || self.contains_slot(raw)) || raw.contains('`') {
            return None;
        }
        if raw.contains('\\')
            && raw
                .split(['\r', '\n'])
                .any(|line| line.trim_ascii_end().ends_with('\\'))
        {
            return None;
        }
        let text = self
            .dedent_prose(raw)
            .trim_ascii_end()
            .trim_start_matches(['\r', '\n']);
        let mut body = Writer::new(self.context.allocator());
        for (i, line) in text.lines().enumerate() {
            if i != 0 {
                body.hard_line();
            }
            body.text(line);
        }
        Some(body.finish())
    }

    pub(super) fn raw_content(
        &self,
        tag: Node<'_>,
        raw: &'a str,
        top: bool,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let name = tag.tag_name(self.source);
        let lang = tag.attribute(self.source, "lang").filter(|s| !s.is_empty());
        let mime = tag
            .attribute(self.source, "type")
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let script = name.eq_ignore_ascii_case("script");
        let style = name.eq_ignore_ascii_case("style");
        let custom = top && self.dialect() == Dialect::Vue && !script && !style;
        let html_block = custom && name == "html" && lang.is_none();
        let vue_template = self.dialect() == Dialect::Vue && mime == "text/x-template";
        let astro = self.dialect() == Dialect::Astro;
        let language =
            if (script || custom) && !astro && tag.attribute(self.source, "src").is_some() {
                None
            } else if script || custom {
                match mime {
                    "" if html_block => Some("html"),
                    "" if custom => lang,
                    "" | "module" => lang.or(Some(if astro { "ts" } else { "js" })),
                    "text/babel"
                    | "text/jsx"
                    | "text/javascript"
                    | "application/javascript"
                    | "application/ecmascript"
                    | "text/ecmascript" => Some("js"),
                    "application/json"
                    | "application/ld+json"
                    | "importmap"
                    | "systemjs-importmap"
                    | "speculationrules" => Some("json"),
                    "typescript"
                    | "text/typescript"
                    | "application/typescript"
                    | "application/x-typescript" => Some("ts"),
                    "text/x-template" if vue_template => None,
                    "text/html" | "text/x-template" => Some("html"),
                    "text/x-handlebars-template" => Some("handlebars"),
                    "text/markdown" => Some("markdown"),
                    _ => None,
                }
            } else if style {
                match mime {
                    "" => lang.or(Some("css")),
                    _ if astro && mime.starts_with('{') => lang.or(Some("css")),
                    "text/css" => Some("css"),
                    "text/scss" | "text/x-scss" => Some("scss"),
                    "text/less" | "text/x-less" => Some("less"),
                    _ => None,
                }
            } else {
                None
            };
        // A stylesheet can preserve leading trivia verbatim. The whitespace
        // outside the rules is owned by the enclosing tag layout.
        let source = if style {
            raw.trim_matches([' ', '\t', '\r', '\n'])
        } else {
            raw
        };
        // File-level fences have no defined indentation inside a style
        // element. Keep a preprocessor's envelope and body together.
        match language {
            None => Ok(None),
            Some("sass") if astro && style => Ok(Some(self.astro_sass(raw))),
            Some(_) if style && HtmlHeader::parse(source).is_some() => Ok(None),
            Some(language @ ("md" | "markdown" | "mdx")) => {
                // raw_body supplies one line break before the document. A
                // second blank line belongs to Markdown and can disallow a header.
                let start = source.trim_start_matches([' ', '\t']);
                let body = start
                    .strip_prefix("\r\n")
                    .or_else(|| start.strip_prefix(['\r', '\n']))
                    .unwrap_or(source);
                self.guest(language, self.dedent_prose(body), InputKind::Document)
            }
            Some(language) => self.guest(language, source, InputKind::Document),
        }
    }

    // Markdown interprets the host's indentation as an indented code block.
    // Remove the common margin, preserving indentation relative to it.
    pub(super) fn dedent_prose(&self, source: &'a str) -> &'a str {
        let margin = source
            .lines()
            .filter(|line| !line.trim_ascii().is_empty())
            .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
            .min()
            .unwrap_or(0);
        if margin == 0 {
            return source;
        }
        let mut body = String::with_capacity(source.len());
        for line in source.split_inclusive('\n') {
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            body.push_str(&line[indent.min(margin)..]);
        }
        self.context.allocator().alloc_str(&body)
    }

    pub(super) fn astro_header(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if let Some(body) = node.find(T(K::RawText))
            && let Some(doc) = self.guest(
                "astro-frontmatter",
                body.text(self.source),
                InputKind::Fragment,
            )?
        {
            w.text("---");
            w.hard_line();
            if !doc.is_empty() {
                w.write_doc(&doc);
                w.hard_line();
            }
            w.text("---");
        } else {
            w.literal_text(node.text(self.source));
        }
        Ok(())
    }

    pub(super) fn html_header(
        &self,
        header: &HtmlHeader<'a>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if matches!(header.language, "" | "yaml" | "yml")
            && let Some(doc) = self.guest("yaml", header.body, InputKind::Document)?
            && !doc.any_text(|part| {
                part.lines()
                    .any(|line| matches!(line.trim(), "---" | "..."))
            })
        {
            w.text(header.open.trim_end());
            write_fenced_body(w, doc);
            w.text(header.close);
        } else {
            w.literal_text(header.raw);
        }
        Ok(())
    }
}

// HTML front matter belongs to the file envelope. A fragment beginning
// with the same characters still contains ordinary text.
pub(super) struct HtmlHeader<'a> {
    open: &'a str,
    language: &'a str,
    body: &'a str,
    close: &'a str,
    raw: &'a str,
    pub rest: &'a str,
}

impl<'a> HtmlHeader<'a> {
    pub fn parse(source: &'a str) -> Option<Self> {
        if !source.starts_with("---") {
            return None;
        }
        let (open, body) = source.split_once('\n')?;
        let language = open[3..].trim();
        if !language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return None;
        }
        let mut pos = 0;
        for line in body.split_inclusive('\n') {
            let close = line.trim_end();
            if matches!(close, "---" | "...") {
                let rest = &body[pos + line.len()..];
                return Some(Self {
                    open,
                    language,
                    body: &body[..pos],
                    close,
                    raw: source[..source.len() - rest.len()].trim_end_matches(['\r', '\n']),
                    rest,
                });
            }
            pos += line.len();
        }
        None
    }
}
