//! Svelte moves component-level options, scripts and styles as units.
//! Partition once, keeping each section and its leading comments in source order.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Options,
    Module,
    Instance,
    Markup,
    Style,
}

fn prose(child: Child<'_>) -> bool {
    !child.verbatim && matches!(child.node.kind, T(K::Text | K::Entity))
}

impl<'a> Formatter<'a, '_> {
    fn section(&self, child: Child<'_>) -> Section {
        let Some(tag) = child.node.find(R(S::StartTag)) else {
            return Section::Markup;
        };
        match tag.tag_name(self.source) {
            "svelte:options" => Section::Options,
            "style" => Section::Style,
            "script"
                if tag.attribute(self.source, "module").is_some()
                    || tag.attribute(self.source, "context") == Some("module") =>
            {
                Section::Module
            }
            "script" => Section::Instance,
            _ => Section::Markup,
        }
    }

    pub(super) fn svelte_sections(
        &self,
        nodes: &[syntax::Entry],
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        // With preserveWhitespace even the separators between sections are
        // rendered text. Keep their source order and all intervening bytes.
        if self.preserve_whitespace {
            let mut end = 0;
            for mut child in self.visible(nodes, Flow::Root) {
                w.literal_text(&self.source[end..child.node.span.start as usize]);
                child.verbatim |= child.node.kind == T(K::Text);
                self.child(child, Gap::None, w)?;
                end = child.node.span.end as usize;
            }
            return Ok(());
        }
        let mut sections: [Vec<(Child<'_>, Whitespace)>; 5] = Default::default();
        // Keep the strongest original gap across a moved section. Two lines
        // on opposite sides of a script do not constitute a blank line.
        let mut pending = Whitespace::None;
        let mut push = |section: Section, (child, gap)| {
            pending = pending.max(gap);
            let before = if section == Section::Markup {
                std::mem::replace(&mut pending, Whitespace::None)
            } else {
                gap
            };
            sections[section as usize].push((child, before));
        };
        let mut comments = Vec::new();
        let mut previous = None;
        let mut section = Section::Markup;
        for child in self.visible(nodes, Flow::Root) {
            if child.node.damaged {
                return self.children(nodes, Flow::Root, Tail::None, w);
            }
            let gap = previous.map_or(Whitespace::None, |end| {
                Whitespace::from_source(&self.source[end..child.node.span.start as usize])
            });
            previous = Some(child.node.span.end as usize);
            if gap == Whitespace::Blank {
                for comment in comments.drain(..) {
                    push(Section::Markup, comment);
                }
            }
            if child.node.kind == T(K::Comment) && !child.verbatim {
                if !child
                    .node
                    .comment(self.source)
                    .is_some_and(|text| text.starts_with("#endregion"))
                {
                    comments.push((child, gap));
                    continue;
                }
            } else {
                section = self.section(child);
            }
            for comment in comments.drain(..) {
                push(section, comment);
            }
            push(section, (child, gap));
        }
        for comment in comments {
            push(Section::Markup, comment);
        }

        let mut first = true;
        for (index, children) in sections.into_iter().enumerate() {
            if children.is_empty() {
                continue;
            }
            if !first {
                w.hard_line();
                w.hard_line();
            }
            first = false;
            self.write_section(children, index == Section::Markup as usize, w)?;
        }
        Ok(())
    }

    fn write_section(
        &self,
        children: Vec<(Child<'_>, Whitespace)>,
        markup: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let mut previous: Option<Child<'_>> = None;
        let mut children = children.into_iter().peekable();
        while let Some((mut child, gap)) = children.next() {
            if let Some(prev) = previous {
                if !markup && (prev.node.kind == T(K::Comment) || child.node.kind == T(K::Comment))
                {
                    if gap == Whitespace::Blank {
                        w.hard_line();
                    }
                    w.hard_line();
                } else {
                    self.between(prev, child, Flow::Root, gap, w);
                }
            }

            // Once a section moves away, adjacent text forms one run. Give
            // it the same word boundaries and fill as uninterrupted prose.
            if prose(child) && children.peek().is_some_and(|(next, _)| prose(*next)) {
                let mut text = child.node.text(self.source).to_owned();
                while let Some((next, gap)) = children.next_if(|(next, _)| prose(*next)) {
                    if gap != Whitespace::None {
                        text.push(' ');
                    }
                    text.push_str(next.node.text(self.source));
                    child = next;
                }
                words(self.context.allocator().alloc_str(&text), None, w);
            } else {
                self.child(child, Gap::None, w)?;
            }
            previous = Some(child);
        }
        Ok(())
    }
}
