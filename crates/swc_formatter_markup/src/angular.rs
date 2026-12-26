//! Angular template expressions and directive attributes.
mod blocks;
mod microsyntax;
mod pipes;

use super::*;
use expression::{Site, parts};
use swc_next_markup_parser::split_expression_once;
use template::keyword_arg;

fn trailing_comment(source: &str) -> (&str, Option<&str>) {
    if source.contains("//")
        && let Some((text, comment)) = split_expression_once(source, "//")
        && !comment.contains(['\r', '\n'])
    {
        (text.trim_end(), Some(comment.trim_end()))
    } else {
        (source, None)
    }
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn angular_binding(
        &self,
        key: &str,
        value: &'a str,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if key == "i18n" || key.starts_with("i18n-") {
            let mut w = Writer::new(self.context.allocator());
            w.group(false, |w| {
                w.indent(|w| {
                    w.soft_line();
                    children::words(value.trim_ascii(), None, w);
                });
                if !value.contains("@@") {
                    w.soft_line();
                }
            });
            return Ok(Some(w.finish()));
        }
        if !(key.starts_with(['[', '(', '*'])
            || key.starts_with("bind-")
            || key.starts_with("bindon-")
            || key.starts_with("on-")
            || matches!(
                key,
                "ng-if" | "ng-show" | "ng-hide" | "ng-click" | "ng-model" | "ng-model-options"
            ))
        {
            return Ok(None);
        }
        let value = value.trim();
        if value.is_empty() {
            return Ok(Some(
                self.wrap_binding(Writer::new(self.context.allocator()).finish()),
            ));
        }
        if key.starts_with('(') || key.starts_with("on-") {
            return self.angular_action(value);
        }
        if key.starts_with('*')
            && (keyword_arg(value, "let").is_some()
                || key == "*ngFor"
                || value.contains(" as ")
                || split_expression_once(value, ";").is_some()
                || split_expression_once(value, ",").is_some())
            && let Some(doc) = self.microsyntax(value, true)?
        {
            return Ok(Some(self.wrap_binding(doc)));
        }
        self.angular_expression(value, Site::Attribute)
    }

    pub(super) fn angular_expression(
        &self,
        source: &'a str,
        site: Site,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if let Some((head, tail)) = expression::pipeline(source) {
            return self.pipe_chain(head, tail, site, 0);
        }
        if source.contains("//")
            && let Some((text, comment)) = split_expression_once(source, "//")
            && !comment.contains(['\r', '\n'])
            && let Some(doc) = self.angular_operand(text.trim_end(), site.operand(), 0)?
        {
            let mut w = Writer::new(self.context.allocator());
            w.write_doc(&doc);
            w.text(" //");
            w.text(comment.trim_end());
            w.break_parent();
            let doc = w.finish();
            return Ok(Some(if site == Site::Attribute {
                self.wrap_binding(doc)
            } else {
                doc
            }));
        }
        let doc = self.angular_operand(source, site, 0)?;
        if doc.is_none()
            && let Some((name, args)) = source
                .strip_suffix(')')
                .and_then(|text| text.split_once('('))
            && args.trim().is_empty()
            && name
                .trim()
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
            && name
                .trim()
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
        {
            // Template identifiers can be reserved words in ECMAScript.
            let mut w = Writer::new(self.context.allocator());
            w.text(name.trim());
            w.text("()");
            return Ok(Some(w.finish()));
        }
        Ok(doc)
    }

    fn angular_action(&self, source: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if source.contains('&') && source.split("&&").any(|segment| segment.contains('&')) {
            return Ok(None);
        }
        let mut w = Writer::new(self.context.allocator());
        let mut empty = true;
        for action in parts(source, ";").filter(|s| !s.is_empty()) {
            let (text, comment) = trailing_comment(action);
            let Some(doc) = self.guest("angular-action", text, InputKind::Fragment)? else {
                return Ok(None);
            };
            if !empty {
                w.text(";");
                w.line();
            }
            w.write_doc(&doc);
            if let Some(comment) = comment {
                w.text(" //");
                w.text(comment);
                w.break_parent();
            }
            empty = false;
        }
        if empty {
            return Ok(None);
        }
        Ok(Some(self.wrap_binding(w.finish())))
    }

    pub(super) fn condition(&self, source: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if pipes::has_pipe(source) {
            self.angular_expression(source.trim(), Site::Inline)
        } else {
            self.guest("angular-condition", source.trim(), InputKind::Fragment)
        }
    }
}
