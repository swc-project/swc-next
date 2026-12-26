mod language;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
};

use swc_next_ecma_ast::{Ast, CallExpression, GetSpan, Span, TemplateLiteral};
use swc_next_formatter_core::{Doc, Fragment, LabelId, Writer};

pub(super) use language::{TemplateLanguage, annotated_templates};

use swc_next_formatter_host::{
    DispatchOutcome, EmbeddedError, FormatContext, TemplateDocument, TemplateLayout, TemplateQuasi,
    TemplateRequest,
};

use super::Formatter;
use crate::FormatError;

type Guests<'a> = HashMap<u32, DispatchOutcome<TemplateDocument<'a>>>;

#[derive(Default)]
pub(crate) struct EmbeddedTemplates<'a> {
    pub(super) formatted_arguments: &'a [u32],
    // Inspect direct operands once, only if printing this argument list reaches a template.
    pub(super) pending_call: Cell<Option<CallExpression>>,
    contextual: RefCell<HashMap<u32, TemplateLanguage>>,
    records: Vec<Record<'a>>,
    guests: Guests<'a>,
    call_arguments: RefCell<HashSet<u32>>,
    last_template: Option<(TemplateLiteral, LabelId, Fragment<'a>)>,
}

struct TemplateSite<'a> {
    language: TemplateLanguage,
    span: Span,
    quasis: Vec<TemplateQuasi<'a>>,
}

impl<'a> TemplateSite<'a> {
    fn new(ast: &'a Ast<'_>, template: TemplateLiteral, language: TemplateLanguage) -> Self {
        Self {
            language,
            span: template.span(ast),
            quasis: template_quasis(ast, template),
        }
    }

    fn request(&self) -> TemplateRequest<'a, '_> {
        TemplateRequest {
            language: self.language.name(),
            start: self.span.start,
            end: self.span.end,
            quasis: &self.quasis,
        }
    }

    fn dispatch<'c>(
        &self,
        context: FormatContext<'a, '_>,
        guests: &'c mut Guests<'a>,
    ) -> Result<&'c DispatchOutcome<TemplateDocument<'a>>, EmbeddedError> {
        use std::collections::hash_map::Entry;
        Ok(match guests.entry(self.span.start) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(context.embed_template(self.request())?),
        })
    }
}

enum Record<'a> {
    Template {
        site: TemplateSite<'a>,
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

fn template_quasis<'a>(ast: &'a Ast<'_>, template: TemplateLiteral) -> Vec<TemplateQuasi<'a>> {
    template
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
        .collect()
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn register_template(
        &mut self,
        template: TemplateLiteral,
        language: TemplateLanguage,
        holes: Vec<Fragment<'a>>,
    ) -> Result<Option<LabelId>, FormatError> {
        let site = TemplateSite::new(self.ast, template, language);
        let host = self.template_host;
        let records = self
            .embedded_templates
            .as_deref_mut()
            .expect("embedding is enabled");
        if let Some(context) = host
            && matches!(
                site.dispatch(*context, &mut records.guests)
                    .map_err(FormatError::embedded)?,
                DispatchOutcome::Fallback(_)
            )
        {
            return Ok(None);
        }
        Ok(Some(records.label(Record::Template { site, holes })))
    }

    pub(super) fn template_records(&mut self) -> &mut EmbeddedTemplates<'a> {
        self.embedded_templates
            .as_deref_mut()
            .expect("embedding is enabled")
    }
}

impl<'a> EmbeddedTemplates<'a> {
    pub(crate) fn new(formatted_arguments: &'a [u32]) -> Box<Self> {
        Box::new(Self {
            formatted_arguments,
            ..Default::default()
        })
    }

    pub(super) fn raw_argument_owns_callee(&self, start: u32) -> bool {
        if self.formatted_arguments.binary_search(&start).is_ok() {
            return false;
        }
        self.call_arguments.borrow_mut().insert(start);
        true
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty()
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
        id: Option<LabelId>,
        value: Fragment<'a>,
    ) {
        self.last_template = id.map(|id| (template, id, value));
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
        mut self,
        mut root: Doc<'a>,
        context: FormatContext<'a, '_>,
        with_call_layouts: impl FnOnce(&'a [u32]) -> Result<(Doc<'a>, Box<Self>), FormatError>,
    ) -> Result<Writer<'a>, FormatError> {
        // Range selection is final here. Only its surviving guests may call the
        // host. A declined range keeps every ordinary JS interpolation layout.
        let mut formatted = false;
        let mut call_arguments = context.allocator().vec();
        for record in &self.records {
            if let Record::Template { site, holes } = record
                && let DispatchOutcome::Formatted(guest) = site
                    .dispatch(context, &mut self.guests)
                    .map_err(FormatError::embedded)?
            {
                formatted = true;
                if self.call_arguments.get_mut().remove(&site.span.start)
                    && guest.layout != TemplateLayout::Ordinary
                    && guest.doc.has_interpolation_slots(holes.len())
                {
                    call_arguments.push(site.span.start);
                }
            }
        }
        if !call_arguments.is_empty() {
            call_arguments.sort_unstable();
            let (doc, mut records) = with_call_layouts(call_arguments.into_bump_slice())?;
            records.guests = self.guests;
            self = *records;
            root = doc;
        }
        let mut writer = Writer::new(context.allocator());
        let root = writer.import_doc(&root);
        if !formatted {
            let fallback = writer.resolve_labels(root, &[]);
            writer.write_fragment(fallback);
            return Ok(writer);
        }
        let mut replacements = Vec::with_capacity(self.records.len());
        let mut layouts = Vec::with_capacity(self.records.len());
        for record in &self.records {
            let (fragment, layout) = match record {
                Record::Template { site, holes } => {
                    let guest = site
                        .dispatch(context, &mut self.guests)
                        .map_err(FormatError::embedded)?;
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
                    // A single line has no continuation indentation. Probe it at
                    // unlimited width independently of the host's print settings.
                    let chosen = writer
                        .single_line_fragment(expression, Default::default())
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
        template_data: fn(TemplateRequest<'_, '_>, &mut Vec<u8>),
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
                Record::Template { site, holes } => {
                    let TemplateSite {
                        language,
                        span,
                        quasis,
                    } = site;
                    let needs_call_layout = self.call_arguments.borrow().contains(&span.start);
                    let mut data = vec![0, *language as u8 | (u8::from(needs_call_layout) << 7)];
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
                    template_data(site.request(), &mut data);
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
