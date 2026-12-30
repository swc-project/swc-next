//! Scale sibling counts, chain length, or the number of unclosed interpolation openers.

use std::hint::black_box;

use swc_next_ecma_ast::Lang;
use swc_next_ecma_parser::Options;
use swc_next_formatter::{css, graphql, js, json, markdown, markup, toml, yaml};

const SIZES: [usize; 3] = [32, 128, 512];

// Both harnesses must measure the same operation on the same generated input.
macro_rules! workloads {
    ($register:ident) => {
        $register! {
            css_parse => CSS_PARSE,
            css_format => CSS_FORMAT,
            graphql_parse => GRAPHQL_PARSE,
            graphql_format => GRAPHQL_FORMAT,
            json_parse => JSON_PARSE,
            json_format => JSON_FORMAT,
            markdown_parse => MARKDOWN_PARSE,
            markdown_format => MARKDOWN_FORMAT,
            markdown_range => MARKDOWN_RANGE,
            markup_parse => MARKUP_PARSE,
            markup_format => MARKUP_FORMAT,
            markup_recovery => MARKUP_RECOVERY,
            toml_parse => TOML_PARSE,
            toml_format => TOML_FORMAT,
            yaml_parse => YAML_PARSE,
            yaml_format => YAML_FORMAT,
            js_format => JS_FORMAT,
            ts_format => TS_FORMAT
        }
    };
}
pub(crate) use workloads;

pub struct Case {
    input: fn(usize) -> String,
    pub run: fn(&str),
}

impl Case {
    pub fn inputs(&self) -> impl Iterator<Item = String> {
        SIZES.into_iter().map(self.input)
    }
}

fn consume<T>(value: T) {
    black_box(value);
}

fn css_rules(n: usize) -> String {
    ".card:is(:hover, :focus) > a { color: var(--link, #135); }\n".repeat(n)
}

fn graphql_fields(n: usize) -> String {
    let fields = (0..n)
        .map(|i| format!("item{i:04}: product(id: \"sku{i:04}\") {{ name price }}\n"))
        .collect::<String>();
    format!("query Catalog {{\n{fields}}}\n")
}

fn json_records(n: usize) -> String {
    let rows = vec![r#"{"name":"docs","enabled":true,"tags":["a","b"]}"#; n];
    format!("[{}]", rows.join(",\n"))
}

fn markdown_links(n: usize) -> String {
    let items = "- **Update** [file_name][docs] with `config` before running.\n".repeat(n);
    format!("{items}\n[docs]: /guide\n")
}

fn html_elements(n: usize) -> String {
    let rows = "<li class=\"card\"><a href=\"/docs\">Read more</a></li>\n".repeat(n);
    format!("<ul>\n{rows}</ul>\n")
}

fn toml_packages(n: usize) -> String {
    "[[package]]\nname = \"docs\"\ndeps = [{ name = \"core\", features = [\"a\", \"b\"] }]\n"
        .repeat(n)
}

fn yaml_sequence(n: usize) -> String {
    let steps = "  - name: build\n    run: |\n      cargo test\n      cargo fmt\n".repeat(n);
    format!("steps:\n{steps}")
}

pub const CSS_PARSE: Case = Case {
    input: css_rules,
    run: |source| {
        swc_next_css_parser::parse(
            source,
            Default::default(),
            swc_next_css_parser::events(consume),
        )
    },
};

pub const CSS_FORMAT: Case = Case {
    input: css_rules,
    run: |source| consume(css::format(source, Default::default()).unwrap()),
};

pub const GRAPHQL_PARSE: Case = Case {
    input: graphql_fields,
    run: |source| swc_next_graphql_parser::parse(source, swc_next_graphql_parser::events(consume)),
};

pub const GRAPHQL_FORMAT: Case = Case {
    input: graphql_fields,
    run: |source| consume(graphql::format(source, Default::default()).unwrap()),
};

pub const JSON_PARSE: Case = Case {
    input: json_records,
    run: |source| {
        swc_next_json_parser::parse(
            source,
            swc_next_json_parser::ParseOptions::JSON,
            swc_next_json_parser::events(consume),
        )
    },
};

pub const JSON_FORMAT: Case = Case {
    input: json_records,
    run: |source| {
        consume(json::format(source, json::SourceKind::Json, Default::default()).unwrap())
    },
};

pub const MARKDOWN_PARSE: Case = Case {
    input: markdown_links,
    run: |source| {
        swc_next_markdown_parser::parse(
            source,
            markdown::SyntaxOptions::default().parse_options(),
            swc_next_markdown_parser::events(|event| consume(event)),
        )
    },
};

pub const MARKDOWN_FORMAT: Case = Case {
    input: markdown_links,
    run: |source| consume(markdown::format(source, Default::default()).unwrap()),
};

// With an even number of sections, the midpoint falls inside a heading that needs an edit.
fn format_heading(source: &str) -> swc_next_formatter::FormatEdit {
    let start = source.len() as u32 / 2;
    markdown::format_range(source, start..start + 5, Default::default())
        .unwrap()
        .unwrap()
}

pub const MARKDOWN_RANGE: Case = Case {
    input: |n| {
        let source = "##  Read  the  guide\n\n[Details][docs] on **updates**.\n\n".repeat(n)
            + "[docs]: /guide\n";
        debug_assert_eq!(format_heading(&source).replacement, "## Read the guide");
        source
    },
    run: |source| consume(format_heading(source)),
};

pub const MARKUP_PARSE: Case = Case {
    input: html_elements,
    run: |source| {
        swc_next_markup_parser::parse(
            source,
            Default::default(),
            swc_next_markup_parser::events(consume),
        )
    },
};

pub const MARKUP_FORMAT: Case = Case {
    input: html_elements,
    run: |source| consume(markup::format(source, Default::default()).unwrap()),
};

// A top-level <div> in a Vue file would be an opaque custom block.
pub const MARKUP_RECOVERY: Case = Case {
    input: |n| {
        // The slash in </div> can start a regex. A newline would stop the
        // scan before it reaches the next element.
        let elements = "<div>{{ user.name</div>".repeat(n);
        let source = format!("<template>{elements}</template>");
        #[cfg(debug_assertions)]
        {
            use swc_next_markup_parser::{ErrorKind, EventKind, ParseOptions, events, parse};
            let mut errors = 0;
            parse(
                &source,
                ParseOptions::VUE,
                events(|event| {
                    if event.kind == EventKind::Error(ErrorKind::UnterminatedExpression) {
                        errors += 1;
                    }
                }),
            );
            assert_eq!(errors, n);
        }
        source
    },
    run: |source| {
        swc_next_markup_parser::parse(
            source,
            swc_next_markup_parser::ParseOptions::VUE,
            swc_next_markup_parser::events(consume),
        )
    },
};

pub const TOML_PARSE: Case = Case {
    input: toml_packages,
    run: |source| {
        swc_next_toml_parser::parse(
            source,
            Default::default(),
            swc_next_toml_parser::events(consume),
        )
    },
};

pub const TOML_FORMAT: Case = Case {
    input: toml_packages,
    run: |source| consume(toml::format(source, Default::default()).unwrap()),
};

pub const YAML_PARSE: Case = Case {
    input: yaml_sequence,
    run: |source| swc_next_yaml_parser::parse(source, swc_next_yaml_parser::events(consume)),
};

pub const YAML_FORMAT: Case = Case {
    input: yaml_sequence,
    run: |source| consume(yaml::format(source, Default::default()).unwrap()),
};

pub const JS_FORMAT: Case = Case {
    input: |n| {
        format!(
            "const result = items{};\n",
            ".map(item => item.value)".repeat(n)
        )
    },
    run: |source| consume(js::format(source, Default::default(), Default::default()).unwrap()),
};

pub const TS_FORMAT: Case = Case {
    input: |n| {
        let fields = (0..n)
            .map(|i| format!("field{i:04}: ReadonlyArray<Record<string, number>>;\n"))
            .collect::<String>();
        format!("interface Options {{\n{fields}}}\n")
    },
    run: |source| {
        consume(
            js::format(
                source,
                Options {
                    lang: Lang::Ts,
                    ..Default::default()
                },
                Default::default(),
            )
            .unwrap(),
        )
    },
};
