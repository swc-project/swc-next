//! The Markdown suite covers files and inline examples from both upstream fixture directories,
//! `markdown` and `mdx`.
//! Each Jest snapshot carries the options, input and expected output for a single case.

use std::{collections::BTreeMap, env, fmt::Write, fs};

use serde_json::Value;
use swc_next_formatter::markdown::{self, Dialect, FormatOptions, ProseWrap, SyntaxOptions};

mod prettier;

use super::{
    KNOWN_DIVERGENCES, OptionSet, PRETTIER_COMPATIBILITY_VERSION, PRETTIER_FIXTURE_REVISION,
    SNAPSHOT_DIR_NAME, SNAPSHOT_FILE_NAME,
    options::{format_options, unsupported_option_names},
    print_text_diff,
    range::{FixtureRange, format_selection, strip_snapshot_gutter},
    replay::{Migration, Replay, Replays},
    snapshot::{Snapshot, snapshot_dirs, snapshot_key},
};
use crate::util::crate_root;
use prettier::Collector;

impl Snapshot<'_> {
    fn markdown_options(&self, source: &str) -> Result<FormatOptions, String> {
        let mut options = self.options.clone();
        let prose_wrap = match options.remove("proseWrap") {
            None => ProseWrap::Preserve,
            Some(value) if value == "preserve" => ProseWrap::Preserve,
            Some(value) if value == "always" => ProseWrap::Always,
            Some(value) if value == "never" => ProseWrap::Never,
            Some(value) => return Err(format!("unsupported Prettier option proseWrap={value}")),
        };
        let embed = match options.remove("embeddedLanguageFormatting") {
            None => true,
            Some(value) if value == "auto" => true,
            Some(value) if value == "off" => false,
            Some(value) => {
                return Err(format!(
                    "unsupported Prettier option embeddedLanguageFormatting={value}"
                ));
            }
        };
        let layout = format_options(&options, source).map_err(|error| {
            let reasons = unsupported_option_names(&options);
            if reasons.is_empty() {
                error
            } else {
                reasons.join(", ")
            }
        })?;
        let syntax = SyntaxOptions {
            dialect: if self.parser == "mdx" {
                Dialect::Mdx
            } else {
                Dialect::Markdown
            },
            prose_wrap,
            single_quote: options
                .get("singleQuote")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            ..Default::default()
        };
        let mut document = FormatOptions {
            layout: layout.js.into(),
            syntax,
            ..Default::default()
        };
        document.embedded.enabled = embed;
        Ok(document)
    }
}

#[derive(Default)]
struct Counts {
    tested: usize,
    passed: usize,
    matched: usize,
    unstable: usize,
    idempotence_checks: usize,
    unsupported: usize,
    misaligned: usize,
}

/// Compare Markdown with Prettier guests and MDX with native JS and JSX guests.
pub fn run_markdown_conformance() -> Result<Option<String>, String> {
    let markdown = snapshot_dirs("markdown")?;
    let mdx = snapshot_dirs("mdx")?;
    let dirs = markdown
        .into_iter()
        .map(|dir| ("markdown", dir))
        .chain(mdx.into_iter().map(|dir| ("mdx", dir)));
    let mut collector = Collector::start(&crate_root())?;
    let filter = env::var("PRETTIER_FILTER").ok().filter(|s| !s.is_empty());
    let mut total = Counts::default();
    let mut migration = Migration::default();
    let mut rows = String::new();
    let mut failures = String::new();
    let mut mismatches = Vec::new();
    let mut unsupported = Vec::new();
    let mut alignment_failures = String::new();
    for (language, (group, dir)) in dirs {
        let path = dir.join(SNAPSHOT_DIR_NAME).join(SNAPSHOT_FILE_NAME);
        let contents = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut counts = Counts::default();
        for entry in contents.split("\nexports[`").skip(1) {
            let entry = strip_snapshot_gutter(entry);
            let mut case = Snapshot::read(&entry)
                .ok_or_else(|| format!("invalid snapshot in {}", path.display()))?;
            let id = format!("{language}/{group}/{}", case.name);
            if filter.as_ref().is_some_and(|filter| !id.contains(filter)) {
                continue;
            }
            let (source, filepath) = case.source(
                &dir,
                if language == "mdx" {
                    "snippet.mdx"
                } else {
                    "snippet.md"
                },
            )?;
            let request = FixtureRange::take(&mut case.options).and_then(|requested| {
                Ok((
                    case.markdown_options(&source)?,
                    requested.byte_range(&source)?,
                ))
            });
            let (layout, range) = match request {
                Ok(options) => options,
                Err(reason) => {
                    unsupported.push(format!("- {id}: {reason}"));
                    counts.unsupported += 1;
                    continue;
                }
            };
            let Some(expected) = case.expected(&id) else {
                unsupported.push(format!("- {id}: unstable Prettier output"));
                counts.unsupported += 1;
                continue;
            };
            let actual = collector
                .format(
                    &source,
                    &case.options,
                    &filepath,
                    layout.syntax,
                    range.is_some(),
                    |dispatcher| {
                        format_selection(
                            &source,
                            range,
                            || markdown::format_with_dispatcher(&source, layout, dispatcher),
                            |range| {
                                markdown::format_range_with_dispatcher(
                                    &source, range, layout, dispatcher,
                                )
                            },
                        )
                    },
                )
                .map_err(|e| format!("{id}: {e}"))?;
            let ast = layout.syntax.parse(&source);
            let from_ast = collector
                .format(
                    &source,
                    &case.options,
                    &filepath,
                    layout.syntax,
                    range.is_some(),
                    |dispatcher| {
                        format_selection(
                            &source,
                            range,
                            || markdown::format_ast_with_dispatcher(&ast, layout, dispatcher),
                            |range| {
                                markdown::format_ast_range_with_dispatcher(
                                    &ast, range, layout, dispatcher,
                                )
                            },
                        )
                    },
                )
                .map_err(|e| format!("{id}, AST: {e}"))?;
            if actual.text != from_ast.text || actual.alignment != from_ast.alignment {
                return Err(format!("{id}: source and AST entry points differ"));
            }
            let mut replay = None;
            let replays = if range.is_none() {
                Replays::check(Some(&actual.text), Some(&expected), |input| {
                    let output = collector
                        .format(
                            input,
                            &case.options,
                            &filepath,
                            layout.syntax,
                            false,
                            |dispatcher| {
                                markdown::format_with_dispatcher(input, layout, dispatcher)
                            },
                        )
                        .map_err(|e| format!("{id}, replay: {e}"))?;
                    let outcome = Replay::compare(input, &output.text);
                    if input == actual.text {
                        replay = Some(output);
                    } else if let Some(difference) = output.alignment {
                        return Err(format!("{id}, Prettier output: {difference}"));
                    }
                    Ok(outcome)
                })?
            } else {
                Replays::default()
            };
            counts.tested += 1;
            let replay_alignment = replay.as_ref().and_then(|result| result.alignment.as_ref());
            if actual.alignment.is_some() || replay_alignment.is_some() {
                counts.misaligned += 1;
                for (pass, difference) in [
                    ("first pass", actual.alignment.as_ref()),
                    ("second pass", replay_alignment),
                ] {
                    if let Some(difference) = difference {
                        let line = format!("- {id} ({pass}): {difference}");
                        writeln!(alignment_failures, "{line}").unwrap();
                        if filter.is_some() {
                            println!("{line}");
                        }
                    }
                }
                continue;
            }
            let actual = actual.text;
            migration.record(&replays);
            let unstable = replays.idempotent() == Some(false);
            counts.idempotence_checks += usize::from(replay.is_some());
            counts.passed += usize::from(actual == expected && !unstable);
            counts.matched += usize::from(actual == expected);
            counts.unstable += usize::from(unstable);
            if actual != expected || unstable {
                let (path, options) = snapshot_key(&id);
                let reason = if !unstable {
                    KNOWN_DIVERGENCES.reason_for_fixture(path, options, &actual)
                } else {
                    None
                };
                if reason.is_none() {
                    let replay_note = if unstable {
                        " (second pass differs)"
                    } else {
                        ""
                    };
                    writeln!(failures, "- {id}{replay_note}").unwrap();
                }
                if filter.is_some() {
                    println!("{id}");
                    if let Some(prettier) = replays.prettier {
                        println!("Prettier output: {prettier:?}");
                    }
                    if let Some(reason) = reason {
                        println!("Known divergence: {reason}");
                    }
                    print_text_diff(&expected, &actual);
                    if let Some(replay) = replay.filter(|_| unstable) {
                        println!("--- Second pass\n{}", replay.text);
                    }
                }
                if actual != expected {
                    mismatches.push((id, reason));
                }
            }
        }
        total.tested += counts.tested;
        total.passed += counts.passed;
        total.matched += counts.matched;
        total.unstable += counts.unstable;
        total.idempotence_checks += counts.idempotence_checks;
        total.unsupported += counts.unsupported;
        total.misaligned += counts.misaligned;
        if language == "mdx" {
            rows.push_str("mdx/");
        }
        write!(
            rows,
            "{group}: {}/{} matched, {} not idempotent, {} unsupported",
            counts.matched,
            counts.tested - counts.misaligned,
            counts.unstable,
            counts.unsupported
        )
        .unwrap();
        if counts.misaligned != 0 {
            write!(rows, ", {} fence alignment differences", counts.misaligned).unwrap();
        }
        rows.push('\n');
    }
    collector.finish()?;
    if filter.is_some() {
        return Ok(None);
    }
    let stale = KNOWN_DIVERGENCES.stale_fixtures(
        &["markdown", "mdx"],
        mismatches.iter().map(|(id, _)| snapshot_key(id)),
    );
    if !stale.is_empty() {
        return Err(stale.join("\n"));
    }
    let mut divergences = BTreeMap::<_, Vec<_>>::new();
    for (id, reason) in &mismatches {
        if let Some(reason) = reason {
            divergences.entry(*reason).or_default().push(id);
        }
    }
    let known = divergences.values().map(Vec::len).sum::<usize>();
    let Counts {
        tested,
        passed,
        matched,
        unstable,
        idempotence_checks,
        unsupported: skipped,
        misaligned,
    } = total;
    if tested == 0 {
        return Err("no supported Markdown comparisons".into());
    }
    let mut report = format!(
        "formatter * prettier {PRETTIER_COMPATIBILITY_VERSION} * markdown\n========================================\nFixture revision: {PRETTIER_FIXTURE_REVISION}\nScope: physical Markdown and MDX files and snapshot snippets\n"
    );
    let compared = tested - misaligned;
    let rate = 100.0 * passed as f64 / tested as f64;
    writeln!(
        report,
        "Embedded languages: native for MDX and nested Markdown, Prettier plugins for other languages"
    )
    .unwrap();
    writeln!(report, "Passed: {passed}/{tested} ({rate:.2}%)").unwrap();
    writeln!(report, "Snapshot matched: {matched}/{compared}").unwrap();
    writeln!(report, "Source and AST output parity: {tested}/{tested}").unwrap();
    writeln!(report, "Mismatched: {}/{compared}", compared - matched).unwrap();
    writeln!(report, "Known mismatches: {known}/{compared}").unwrap();
    writeln!(
        report,
        "Unclassified mismatches: {}/{compared}",
        mismatches.len() - known
    )
    .unwrap();
    writeln!(report, "Not idempotent: {unstable}/{idempotence_checks}").unwrap();
    migration.write_report(&mut report);
    writeln!(
        report,
        "Cases compared after fence alignment: {compared}/{tested}"
    )
    .unwrap();
    writeln!(report, "Fence alignment differences: {misaligned}/{tested}").unwrap();
    write!(report, "Unsupported cases: {skipped}\n\n# Suites\n\n{rows}").unwrap();
    if !divergences.is_empty() {
        report.push_str("\n# Known divergences\n");
        for (reason, ids) in divergences {
            writeln!(report, "\n## {reason}\n").unwrap();
            for id in ids {
                writeln!(report, "- {id}").unwrap();
            }
        }
    }
    if !failures.is_empty() {
        write!(report, "\n# Failed\n\n{failures}").unwrap();
    }
    if !alignment_failures.is_empty() {
        write!(
            report,
            "\n# Fence alignment differences\n\n{alignment_failures}"
        )
        .unwrap();
    }
    if !unsupported.is_empty() {
        writeln!(
            report,
            "\n# Unsupported cases\n\n{}",
            unsupported.join("\n")
        )
        .unwrap();
    }
    Ok(Some(report))
}
