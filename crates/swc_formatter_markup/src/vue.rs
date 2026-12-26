//! Vue directives own their iteration separators and filter chains.
use super::*;
use expression::Site;

impl<'a> Formatter<'a, '_> {
    pub(super) fn vue_binding(
        &self,
        opening: &attributes::Opening<'a>,
        key: &str,
        directive: bool,
        value: &'a str,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if opening.vue_block && opening.name == "script" && key == "generic" && self.typescript {
            return self.guest("ts-type-parameters", value, InputKind::Fragment);
        }
        if key == "slot-scope"
            || key.starts_with("v-slot")
            || key.starts_with('#')
            || opening.vue_block
                && matches!((opening.name, key), ("script", "setup") | ("style", "vars"))
        {
            return self.vue_parameters(value);
        }
        if !directive {
            return Ok(None);
        }
        if key == "v-for" {
            return self.vue_for(value);
        }
        if key.starts_with("v-for") {
            return Ok(None);
        }
        if key.starts_with('@') || key.starts_with("v-on:") {
            return self.vue_handler(value);
        }
        let filters = key.starts_with([':', '.']) || key.starts_with("v-bind:");
        self.vue_expression(value, Site::Attribute, filters)
    }

    fn vue_handler(&self, value: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        // Vue distinguishes a handler reference from an inline statement.
        let doc = if let Some(expression) = value.strip_suffix(';') {
            let language = if self.typescript {
                "ts-handler"
            } else {
                "js-handler"
            };
            self.guest(language, expression.trim_end(), InputKind::Fragment)?
        } else {
            self.operand(value, Site::Attribute)?
        };
        if doc.is_some() {
            Ok(doc)
        } else {
            self.event_handler(value)
        }
    }

    pub(super) fn vue_expression(
        &self,
        source: &'a str,
        site: Site,
        filters: bool,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if filters && let Some((head, tail)) = expression::pipeline(source) {
            let Some(first) = self.operand(head, site.operand())? else {
                return Ok(None);
            };
            let mut w = Writer::new(self.context.allocator());
            let group = w.begin_group(false.into(), None);
            w.write_doc(&first);
            let indent = w.begin_indent();
            for filter in expression::parts(tail, "|") {
                let Some(doc) = self.operand(filter, site.operand())? else {
                    return Ok(None);
                };
                w.line();
                w.text("| ");
                w.write_doc(&doc);
            }
            w.end_indent(indent);
            w.end_group(group);
            let doc = w.finish();
            return Ok(Some(if site == Site::Attribute {
                self.wrap_binding(doc)
            } else {
                doc
            }));
        }
        self.operand(source, site)
    }

    fn vue_parameters(&self, source: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let language = if self.typescript {
            "ts-parameters"
        } else {
            "js-parameters"
        };
        self.guest(language, source, InputKind::Fragment)
    }

    fn vue_for(&self, source: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        // Split only at the top level. An initializer can contain strings,
        // nested parameter lists or an 'in' operator.
        let Some((left, op, right)) = [" in ", " of "]
            .into_iter()
            .filter_map(|op| {
                swc_next_markup_parser::split_expression_once(source, op).map(|(l, r)| (l, op, r))
            })
            .min_by_key(|(l, _, _)| l.len())
        else {
            return Ok(None);
        };
        let left = left.trim();
        let bindings = left
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(left);
        let Some(params) = self.vue_parameters(bindings.trim())? else {
            return Ok(None);
        };
        let Some(value) = self.operand(right.trim(), Site::AttributePart)? else {
            return Ok(None);
        };
        let mut w = Writer::new(self.context.allocator());
        w.write_doc(&params);
        w.text(op);
        w.write_doc(&value);
        Ok(Some(w.finish()))
    }
}
