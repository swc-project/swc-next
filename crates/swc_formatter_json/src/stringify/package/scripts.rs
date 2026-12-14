//! Script groups follow sort-package-json, including npm lifecycle hooks.

use std::collections::HashMap;

use swc_next_json_parser::{EventKind, span_text};

use super::{Member, decode, is_name, members};

pub(super) fn has_sequential(fields: &[Member], keys: &[u16], source: &str) -> bool {
    let scripts = fields.iter().filter(|field| {
        let name = field.name(keys);
        is_name(name, "scripts") || is_name(name, "betterScripts")
    });
    let installed = fields
        .iter()
        .filter(|field| is_name(field.name(keys), "devDependencies"))
        .flat_map(|field| members(&field.tokens[2..]))
        .any(|entry| {
            let quoted = span_text(source, entry[0].event.span);
            if !quoted.contains('\\') {
                return matches!(quoted, r#""npm-run-all""# | r#""npm-run-all2""#);
            }
            let mut name = Vec::new();
            decode(quoted, &mut name);
            is_name(&name, "npm-run-all") || is_name(&name, "npm-run-all2")
        });
    installed
        && scripts
            .flat_map(|field| members(&field.tokens[2..]))
            .any(|entry| {
                let command = entry[2].event;
                command.kind == EventKind::String && sequential(span_text(source, command.span))
            })
}

// With a wildcard, run-s and the sequential flags of npm-run-all expand
// scripts in declaration order. A parallel run does not need this exception.
fn sequential(quoted: &str) -> bool {
    let mut units = Vec::new();
    let text;
    let command = if quoted.contains('\\') {
        decode(quoted, &mut units);
        text = String::from_utf16_lossy(&units);
        text.as_str()
    } else {
        &quoted[1..quoted.len() - 1]
    };
    command.contains('*')
        && command
            .split(['\n', '\r', '\u{2028}', '\u{2029}'])
            .any(sequential_line)
}

fn sequential_line(line: &str) -> bool {
    let boundary = |c: char| c.is_whitespace() || "&;<>|".contains(c);
    let end = |s: &str| s.chars().next().is_none_or(|c| c == ')' || boundary(c));
    let mut start = true;
    let mut all = false;
    for (index, ch) in line.char_indices() {
        let rest = &line[index..];
        if start {
            if rest.strip_prefix("run-s").is_some_and(end) {
                return true;
            }
            all |= rest.starts_with("npm-run-all ") || rest.starts_with("npm-run-all2 ");
        }
        if all
            && ch == '-'
            && ["--sequential", "--serial", "-s"]
                .iter()
                .any(|flag| rest.strip_prefix(flag).is_some_and(end))
        {
            return true;
        }
        start = ch == '(' || boundary(ch);
    }
    false
}

const LIFECYCLES: &[&str] = &[
    "install",
    "pack",
    "prepare",
    "publish",
    "restart",
    "shrinkwrap",
    "start",
    "stop",
    "test",
    "uninstall",
    "version",
];

fn group<'a>(name: &'a [u16], names: &HashMap<&[u16], Option<usize>>) -> (&'a [u16], usize) {
    for (prefix, phase) in [("pre", 0), ("post", 2)] {
        if let Some((head, tail)) = name.split_at_checked(prefix.len())
            && is_name(head, prefix)
            && (names.contains_key(tail) || LIFECYCLES.iter().any(|hook| is_name(tail, hook)))
        {
            return (tail, phase);
        }
    }
    (name, 1)
}

// A colon introduces a subgroup only after a nonempty name. For example,
// build:js precedes build-all, and the second part of build::js is ":js".
fn segments(name: &[u16]) -> impl Iterator<Item = &[u16]> {
    let mut rest = Some(name);
    std::iter::from_fn(move || {
        let name = rest.take()?;
        if let Some(index) = name.iter().position(|&c| c == u16::from(b':'))
            && index > 0
        {
            rest = Some(&name[index + 1..]);
            return Some(&name[..index]);
        }
        Some(name)
    })
}

// A hook can have hooks of its own. In that case the first group that
// contains a script places it. Equal names always get the same rank.
fn rank(fields: &mut [Member], keys: &[u16], sequential: bool) -> bool {
    let mut names: HashMap<_, _> = fields
        .iter()
        .map(|field| (field.name(keys), None))
        .collect();
    let mut groups: Vec<_> = fields
        .iter()
        .map(|field| group(field.name(keys), &names).0)
        .collect();
    if !sequential {
        groups.sort_by(|a, b| segments(a).cmp(segments(b)));
    }
    for (index, base) in groups.into_iter().enumerate() {
        names.entry(base).or_default().get_or_insert(index);
    }
    let mut overlap = false;
    for field in fields {
        let name = field.name(keys);
        let (base, phase) = group(name, &names);
        let parent = names[base].unwrap();
        if let Some(own) = names[name]
            && own < parent
        {
            overlap = true;
            field.rank = own * 3 + 1;
        } else {
            field.rank = parent * 3 + phase;
        }
    }
    overlap
}

pub(super) fn sort(fields: &mut [Member], keys: &[u16], sequential: bool) {
    if fields.len() < 2 {
        return;
    }
    let overlap = rank(fields, keys, sequential);
    fields.sort_by_key(|field| field.rank);

    // A sequential wildcard must not acquire a new execution order on
    // every format. Keep declaration order if overlapping groups disagree.
    if sequential && overlap {
        rank(fields, keys, true);
        if !fields.is_sorted_by_key(|field| field.rank) {
            fields.sort_by_key(|field| field.tokens[0].event.span.start);
        }
    }
}
