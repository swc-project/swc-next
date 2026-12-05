mod language;

use std::{cell::OnceCell, collections::HashMap};

use swc_next_ecma_ast::{Ast, GetSpan, TemplateLiteral};
use swc_next_formatter_core::{Doc, Fragment, LabelId, Writer};

pub(super) use language::TemplateLanguage;

use swc_next_formatter_host::{
    DispatchOutcome, EmbeddedError, FormatContext, TemplateLayout, TemplateQuasi, TemplateRequest,
};

use super::Formatter;
use crate::FormatError;

#[derive(Default)]
pub(crate) struct EmbeddedTemplates<'a> {
    contextual: OnceCell<HashMap<u32, TemplateLanguage>>,
    records: Vec<Record<'a>>,
    last_template: Option<(TemplateLiteral, LabelId, Fragment<'a>)>,
}

enum Record<'a> {
    Template {
        language: TemplateLanguage,
        start: u32,
        end: u32,
        quasis: Vec<TemplateQuasi<'a>>,
        holes: Vec<Fragment<'a>>,
    },
    Parent {
        template: LabelId,
        hug: Fragment<'a>,
        separate: Option<Fragment<'a>>,
    },
    Interpolation {
        expression: Fragment<'a>,
        multiline: Fragment<'a>,
    },
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn template_records(&mut self) -> &mut EmbeddedTemplates<'a> {
        self.embedded_templates
            .as_deref_mut()
            .expect("embedding is enabled")
    }
}

impl<'a> EmbeddedTemplates<'a> {
    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Raw quasis refer to source spans. Cooked languages also carry escape-decoded
    /// text when it differs from the normalized raw value. Holes refer to complete JS Docs.
    pub(super) fn register(
        &mut self,
        ast: &'a Ast<'_>,
        template: TemplateLiteral,
        language: TemplateLanguage,
        holes: Vec<Fragment<'a>>,
    ) -> LabelId {
        let span = template.span(ast);
        let quasis = template
            .quasis(ast)
            .iter()
            .map(|id| {
                let element = ast.get_node_in_sub_range(id);
                let span = element.span(ast);
                TemplateQuasi {
                    start: span.start,
                    end: span.end,
                    raw: ast.get_utf8(element.raw(ast)),
                    cooked: ast.get_wtf8(element.cooked(ast)).as_str(),
                }
            })
            .collect();
        self.label(Record::Template {
            language,
            start: span.start,
            end: span.end,
            quasis,
            holes,
        })
    }

    fn label(&mut self, record: Record<'a>) -> LabelId {
        let id = LabelId(
            self.records
                .len()
                .try_into()
                .expect("document transport exceeds u32 capacity"),
        );
        self.records.push(record);
        id
    }

    pub(super) fn register_interpolation(
        &mut self,
        expression: Fragment<'a>,
        multiline: Fragment<'a>,
    ) -> LabelId {
        self.label(Record::Interpolation {
            expression,
            multiline,
        })
    }

    pub(super) fn finish_template(
        &mut self,
        template: TemplateLiteral,
        id: LabelId,
        value: Fragment<'a>,
    ) {
        self.last_template = Some((template, id, value));
    }

    pub(super) fn start_parent(&mut self) {
        self.last_template = None;
    }

    /// Attach parent frames to the same child that supplied the guest Doc.
    /// An unsuccessful guest always retains the complete ordinary JS frame.
    pub(super) fn write_parent(
        &mut self,
        template: TemplateLiteral,
        fallback: Fragment<'a>,
        writer: &mut Writer<'a>,
        frames: impl FnOnce(
            &mut Writer<'a>,
            Fragment<'a>,
        ) -> Option<(Fragment<'a>, Option<Fragment<'a>>)>,
    ) {
        if let Some((child, id, value)) = self.last_template.take()
            && child == template
            && let Some((hug, separate)) = frames(writer, value)
        {
            let label = self.label(Record::Parent {
                template: id,
                hug,
                separate,
            });
            writer.label(label, |w| w.write_fragment(fallback));
        } else {
            writer.write_fragment(fallback);
        }
    }

    /// Resolve nested sites before parents. Import the root first so its exported
    /// interpolation and alternative fragments retain their named-group IDs.
    pub(crate) fn resolve(
        &self,
        root: Doc<'a>,
        context: FormatContext<'a, '_>,
    ) -> Result<Writer<'a>, EmbeddedError> {
        let mut writer = Writer::new(context.allocator());
        let root = writer.import_doc(&root);
        let mut replacements = Vec::with_capacity(self.records.len());
        let mut layouts = Vec::with_capacity(self.records.len());
        // Multiple speculative JS layouts can refer to the same source template.
        let mut guests = HashMap::new();
        for record in &self.records {
            let (fragment, layout) = match record {
                Record::Template {
                    language,
                    start,
                    end,
                    quasis,
                    holes,
                } => {
                    let guest = match guests.entry(*start) {
                        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                        std::collections::hash_map::Entry::Vacant(entry) => {
                            entry.insert(context.embed_template(TemplateRequest {
                                language: language.name(),
                                start: *start,
                                end: *end,
                                quasis,
                            })?)
                        }
                    };
                    if let DispatchOutcome::Formatted(guest) = guest {
                        let holes: Vec<_> = holes
                            .iter()
                            .map(|&hole| writer.resolve_labels(hole, &replacements))
                            .collect();
                        let fragment = writer.interpolate(&guest.doc, &holes);
                        (fragment, fragment.map(|_| guest.layout))
                    } else {
                        (None, None)
                    }
                }
                Record::Parent {
                    template,
                    hug,
                    separate,
                } => {
                    let alternate = match layouts[template.0 as usize] {
                        Some(TemplateLayout::Hug) => Some(*hug),
                        Some(TemplateLayout::Separate) => *separate,
                        _ => None,
                    };
                    (
                        alternate.map(|frame| writer.resolve_labels(frame, &replacements)),
                        None,
                    )
                }
                Record::Interpolation {
                    expression,
                    multiline,
                } => {
                    let expression = writer.resolve_labels(*expression, &replacements);
                    let chosen = writer
                        .single_line_fragment(expression, context.print_options())
                        .unwrap_or_else(|| writer.resolve_labels(*multiline, &replacements));
                    (Some(chosen), None)
                }
            };
            replacements.push(fragment);
            layouts.push(layout);
        }
        let resolved = writer.resolve_labels(root, &replacements);
        writer.write_fragment(resolved);
        Ok(writer)
    }

    pub(crate) fn encode(
        &self,
        doc: Doc<'a>,
        range_record: Option<[u8; 8]>,
    ) -> Result<Vec<u8>, FormatError> {
        let mut fragments = Vec::new();
        let mut export = |fragment| {
            fragments.push(fragment);
            u32::try_from(fragments.len()).expect("document transport exceeds u32 capacity")
        };
        let mut records: Vec<_> = self
            .records
            .iter()
            .map(|record| match record {
                Record::Template {
                    language,
                    quasis,
                    holes,
                    ..
                } => {
                    let mut data = vec![0, *language as u8];
                    data.extend((quasis.len() as u32).to_le_bytes());
                    for (index, quasi) in quasis.iter().enumerate() {
                        data.extend(quasi.start.to_le_bytes());
                        data.extend(quasi.end.to_le_bytes());
                        if language.uses_cooked() {
                            let cooked = quasi.cooked.expect("validated cooked text");
                            if cooked == quasi.raw {
                                data.extend(u32::MAX.to_le_bytes());
                            } else {
                                data.extend((cooked.len() as u32).to_le_bytes());
                                data.extend(cooked.as_bytes());
                            }
                        }
                        if let Some(&hole) = holes.get(index) {
                            data.extend(export(hole).to_le_bytes());
                        }
                    }
                    data
                }
                Record::Parent {
                    template,
                    hug,
                    separate,
                } => {
                    let mut data = vec![1];
                    data.extend(template.0.to_le_bytes());
                    data.extend(export(*hug).to_le_bytes());
                    if let Some(separate) = separate {
                        data.extend(export(*separate).to_le_bytes());
                    }
                    data
                }
                Record::Interpolation {
                    expression,
                    multiline,
                } => {
                    let mut data = vec![2];
                    data.extend(export(*expression).to_le_bytes());
                    data.extend(export(*multiline).to_le_bytes());
                    data
                }
            })
            .collect();
        records.extend(range_record.map(Vec::from));
        doc.encode_with_label_fragments(&records, &fragments)
            .map_err(|_| {
                FormatError::unsupported(
                    "embedded template document size",
                    None,
                    Default::default(),
                )
            })
    }
}
