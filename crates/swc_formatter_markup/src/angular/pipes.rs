//! Pipes bind tighter than conditionals and looser than binary operators.
//! Keep each nested pipe in an explicit group when projecting its surrounding
//! expression to the JS producer.
use super::*;

const MAX_DEPTH: usize = 32;

pub(super) fn has_pipe(source: &str) -> bool {
    source.contains('|') && source.split("||").any(|part| part.contains('|'))
}

fn parenthesized(source: &str) -> Option<&str> {
    let (inner, rest) = split_expression_once(source.strip_prefix('(')?, ")")?;
    rest.is_empty().then(|| inner.trim())
}

struct Group<'a> {
    start: usize,
    head: &'a str,
    tail: &'a str,
    end: usize,
}

// Each delimiter cursor advances monotonically. Only the markup scanner
// needs to understand strings, comments and the matching delimiters.
fn grouped_pipes<'a>(
    source: &'a str,
    offset: usize,
    depth: usize,
    groups: &mut Vec<Group<'a>>,
) -> Option<()> {
    if !has_pipe(source) || !source.contains('(') {
        return Some(());
    }
    if depth == MAX_DEPTH {
        return None;
    }
    let mut next = [("(", ")"), ("[", "]"), ("{", "}")]
        .map(|(open, close)| (open, close, split_expression_once(source, open)));
    while let Some((open, close, cursor)) = next
        .iter_mut()
        .filter(|(_, _, cursor)| cursor.is_some())
        .max_by_key(|(_, _, cursor)| cursor.unwrap().1.len())
    {
        let (_, rest) = cursor.take()?;
        let (inner, after) = split_expression_once(rest, close)?;
        *cursor = split_expression_once(after, open);
        let start = offset + source.len() - rest.len();
        if *open == "("
            && let Some((head, tail)) = expression::pipeline(inner)
        {
            // A postfix operator forces a grouped receiver in both grammars.
            // Let JS lay out its complete chain when no pipe argument or
            // conditional requires host syntax inside that receiver.
            if after.trim_start().starts_with(['.', '[', '('])
                && !inner.contains(':')
                && !has_pipe(head)
            {
                continue;
            }
            groups.push(Group {
                start,
                head,
                tail,
                end: start + inner.len(),
            });
        } else {
            grouped_pipes(inner, start, depth + 1, groups)?;
        }
    }
    Some(())
}

impl<'a> Formatter<'a, '_> {
    fn grouped_pipe_operand(&self, doc: Doc<'a>, property: bool) -> Doc<'a> {
        let mut w = Writer::new(self.context.allocator());
        w.group(false, |w| {
            // The guest sees a single value token. Supply the break between
            // a property key and its grouped value here.
            if property {
                w.indent(|w| {
                    w.soft_line();
                    w.text("(");
                    w.write_doc(&doc);
                    w.text(")");
                });
            } else {
                w.text("(");
                w.indent(|w| {
                    w.soft_line();
                    w.write_doc(&doc);
                });
                w.soft_line();
                w.text(")");
            }
        });
        w.finish()
    }

    pub(super) fn angular_operand(
        &self,
        source: &'a str,
        site: Site,
        depth: usize,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if !source.contains('|') {
            return self.operand(source, site);
        }
        self.operand_with_pipes(source, site, depth)
    }

    fn operand_with_pipes(
        &self,
        source: &'a str,
        site: Site,
        depth: usize,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let mut groups = Vec::new();
        if grouped_pipes(source, 0, depth, &mut groups).is_none() {
            return Ok(None);
        }
        if groups.is_empty() {
            return self.operand(source, site);
        }
        let mut slots = expression::Slots::default();
        let mut text = String::new();
        let mut cursor = 0;
        for Group {
            start,
            head,
            tail,
            end,
        } in groups
        {
            let after = source[end + 1..].trim_start();
            let property =
                after.starts_with(['}', ',']) && source[..start - 1].trim_end().ends_with(':');
            let nested = if property && after.starts_with('}') && site == Site::Interpolation {
                site
            } else {
                site.operand()
            };
            let Some(doc) = self.pipe_chain(head, tail, nested, depth + 1)? else {
                return Ok(None);
            };
            // Keep the delimiters in the guest input: they may be call
            // delimiters. Grouping of the pipe itself belongs to the host.
            text.push_str(&source[cursor..start]);
            slots.push(&mut text, self.grouped_pipe_operand(doc, property));
            cursor = end;
        }
        text.push_str(&source[cursor..]);
        let Some(doc) = self.operand(self.context.allocator().alloc_str(&text), site)? else {
            return Ok(None);
        };
        Ok(slots.fill(source, doc, Writer::new(self.context.allocator())))
    }

    pub(super) fn pipe_chain(
        &self,
        mut head: &'a str,
        tail: &'a str,
        site: Site,
        depth: usize,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let mut leading = Vec::new();
        let mut grouped = false;
        let mut level = depth;
        // Flatten a pipeline only when the entire left operand is that
        // pipeline. Grouping a conditional changes which branch is piped.
        while let Some(inner) = parenthesized(head) {
            level += 1;
            if level >= MAX_DEPTH {
                return Ok(None);
            }
            if let Some((base, steps)) = expression::pipeline(inner) {
                if split_expression_once(base, ":").is_some() {
                    // This pipe belongs to the false branch, not the chain.
                    break;
                }
                leading.push(steps);
                head = base;
                grouped = false;
            } else {
                head = inner;
                grouped = true;
            }
        }
        let Some(mut first) = self.angular_operand(head, site.operand(), level)? else {
            return Ok(None);
        };
        if grouped && split_expression_once(head, ":").is_some() {
            first = self.grouped_pipe_operand(first, false);
        }
        let mut w = Writer::new(self.context.allocator());
        let group = w.begin_group(false.into(), None);
        w.write_doc(&first);
        let steps = (depth == 0).then(|| w.begin_indent());
        for step in leading
            .into_iter()
            .rev()
            .chain([tail])
            .flat_map(|part| parts(part, "|"))
        {
            w.line();
            w.text("| ");
            let mut args = parts(step, ":");
            let name = args.next().unwrap();
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '-'))
            {
                return Ok(None);
            }
            let pipe = w.begin_group(false.into(), None);
            w.text(name);
            let values = w.begin_indent();
            let mut args = args.enumerate().peekable();
            while let Some((i, arg)) = args.next() {
                let doc = if site == Site::Interpolation
                    && depth != 0
                    && args.peek().is_none()
                    && !has_pipe(arg)
                {
                    self.guest("angular-before-brace", arg, InputKind::Fragment)?
                } else {
                    let site = if site == Site::Attribute {
                        site.operand()
                    } else {
                        site
                    };
                    self.angular_operand(arg, site, depth)?
                };
                let Some(doc) = doc else {
                    return Ok(None);
                };
                if i == 0 {
                    w.soft_line();
                } else {
                    w.line();
                }
                w.text(": ");
                w.align(": ".len(), |w| w.write_doc(&doc));
            }
            w.end_indent(values);
            w.end_group(pipe);
        }
        if let Some(steps) = steps {
            w.end_indent(steps);
        }
        w.end_group(group);
        let doc = w.finish();
        Ok(Some(if site == Site::Attribute {
            self.wrap_binding(doc)
        } else {
            doc
        }))
    }
}
