//! Sort whole members by decoded names. Replay the original tokens even
//! when two different spellings denote the same JavaScript property.

use swc_next_json_parser::{Error, Event, EventKind::*, ParseOptions, Sink, events, span_text};

use super::{Layout, Part};
use crate::parse_tokens;

// Default field order from https://github.com/keithamus/sort-package-json.
// Unknown keys follow in UTF-16 order, with private keys last.
const FIELDS: &[&str] = &[
    "$schema",
    "name",
    "displayName",
    "version",
    "stableVersion",
    "private",
    "description",
    "categories",
    "keywords",
    "homepage",
    "bugs",
    "repository",
    "funding",
    "license",
    "qna",
    "author",
    "maintainers",
    "contributors",
    "publisher",
    "sideEffects",
    "type",
    "imports",
    "exports",
    "main",
    "svelte",
    "umd:main",
    "jsdelivr",
    "unpkg",
    "module",
    "source",
    "jsnext:main",
    "browser",
    "react-native",
    "types",
    "typesVersions",
    "typings",
    "style",
    "example",
    "examplestyle",
    "assets",
    "bin",
    "man",
    "directories",
    "files",
    "workspaces",
    "binary",
    "scripts",
    "betterScripts",
    "allowScripts",
    "wireit",
    "l10n",
    "contributes",
    "activationEvents",
    "husky",
    "simple-git-hooks",
    "pre-commit",
    "commitlint",
    "lint-staged",
    "nano-staged",
    "config",
    "nodemonConfig",
    "browserify",
    "babel",
    "browserslist",
    "xo",
    "prettier",
    "eslintConfig",
    "eslintIgnore",
    "npmpkgjsonlint",
    "npmPackageJsonLintConfig",
    "npmpackagejsonlint",
    "release",
    "remarkConfig",
    "stylelint",
    "ava",
    "jest",
    "jest-junit",
    "jest-stare",
    "mocha",
    "nyc",
    "c8",
    "tap",
    "oclif",
    "resolutions",
    "overrides",
    "dependencies",
    "devDependencies",
    "dependenciesMeta",
    "peerDependencies",
    "peerDependenciesMeta",
    "optionalDependencies",
    "bundledDependencies",
    "bundleDependencies",
    "extensionPack",
    "extensionDependencies",
    "flat",
    "packageManager",
    "engines",
    "engineStrict",
    "devEngines",
    "volta",
    "languageName",
    "os",
    "cpu",
    "preferGlobal",
    "publishConfig",
    "icon",
    "badges",
    "galleryBanner",
    "preview",
    "markdown",
    "pnpm",
];

// JSON permits unpaired surrogates. Keep the code units themselves so neither
// replacement characters nor the spelling of an escape affect comparisons.
fn decode(quoted: &str, units: &mut Vec<u16>) {
    let mut rest = &quoted[1..quoted.len() - 1];
    units.reserve(rest.len());
    while let Some((prefix, escaped)) = rest.split_once('\\') {
        units.extend(prefix.encode_utf16());
        let (escape, suffix) = escaped.split_at(1);
        rest = suffix;
        units.push(match escape {
            "u" => {
                let (hex, suffix) = rest.split_at(4);
                rest = suffix;
                u16::from_str_radix(hex, 16).unwrap()
            }
            "b" => 8,
            "f" => 12,
            "n" => 10,
            "r" => 13,
            "t" => 9,
            _ => u16::from(escape.as_bytes()[0]),
        });
    }
    // Most package keys consist entirely of this unescaped ASCII suffix.
    if rest.is_ascii() {
        units.extend(rest.bytes().map(u16::from));
    } else {
        units.extend(rest.encode_utf16());
    }
}

fn is_name(key: &[u16], ascii: &str) -> bool {
    key.len() == ascii.len() && key.iter().copied().eq(ascii.bytes().map(u16::from))
}

// Record each container's token count once. Walking nested export conditions
// can then skip entire values without rescanning their children.
struct Token {
    event: Event,
    len: u32,
}

#[derive(Clone, Copy)]
enum Order {
    Preserve,
    Manifest,
    Dependencies,
    Exports,
}

struct Member<'a> {
    tokens: &'a [Token],
    // Decoded keys together have at most one UTF-16 unit per source byte.
    name: std::range::Range<u32>,
    rank: u16,
    order: Order,
}

impl Member<'_> {
    fn name<'a>(&self, keys: &'a [u16]) -> &'a [u16] {
        &keys[self.name.start as usize..self.name.end as usize]
    }
}

fn members(tokens: &[Token]) -> impl Iterator<Item = &[Token]> {
    let mut body = &tokens[1..tokens.len() - 1];
    std::iter::from_fn(move || {
        let value = body.get(2)?;
        let (member, rest) = body.split_at(2 + value.len as usize);
        body = rest.get(1..).unwrap_or_default();
        Some(member)
    })
}

fn rank_manifest(fields: &mut [Member], keys: &[u16]) {
    const { assert!(FIELDS.len() < u16::MAX as usize) };
    for field in fields.iter_mut() {
        let name = field.name(keys);
        let Some(rank) = FIELDS.iter().position(|key| is_name(name, key)) else {
            field.rank = FIELDS.len() as u16 + u16::from(name.starts_with(&[u16::from(b'_')]));
            continue;
        };
        field.rank = rank as u16;
        field.order = match FIELDS[rank] {
            "dependencies" | "devDependencies" | "peerDependencies" | "optionalDependencies" => {
                Order::Dependencies
            }
            "exports" => Order::Exports,
            _ => Order::Preserve,
        };
    }
}

fn sort_members(order: Order, fields: &mut [Member], keys: &[u16]) {
    match order {
        Order::Manifest => rank_manifest(fields, keys),
        Order::Dependencies => return fields.sort_by_key(|field| field.name(keys)),
        Order::Exports => {
            for field in fields.iter_mut() {
                let name = field.name(keys);
                field.rank = if name.starts_with(&[u16::from(b'.')]) {
                    0
                } else if is_name(name, "default") {
                    2
                } else {
                    1
                };
                field.order = Order::Exports;
            }
        }
        Order::Preserve => unreachable!(),
    }
    // Equal-ranked export conditions and subpaths retain their original priority.
    fields.sort_by(|a, b| {
        let rank = a.rank.cmp(&b.rank);
        if rank.is_eq() && matches!(order, Order::Manifest) {
            a.name(keys).cmp(b.name(keys))
        } else {
            rank
        }
    });
}

// Siblings share one buffer. The active object occupies its tail.
struct Frame {
    start: usize,
    next: usize,
}

// The decoded names are only needed while sorting a single object. Each
// parent keeps its ordered members while we visit the current child.
fn push_members<'a>(
    source: &str,
    tokens: &'a [Token],
    order: Order,
    keys: &mut Vec<u16>,
    fields: &mut Vec<Member<'a>>,
) -> Frame {
    keys.clear();
    let first = fields.len();
    fields.extend(members(tokens).map(|tokens| {
        let start = keys.len() as u32;
        decode(span_text(source, tokens[0].event.span), keys);
        Member {
            name: (start..keys.len() as u32).into(),
            tokens,
            rank: 0,
            order: Order::Preserve,
        }
    }));
    sort_members(order, &mut fields[first..], keys);
    Frame {
        start: first,
        next: first,
    }
}

fn tokenize(source: &str) -> Result<Vec<Token>, Error> {
    // Estimate one token per twelve bytes in a manifest. Limit the initial
    // allocation when a few long strings dominate the input.
    let mut tokens = Vec::with_capacity((source.len() / 12).min(4096));
    let mut open = Vec::new();
    parse_tokens(
        source,
        ParseOptions::JSON,
        events(|event| {
            let index = tokens.len();
            tokens.push(Token { event, len: 1 });
            match event.kind {
                ObjectStart | ArrayStart => open.push(index),
                ObjectEnd | ArrayEnd => {
                    let start = open.pop().unwrap();
                    tokens[start].len = (index + 1 - start) as u32;
                }
                _ => {}
            }
        }),
    )?;
    Ok(tokens)
}

pub(super) fn sorted<'a>(layout: &mut Layout<'a, impl FnMut(Part<'a>)>) -> Result<(), Error> {
    let source = layout.source;
    let tokens = tokenize(source)?;
    let mut keys = Vec::new();
    let mut fields = Vec::new();

    // Use an explicit stack, as the parser accepts arbitrary nesting.
    let mut stack = Vec::new();
    let mut value = tokens.as_slice();
    let mut order = Order::Manifest;
    loop {
        if value[0].event.kind == ObjectStart && !matches!(order, Order::Preserve) {
            layout.open("{");
            stack.push(push_members(source, value, order, &mut keys, &mut fields));
        } else {
            for token in value {
                layout.event(token.event);
            }
        }
        loop {
            let Some(frame) = stack.last_mut() else {
                return Ok(());
            };
            if let Some(field) = fields.get(frame.next) {
                if frame.next != frame.start {
                    layout.comma();
                }
                layout.text(span_text(source, field.tokens[0].event.span));
                layout.colon();
                frame.next += 1;
                value = &field.tokens[2..];
                order = field.order;
                break;
            }
            fields.truncate(frame.start);
            stack.pop();
            layout.close("}");
        }
    }
}
