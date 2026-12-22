//! A closed header at the beginning of a file is host metadata. Preserve
//! unsupported forms and keep them out of the CSS selector grammar.

use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::{DispatchOutcome, FormatContext, InputKind};

use crate::Error;

#[derive(Clone, Copy)]
pub(super) struct FrontMatter<'a> {
    raw: &'a str,
    opening: &'a str,
    body: &'a str,
    closing: &'a str,
    pub rest: &'a str,
}

fn line(source: &str) -> (&str, &str) {
    let Some(end) = source.find(['\r', '\n']) else {
        return (source, "");
    };
    let tail = &source[end..];
    (
        &source[..end],
        tail.strip_prefix("\r\n").unwrap_or(&tail[1..]),
    )
}

impl<'a> FrontMatter<'a> {
    pub fn parse(source: &'a str) -> Option<Self> {
        if !source.starts_with("---") {
            return None;
        }
        let (opening, content) = line(source);
        if !opening[3..]
            .trim()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return None;
        }
        let mut remaining = content;
        while !remaining.is_empty() {
            let (current, rest) = line(remaining);
            let closing = current.trim_end();
            if matches!(closing, "---" | "...") {
                return Some(Self {
                    raw: &source[..source.len() - remaining.len() + current.len()],
                    opening,
                    body: &content[..content.len() - remaining.len()],
                    closing,
                    rest,
                });
            }
            remaining = rest;
        }
        None
    }

    fn embedded(self, context: FormatContext<'a, '_>) -> Result<Option<Doc<'a>>, Error> {
        if !matches!(self.opening[3..].trim(), "" | "yaml" | "yml") {
            return Ok(None);
        }
        let outcome = context
            .embed_text("yaml", InputKind::Document, self.body)
            .map_err(|_| Error {
                span: (0..self.raw.len() as u32).into(),
                message: "Cannot format stylesheet front matter",
            })?;
        let DispatchOutcome::Formatted(doc) = outcome else {
            return Ok(None);
        };
        // A break before a delimiter could expose it at column zero. Check
        // all alternatives without choosing a layout for the guest.
        let doc = doc.replace_end_of_line();
        Ok((!doc.any_text(|part| {
            part.lines()
                .any(|line| matches!(line.trim(), "---" | "..."))
        }))
        .then_some(doc))
    }

    pub fn write(self, w: &mut Writer<'a>, context: FormatContext<'a, '_>) -> Result<(), Error> {
        if let Some(formatted) = self.embedded(context)? {
            w.text(self.opening.trim_end());
            w.hard_line();
            if !formatted.is_empty() {
                w.write_doc(&formatted);
                // Trailing spaces can be part of the final YAML block scalar.
                w.literal_line_with_indent();
            }
            w.text(self.closing);
        } else {
            w.literal_text(self.raw);
        }
        if !context.is_embedded() {
            w.hard_line();
            if !self.rest.trim().is_empty() {
                w.hard_line();
            }
        }
        Ok(())
    }
}
