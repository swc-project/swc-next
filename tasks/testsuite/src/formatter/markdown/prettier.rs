use std::{
    cell::Cell,
    collections::{HashMap, HashSet, hash_map::Entry},
    fmt::Display,
    io,
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer, Serialize, de};
use swc_next_allocator::CloneIn;
use swc_next_formatter::markdown::{MarkdownDocumentProducer, SyntaxOptions};
use swc_next_formatter_core::Doc;
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedError, FallbackReason,
    FormatContext, TextRequest,
};

use super::OptionSet;
use crate::formatter::prettier::PrettierWorker;

#[derive(Serialize)]
struct Request<'a> {
    source: &'a str,
    options: &'a OptionSet,
    filepath: &'a Path,
}

#[derive(Deserialize)]
struct Response {
    fences: Vec<Fence>,
}

#[derive(Deserialize)]
struct Fence {
    #[serde(default)]
    parent: usize,
    language: String,
    source: String,
    #[serde(default)]
    markdown: bool,
    #[serde(deserialize_with = "decode_doc")]
    doc: Option<Vec<u8>>,
}

fn decode_doc<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<u8>>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|doc| STANDARD.decode(doc).map_err(de::Error::custom))
        .transpose()
}

pub(super) struct Collector {
    worker: PrettierWorker,
    cache: HashMap<Vec<u8>, Vec<Fence>>,
}

impl Collector {
    pub(super) fn start(crate_root: &Path) -> Result<Self, String> {
        Ok(Self {
            worker: PrettierWorker::start(
                &crate_root.join("scripts/prettier-markdown-fences.mjs"),
            )?,
            cache: HashMap::new(),
        })
    }

    pub(super) fn finish(self) -> Result<(), String> {
        self.worker.finish()
    }

    pub(super) fn format<E: Display>(
        &mut self,
        source: &str,
        options: &OptionSet,
        filepath: &Path,
        syntax: SyntaxOptions,
        is_range: bool,
        render: impl Fn(&dyn EmbeddedDispatcher) -> Result<String, E>,
    ) -> Result<Rendered, String> {
        if syntax.dialect == swc_next_formatter::markdown::Dialect::Mdx {
            // The Markdown collector only handles fenced blocks. Exercise
            // the production native dispatcher for JSX and module fragments.
            let mut dispatcher = swc_next_formatter::BuiltinFormatters::for_markdown(syntax);
            dispatcher.js = super::format_options(options, source)?.js.into();
            return Ok(Rendered {
                text: render(&dispatcher).map_err(|error| error.to_string())?,
                alignment: None,
            });
        }
        let fences = self.fences(source, options, filepath)?;
        render_fences(fences, syntax, is_range, render)
    }

    fn fences(
        &mut self,
        source: &str,
        options: &OptionSet,
        filepath: &Path,
    ) -> Result<&[Fence], String> {
        let request = serde_json::to_vec(&Request {
            source,
            options,
            filepath,
        })
        .map_err(|error| format!("encode Prettier fence request: {error}"))?;
        Ok(match self.cache.entry(request) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let response: Response = self.worker.request(entry.key())?;
                entry.insert(response.fences)
            }
        })
    }
}

pub(super) struct Rendered {
    pub(super) text: String,
    pub(super) alignment: Option<String>,
}

fn render_fences<E: Display>(
    fences: &[Fence],
    syntax: SyntaxOptions,
    is_range: bool,
    render: impl Fn(&dyn EmbeddedDispatcher) -> Result<String, E>,
) -> Result<Rendered, String> {
    let dispatcher = Dispatcher::new(fences, syntax, true)?;
    let mut text = render(&dispatcher).map_err(|error| error.to_string())?;
    let alignment = dispatcher.alignment_error(is_range);
    if alignment.is_some() {
        let preserve = Dispatcher::new(fences, syntax, false)?;
        text = render(&preserve).map_err(|error| error.to_string())?;
    }
    Ok(Rendered { text, alignment })
}

#[derive(Default)]
struct FenceGroup<'a> {
    occurrences: Vec<(usize, &'a Fence)>,
    visited: Cell<usize>,
    has_documents: bool,
}

impl FenceGroup<'_> {
    fn aligned(&self, partial: bool) -> bool {
        let visited = self.visited.get();
        if !self.has_documents || visited == self.occurrences.len() {
            return true;
        }
        if !partial || visited > self.occurrences.len() {
            return false;
        }
        // When only some identical fences are selected, their guest documents must
        // be interchangeable. Nested Markdown also depends on its child records.
        let first = self.occurrences[0].1;
        visited == 0
            || self
                .occurrences
                .iter()
                .all(|(_, fence)| !fence.markdown && fence.doc == first.doc)
    }
}

struct Dispatcher<'a> {
    groups: HashMap<(usize, &'a str, &'a str), FenceGroup<'a>>,
    parent: Cell<Option<usize>>,
    syntax: SyntaxOptions,
    use_documents: bool,
}

impl<'a> Dispatcher<'a> {
    fn new(
        fences: &'a [Fence],
        syntax: SyntaxOptions,
        use_documents: bool,
    ) -> Result<Self, String> {
        let mut groups: HashMap<_, FenceGroup<'a>> = HashMap::new();
        let mut descendant_documents = vec![false; fences.len() + 1];
        // Mark the Markdown ancestors that establish a path to an official Doc.
        for (index, fence) in fences.iter().enumerate().rev() {
            let ordinal = index + 1;
            if fence.parent >= ordinal || (fence.parent != 0 && !fences[fence.parent - 1].markdown)
            {
                return Err(format!(
                    "invalid parent {} for official fence #{ordinal}",
                    fence.parent,
                ));
            }
            if fence.markdown && fence.doc.is_some() {
                return Err(format!(
                    "unexpected guest document for Markdown fence #{ordinal}",
                ));
            }

            let has_documents = fence.doc.is_some() || descendant_documents[ordinal];
            descendant_documents[fence.parent] |= has_documents;
            let key = (fence.parent, fence.language.as_str(), fence.source.as_str());
            let group = groups.entry(key).or_default();
            group.occurrences.push((ordinal, fence));
            group.has_documents |= has_documents;
        }
        for group in groups.values_mut() {
            group.occurrences.reverse();
        }
        Ok(Self {
            groups,
            parent: Cell::new(Some(0)),
            syntax,
            use_documents,
        })
    }

    fn alignment_error(&self, is_range: bool) -> Option<String> {
        // The root selection can omit fences. Each Markdown fence it enters is formatted in full.
        let mut complete_parents = HashSet::new();
        if is_range {
            for group in self.groups.values() {
                complete_parents.extend(
                    group
                        .occurrences
                        .iter()
                        .take(group.visited.get())
                        .filter_map(|(id, fence)| fence.markdown.then_some(*id)),
                );
            }
        }
        let group = self
            .groups
            .iter()
            .filter(|((parent, _, _), group)| {
                !group.aligned(is_range && !complete_parents.contains(parent))
            })
            .map(|(_, group)| group)
            .min_by_key(|group| group.occurrences[0].0)?;
        let (ordinal, fence) = group.occurrences[0];
        Some(format!(
            "fence group starting at official #{} under parent #{} {:?} ({} body bytes): {} official occurrences, {} native requests",
            ordinal,
            fence.parent,
            fence.language,
            fence.source.len(),
            group.occurrences.len(),
            group.visited.get(),
        ))
    }

    fn next_fence(&self, language: &str, source: &str) -> Option<(usize, &Fence)> {
        let parent = self.parent.get()?;
        // Prettier identifies a block by the logical lines before the
        // closing separator. The native request carries the full document.
        let key = source.strip_suffix('\n').unwrap_or(source);
        let group = self.groups.get(&(parent, language, key))?;
        let index = group.visited.get();
        group.visited.set(index + 1);
        group.occurrences.get(index).copied()
    }

    fn format_markdown<'session>(
        &self,
        context: FormatContext<'session, '_>,
        source: &'session str,
        parent: Option<usize>,
    ) -> DispatchResult<Doc<'session>> {
        let previous = self.parent.replace(parent);
        let document = context.produce(&MarkdownDocumentProducer, source, &self.syntax);
        self.parent.set(previous);
        document.map(DispatchOutcome::Formatted)
    }
}

impl EmbeddedDispatcher for Dispatcher<'_> {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        let unsupported = Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
        let Some((ordinal, fence)) = self.next_fence(request.language, request.source) else {
            if request.language.eq_ignore_ascii_case("md")
                || request.language.eq_ignore_ascii_case("markdown")
            {
                return self.format_markdown(context, request.source, None);
            }
            return unsupported;
        };
        if fence.markdown {
            return self.format_markdown(context, request.source, Some(ordinal));
        }
        let Some(bytes) = fence.doc.as_ref().filter(|_| self.use_documents) else {
            return unsupported;
        };
        let allocator = context.allocator();
        let bytes = bytes.as_slice().clone_in(allocator);
        let document = Doc::decode(allocator, bytes).map_err(|error| {
            EmbeddedError::new(io::Error::other(format!(
                "decode Prettier document for fence #{} {:?}: {error}",
                ordinal, fence.language,
            )))
        })?;
        Ok(DispatchOutcome::Formatted(document))
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_formatter::markdown;
    use swc_next_formatter_core::Writer;

    use super::*;

    fn fence(language: &str, source: &str, doc: Option<Vec<u8>>) -> Fence {
        Fence {
            parent: 0,
            language: language.into(),
            source: source.into(),
            markdown: false,
            doc,
        }
    }

    fn formatted(text: &str) -> Vec<u8> {
        let arena = Allocator::new();
        let mut writer = Writer::new(&arena);
        writer.text(text);
        writer.finish().encode()
    }

    fn render(source: &str, fences: &[Fence]) -> Result<Rendered, String> {
        render_fences(fences, SyntaxOptions::default(), false, |dispatcher| {
            markdown::format_with_dispatcher(source, markdown::FormatOptions::default(), dispatcher)
        })
    }

    #[test]
    fn explicit_fallback() {
        let response = r#"{"fences":[{"language":"js","source":"one","doc":null}]}"#;
        assert!(
            serde_json::from_str::<Response>(response).unwrap().fences[0]
                .doc
                .is_none()
        );

        let response = r#"{"fences":[{"language":"js","source":"one"}]}"#;
        assert!(serde_json::from_str::<Response>(response).is_err());

        let response = r#"{"fences":[{"language":"js","source":"one","doc":"!"}]}"#;
        assert!(serde_json::from_str::<Response>(response).is_err());

        let invalid = [fence("js", "one", Some(vec![0]))];
        assert!(render("```js\none\n```\n", &invalid).is_err());
    }

    #[test]
    fn fence_alignment() {
        let source = "```js\none\n```\n\n```ts\ntwo\n```\n";
        let matching = [
            fence("js", "one", Some(formatted("formatted"))),
            fence("ts", "two", None),
        ];
        let escaped_label = "```j&#115;\none\n```\n\n```ts\ntwo\n```\n";
        let result = render(escaped_label, &matching).unwrap();
        assert_eq!(result.text, "```js\nformatted\n```\n\n```ts\ntwo\n```\n");
        assert!(result.alignment.is_none());

        let different_body = [
            fence("js", "one", Some(formatted("formatted"))),
            fence("ts", "TWO", Some(formatted("formatted"))),
        ];
        let result = render(source, &different_body).unwrap();
        assert_eq!(result.text, source);
        assert!(result.alignment.is_some());

        let ambiguous = [
            fence("js", "one", None),
            fence("js", "one", Some(formatted("formatted"))),
        ];
        let result = render(source, &ambiguous).unwrap();
        assert_eq!(result.text, source);
        assert!(result.alignment.is_some());

        let result = render("```js\none\n```\n\n```js\none\n```\n", &ambiguous).unwrap();
        assert_eq!(result.text, "```js\none\n```\n\n```js\nformatted\n```\n");
        assert!(result.alignment.is_none());

        let different_fallback = [
            fence("rs", "unseen", None),
            fence("ts", "two", Some(formatted("formatted"))),
        ];
        let result = render(source, &different_fallback).unwrap();
        assert_eq!(result.text, "```js\none\n```\n\n```ts\nformatted\n```\n");
        assert!(result.alignment.is_none());
    }

    #[test]
    fn preservation_without_guest_documents() {
        let fences = [
            fence("rs", "one", None),
            fence("rs", "two", None),
            fence("rs", "three", None),
        ];
        let result = render("# Heading\n", &fences).unwrap();
        assert_eq!(result.text, "# Heading\n");
        assert!(result.alignment.is_none());
    }

    #[test]
    fn range_fences() {
        let source = "```js\none\n```\n\n```js\none\n```\n\n```ts\ntwo\n```\n";
        let layout = markdown::FormatOptions::default();
        let render_first = |fences: &[Fence]| {
            render_fences(fences, layout.syntax, true, |dispatcher| {
                super::super::format_selection(
                    source,
                    Some((0..1).into()),
                    || markdown::format_with_dispatcher(source, layout, dispatcher),
                    |range| {
                        markdown::format_range_with_dispatcher(source, range, layout, dispatcher)
                    },
                )
            })
            .unwrap()
        };

        let mut fences = [
            fence("js", "one", Some(formatted("ONE"))),
            fence("js", "one", Some(formatted("ONE"))),
            fence("ts", "two", Some(formatted("TWO"))),
        ];
        let result = render_first(&fences);
        assert_eq!(result.text, source.replacen("one", "ONE", 1));
        assert!(result.alignment.is_none());

        fences[1].doc = Some(formatted("different"));
        let result = render_first(&fences);
        assert_eq!(result.text, source);
        assert!(result.alignment.is_some());
    }
}
