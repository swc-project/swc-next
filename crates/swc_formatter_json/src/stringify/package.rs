//! Sort whole members by decoded names. Replay the original tokens even
//! when two different spellings denote the same JavaScript property.

mod scripts;

use swc_next_json_parser::{
    Error, Event,
    EventKind::{self, *},
    ParseOptions, parse, span_text,
};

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
    units.extend(rest.encode_utf16());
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
    Scripts { sequential: bool },
    Exports,
}

struct Member<'a> {
    tokens: &'a [Token],
    name: std::ops::Range<usize>,
    rank: usize,
    order: Order,
}

impl Member<'_> {
    fn name<'a>(&self, keys: &'a [u16]) -> &'a [u16] {
        &keys[self.name.clone()]
    }
}

fn members(tokens: &[Token]) -> impl Iterator<Item = &[Token]> {
    let mut body = if tokens[0].event.kind == ObjectStart {
        &tokens[1..tokens.len() - 1]
    } else {
        &[]
    };
    std::iter::from_fn(move || {
        let value = body.get(2)?;
        let (member, rest) = body.split_at(2 + value.len as usize);
        body = rest.get(1..).unwrap_or_default();
        Some(member)
    })
}

fn manifest(fields: &mut [Member], keys: &[u16], source: &str) {
    let sequential = scripts::has_sequential(fields, keys, source);
    for field in fields.iter_mut() {
        let name = field.name(keys);
        let Some(rank) = FIELDS.iter().position(|key| is_name(name, key)) else {
            field.rank = FIELDS.len() + usize::from(name.starts_with(&[u16::from(b'_')]));
            continue;
        };
        field.rank = rank;
        field.order = match FIELDS[rank] {
            "dependencies" | "devDependencies" | "peerDependencies" | "optionalDependencies" => {
                Order::Dependencies
            }
            "scripts" | "betterScripts" => Order::Scripts { sequential },
            "exports" => Order::Exports,
            _ => Order::Preserve,
        };
    }
    fields.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| a.name(keys).cmp(b.name(keys)))
    });
}

// Share a single UTF-16 buffer across all sorted objects. Once their order
// is known only the original token slices are needed for printing.
fn ordered<'a>(
    source: &str,
    tokens: &'a [Token],
    order: Order,
    keys: &mut Vec<u16>,
) -> Vec<(&'a [Token], Order)> {
    keys.clear();
    let mut fields: Vec<_> = members(tokens)
        .map(|tokens| {
            let start = keys.len();
            decode(span_text(source, tokens[0].event.span), keys);
            Member {
                name: start..keys.len(),
                tokens,
                rank: 0,
                order: Order::Preserve,
            }
        })
        .collect();
    match order {
        Order::Manifest => manifest(&mut fields, keys, source),
        Order::Dependencies => fields.sort_by_key(|field| field.name(keys)),
        Order::Scripts { sequential } => scripts::sort(&mut fields, keys, sequential),
        Order::Exports => {
            for field in &mut fields {
                field.order = Order::Exports;
            }
            // Preserve the priority of subpaths and of non-default conditions.
            fields.sort_by_key(|field| {
                let name = field.name(keys);
                if name.starts_with(&[u16::from(b'.')]) {
                    0
                } else if is_name(name, "default") {
                    2
                } else {
                    1
                }
            });
        }
        Order::Preserve => unreachable!(),
    }
    fields
        .into_iter()
        .map(|field| (field.tokens, field.order))
        .collect()
}

fn tokenize(source: &str) -> Result<Vec<Token>, Error> {
    let mut tokens = Vec::new();
    let mut open = Vec::new();
    parse(source, ParseOptions::JSON, |event| {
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
    })?;
    Ok(tokens)
}

pub(super) fn sorted<'a>(
    source: &'a str,
    mut emit: impl FnMut(EventKind, &'a str),
) -> Result<(), Error> {
    let tokens = tokenize(source)?;
    let mut keys = Vec::new();

    // Use an explicit stack, as the parser accepts arbitrary nesting.
    let mut stack = Vec::new();
    let mut value = tokens.as_slice();
    let mut order = Order::Manifest;
    loop {
        if value[0].event.kind == ObjectStart && !matches!(order, Order::Preserve) {
            emit(ObjectStart, "{");
            let fields = ordered(source, value, order, &mut keys);
            stack.push(fields.into_iter().enumerate());
        } else {
            for token in value {
                emit(token.event.kind, span_text(source, token.event.span));
            }
        }
        loop {
            let Some(fields) = stack.last_mut() else {
                return Ok(());
            };
            if let Some((index, (field, child))) = fields.next() {
                if index != 0 {
                    emit(Comma, ",");
                }
                emit(Key, span_text(source, field[0].event.span));
                emit(Colon, ":");
                value = &field[2..];
                order = child;
                break;
            }
            stack.pop();
            emit(ObjectEnd, "}");
        }
    }
}
