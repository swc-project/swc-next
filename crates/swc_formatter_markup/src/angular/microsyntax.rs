//! Angular owns the separators and local names in structural directives.
//! Only complete expressions inside a clause are delegated to the guest.
use super::*;
use expression::parts;
use template::keyword_arg;

fn identifier(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '$' | '_')
}

fn take_name(s: &str) -> (&str, &str) {
    let rest = s.trim_start_matches(identifier);
    (&s[..s.len() - rest.len()], rest.trim_start())
}

fn of(s: &str) -> Option<&str> {
    let (name, rest) = take_name(s);
    (name == "of").then(|| rest.strip_prefix(':').unwrap_or(rest).trim_start())
}

fn alias(s: &str) -> (&str, Option<&str>) {
    if let Some((expr, name)) = s.rsplit_once(space)
        && !name.is_empty()
        && name.chars().all(identifier)
        && let Some(rest) = expr.trim_end().strip_suffix("as")
        && rest.ends_with(space)
    {
        (rest.trim_end(), Some(name))
    } else {
        (s, None)
    }
}

impl<'a> Formatter<'a, '_> {
    pub(crate) fn microsyntax(
        &self,
        source: &'a str,
        attribute: bool,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let mut w = Writer::new(self.context.allocator());
        let mut first = true;
        let mut local = false;
        for clause in parts(source, ";").filter(|s| !s.is_empty()) {
            let mut declarations = false;
            for part in parts(clause, ",").filter(|s| !s.is_empty()) {
                let join_of = local && of(part).is_some();
                if !first {
                    if join_of {
                        w.space();
                    } else if declarations {
                        w.text(", ");
                    } else {
                        w.text(";");
                        w.line();
                    }
                }
                local = false;
                let (expr, binding) = alias(part);
                let variable = keyword_arg(expr, "let");
                let (key, rest) = take_name(variable.unwrap_or(expr));
                let value = if variable.is_some() || declarations {
                    if key.is_empty() {
                        return Ok(None);
                    }
                    if variable.is_some() {
                        w.text("let ");
                    }
                    w.text(key);
                    if let Some(items) = of(rest) {
                        w.text(" of ");
                        Some(items)
                    } else if let Some(rhs) = rest.strip_prefix('=') {
                        w.text(" = ");
                        declarations = !attribute;
                        Some(rhs.trim_start())
                    } else if rest.is_empty() {
                        local = true;
                        None
                    } else {
                        return Ok(None);
                    }
                } else if first
                    && !key.is_empty()
                    && let Some(items) = of(rest)
                {
                    w.text(key);
                    w.text(" of ");
                    Some(items)
                } else if join_of {
                    w.text("of ");
                    of(part)
                } else if !first && !key.is_empty() && !rest.is_empty() {
                    w.text(key);
                    let value = rest.strip_prefix(':').unwrap_or(rest).trim_start();
                    if matches!(key, "as" | "then" | "else" | "track") {
                        w.space();
                    } else {
                        w.text(": ");
                    }
                    if key == "then"
                        && let (target, tail) = take_name(value)
                        && !target.is_empty()
                        && let Some(other) = keyword_arg(tail, "else")
                    {
                        w.text(target);
                        w.text(";");
                        w.line();
                        w.text("else ");
                        Some(other)
                    } else {
                        Some(value)
                    }
                } else {
                    Some(expr)
                };
                if let Some(value) = value {
                    // The separator before a keyed binding is optional.
                    let split = if first && value.contains("trackBy") {
                        swc_next_markup_parser::split_expression_once(value, " trackBy").and_then(
                            |(lhs, rhs)| {
                                Some((
                                    lhs.trim_end(),
                                    rhs.trim_start().strip_prefix(':')?.trim_start(),
                                ))
                            },
                        )
                    } else {
                        None
                    };
                    let (value, track) =
                        split.map_or((value, None), |(left, right)| (left, Some(right)));
                    let Some(doc) = self.angular_expression(value, Site::part(attribute))? else {
                        return Ok(None);
                    };
                    w.write_doc(&doc);
                    if let Some(track) = track {
                        let Some(doc) = self.angular_expression(track, Site::part(attribute))?
                        else {
                            return Ok(None);
                        };
                        w.text(";");
                        w.line();
                        w.text("trackBy: ");
                        w.write_doc(&doc);
                    }
                }
                if let Some(name) = binding {
                    w.text(" as ");
                    w.text(name);
                }
                first = false;
            }
        }
        Ok((!first).then(|| w.finish()))
    }
}
