use std::{collections::BTreeSet, fmt::Write as _};

use sha2::{Digest, Sha256};

use super::{CaseResult, CaseStatus, ConformanceConfig};

pub(super) struct Divergences(&'static [Divergence]);

struct Divergence {
    reason: &'static str,
    fixtures: &'static [Fixture],
}

struct Fixture {
    path: &'static str,
    options: &'static [&'static str],
    output: Option<ExpectedOutput>,
}

enum ExpectedOutput {
    Text(&'static str),
    Sha256(&'static str),
}

impl ExpectedOutput {
    fn matches(&self, actual: &str) -> bool {
        match *self {
            Self::Text(text) => actual == text,
            Self::Sha256(hash) => {
                let digest = Sha256::digest(actual);
                let mut hex = String::with_capacity(digest.len() * 2);
                for byte in digest {
                    write!(hex, "{byte:02x}").unwrap();
                }
                hex == hash
            }
        }
    }
}

const DEFAULT: &[&str] = &[""];
const BOTH_SEMI_OPTIONS: &[&str] = &["", "semi: false"];

const NO_SEMI: &[&str] = &["semi: false"];
const BOTH_ARROW_PARENS: &[&str] = &["arrowParens: \"always\"", "arrowParens: \"avoid\""];
const SCSS_TRAILING_COMMA: &[&str] = &[r#"{"trailingComma":"es5"}"#, r#"{"trailingComma":"none"}"#];
const ES5_TRAILING_COMMA: &[&str] = &["trailingComma: \"es5\""];

const fn fixture(path: &'static str, options: &'static [&'static str]) -> Fixture {
    Fixture {
        path,
        options,
        output: None,
    }
}

const fn markdown_fixture(path: &'static str, output: &'static str) -> Fixture {
    Fixture {
        path,
        options: &[r#"{"proseWrap":"always"}"#],
        output: Some(ExpectedOutput::Text(output)),
    }
}

// Pin the whole formatted document without duplicating the upstream corpus.
const fn stylesheet_fixture(
    path: &'static str,
    options: &'static [&'static str],
    sha256: &'static str,
) -> Fixture {
    Fixture {
        path,
        options,
        output: Some(ExpectedOutput::Sha256(sha256)),
    }
}

const fn markup_fixture(path: &'static str, output: ExpectedOutput) -> Fixture {
    Fixture {
        path,
        options: DEFAULT,
        output: Some(output),
    }
}

// List only snapshot mismatches with a verified reason. Use normalized options for
// JS/TS and the Jest option suffix for snapshots. Empty means default options.
pub(super) const KNOWN_DIVERGENCES: Divergences = Divergences(&[
    Divergence {
        reason: "Keep incomplete HTML intact at EOF without inventing missing end tags",
        fixtures: &[
            markup_fixture(
                "html/basics/broken-html.html",
                ExpectedOutput::Sha256(
                    "dee110c5a07fe6508cd904fd253fea775d0523e94a79dbccfd6e64ab7c8f1fb4",
                ),
            ),
            markup_fixture(
                "html/prettier_ignore/unclosed2.html",
                ExpectedOutput::Text("<!-- prettier-ignore -->\n<p>\n# Hello world!\n<div>\n"),
            ),
        ],
    },
    Divergence {
        reason: "Honor text/less on style elements and apply the same Less rules as lang=less",
        fixtures: &[markup_fixture(
            "html/css/less.html",
            ExpectedOutput::Sha256(
                "6210c35e44003d0d5d54cb70e5ad87d77e25cea661509490dc5a68e6f79ed437",
            ),
        )],
    },
    Divergence {
        reason: "Keep unselected Vue component sections unchanged during range formatting",
        fixtures: &[markup_fixture(
            "vue/range/example.vue",
            ExpectedOutput::Text(
                "<template>\n  <p>Templates are formatted as well...\n    </p>\n</template>\n\n<script>\nlet Prettier = (format) => {\n  your.js(\"though\");\n};\n</script>\n\n<style>\n.and { css: too !important }\n</style>\n",
            ),
        )],
    },
    Divergence {
        reason: "Preserve U+2005 in Vue custom blocks as non-HTML whitespace",
        fixtures: &[markup_fixture(
            "vue/multiparser/snippet: non-space",
            ExpectedOutput::Text("<custom lang=\"markdown\">\n\u{2005}\n</custom>\n"),
        )],
    },
    Divergence {
        reason: "Use Prettier 3.10.2 semicolons for ignored statements in Astro frontmatter",
        fixtures: &[markup_fixture(
            "astro/other/prettier-ignore-js/input.astro",
            ExpectedOutput::Sha256(
                "576e130386ffd2f3b66e4c4218723338d306109b702b02975248511596e4ab8e",
            ),
        )],
    },
    Divergence {
        reason: "Keep punctuation attached to inline Astro links without adding visible whitespace",
        fixtures: &[markup_fixture(
            "astro/other/hugging/input.astro",
            ExpectedOutput::Sha256(
                "a762eb2c06e7e27f8e5f0d309d44e02e033984fe54e0ac62e14901cf683a553c",
            ),
        )],
    },
    Divergence {
        reason: "Preserve Sass nesting when inconsistent indentation makes property ownership ambiguous",
        fixtures: &[markup_fixture(
            "astro/styles/with-indented-sass/input.astro",
            ExpectedOutput::Sha256(
                "268347c0a56bfd51c987820142ab67252d0d13e0abedfd16d1847d51849a607a",
            ),
        )],
    },
    Divergence {
        reason: "Preserve significant whitespace in GraphQL block string values",
        fixtures: &[
            Fixture {
                path: "graphql/string/description.graphql",
                options: DEFAULT,
                output: Some(ExpectedOutput::Sha256(
                    "baafa8d66caf8feb4a7d806543e0b152a7ce3ed3a2e67283c1186936efa07ff3",
                )),
            },
            Fixture {
                path: "graphql/string/string.graphql",
                options: DEFAULT,
                output: Some(ExpectedOutput::Sha256(
                    "f22efd35bfdd5164d4888aa10cd91b2a90486119dc2f8eb39eaf0808c8ecd25e",
                )),
            },
        ],
    },
    Divergence {
        reason: "Format selected CSS rules where Prettier leaves the range unchanged",
        fixtures: &[Fixture {
            path: "css/range/issue2267.css",
            options: DEFAULT,
            output: Some(ExpectedOutput::Text(".x {\n} \n")),
        }],
    },
    Divergence {
        reason: "Preserve whitespace observable in custom property style queries",
        fixtures: &[
            stylesheet_fixture(
                "css/font/font.css",
                DEFAULT,
                "32510bdbcb80c074aeede25a7a1d9d4b7e1d7cc330ef7146b7f07a6f4289b347",
            ),
            stylesheet_fixture(
                "css/parens/parens.css",
                DEFAULT,
                "7f81b212a12863a06b1521076b69da3fd078972b7f5f5a6f3e3035e5fb0f509c",
            ),
            stylesheet_fixture(
                "css/trailing-comma/var-func.css",
                DEFAULT,
                "4266cde3edaa7eac6c2b1faff7073b530078a904cfb0be4cbb5fc5cbbeaa28eb",
            ),
            stylesheet_fixture(
                "scss/parens/parens.scss",
                DEFAULT,
                "fbc88f64f98a5e8c9db4fe3e6f750f5dacc36fa8758b64b7aa25fbbb3e145381",
            ),
        ],
    },
    Divergence {
        reason: "Keep a PostCSS variable substitution joined to the following word",
        fixtures: &[stylesheet_fixture(
            "css/postcss-plugins/postcss-simple-vars.css",
            DEFAULT,
            "43e11398b884e92cfbf81d6b892b51d8222002d9397a9c214a4939ab7b1d90d3",
        )],
    },
    Divergence {
        reason: "Keep the case of Sass directives and interpolated expressions",
        fixtures: &[stylesheet_fixture(
            "scss/case/case.scss",
            DEFAULT,
            "485b52a677b70a92b77587ca481f65f839bd48225ef9a4a78c34191a0c794ad4",
        )],
    },
    Divergence {
        reason: "Retain the spelling of Sass variables that can be interpolated as text",
        fixtures: &[
            stylesheet_fixture(
                "scss/comments/CRLF.scss",
                DEFAULT,
                "af8ce75eed65ade24e0faec25bae2c50042b92787dbddfe3ec319288c3cf37ee",
            ),
            stylesheet_fixture(
                "scss/scss/3757.scss",
                SCSS_TRAILING_COMMA,
                "f21169f7e5832647977794fce2ef1c0bc5ba0f14571e97770225c5bafb0e134e",
            ),
        ],
    },
    Divergence {
        reason: "Keep quoted text literal inside Sass string interpolation",
        fixtures: &[stylesheet_fixture(
            "scss/interpolation/4294.scss",
            SCSS_TRAILING_COMMA,
            "a42c4eb51191bfb106f44d211281cf350b1ddc224034599b9b228d3b571f2509",
        )],
    },
    Divergence {
        reason: "Retain the comma that makes a Sass variable a single-element list",
        fixtures: &[
            stylesheet_fixture(
                "scss/trailing-comma/list.scss",
                &[r#"{"trailingComma":"es5"}"#],
                "687060700c7c457d63191972d19e1c3aa35111f57f5c04fd1bcd88cdead44b92",
            ),
            stylesheet_fixture(
                "scss/trailing-comma/list.scss",
                &[r#"{"trailingComma":"none"}"#],
                "4ad19e746a41f477bfe23afb38d1b6ef7d421a5d9d252d5798691ebfe3484226",
            ),
            stylesheet_fixture(
                "scss/trailing-comma/variable.scss",
                SCSS_TRAILING_COMMA,
                "02cfbe86a23a388fb95141fb2a121aac6ee46228b620bcf60498c0a879d2473b",
            ),
        ],
    },
    Divergence {
        reason: "Keep the case of Less arguments that can be interpolated into selectors",
        fixtures: &[
            stylesheet_fixture(
                "less/case/15460.less",
                DEFAULT,
                "7f99ab9b0a552ccb0766e5ebed80b2f4981077e8eeb6e81dc8a1e9aa4ad694d6",
            ),
            stylesheet_fixture(
                "less/case/case.less",
                DEFAULT,
                "a72422546c4be2788d3a824af1d104a002d3b70b95236329ba8686eb65158fee",
            ),
        ],
    },
    Divergence {
        reason: "Keep comments that distinguish Less at-rules from variable bindings",
        fixtures: &[stylesheet_fixture(
            "less/case/variable.less",
            DEFAULT,
            "8756733ced09aab04cbc68a3d97ed26b653bce624ecfe252dcaf005532d9e9a0",
        )],
    },
    Divergence {
        reason: "Keep delimiters around Less variable and property interpolations",
        fixtures: &[
            stylesheet_fixture(
                "less/less/less.less",
                DEFAULT,
                "a26097cb9e74efba11d55c34f974bc5698b18ca18e87eec1279b76fbf26318a2",
            ),
            stylesheet_fixture(
                "less/less-test-suite/snippet: tests-config/root-registry/root.less",
                DEFAULT,
                "1a76eb97b1145f59b62b0fa79f99d62788a05328dd95d89eaef45638f1f97795",
            ),
        ],
    },
    Divergence {
        reason: "Preserve escapes and nested quotes observable through Less interpolation",
        fixtures: &[
            stylesheet_fixture(
                "less/less/quotes-in-comments.less",
                DEFAULT,
                "eb61b1cdb2a70a3b7ab834e86259bd137db7fb287ef69d3af644f7f07e65a9ed",
            ),
            stylesheet_fixture(
                "less/less-test-suite/snippet: tests-config/url-args/urls.less",
                DEFAULT,
                "1ca637dd287ee2692d97632c3e8eea36b04a134e733377f1231726b6c6d67bb7",
            ),
            stylesheet_fixture(
                "less/less-test-suite/snippet: tests-unit/functions-each/functions-each.less",
                DEFAULT,
                "08be30bef28ce34670ef9059f26a5f456d21b9b95b4ad030f37e3d2620a85334",
            ),
            stylesheet_fixture(
                "less/less-test-suite/snippet: tests-unit/strings/strings.less",
                DEFAULT,
                "70c11e234630f2e39c87c63d07f1c24bf2269efddc6b073cf70dcb1574368931",
            ),
            stylesheet_fixture(
                "less/less-test-suite/snippet: tests-unit/urls/urls.less",
                DEFAULT,
                "dadf4b6560a848d0894366086be351dd6b2953fe439483da120978df6531e753",
            ),
            stylesheet_fixture(
                "less/less-test-suite/snippet: tests-unit/variables/variables.less",
                DEFAULT,
                "b0d272b9b6eabd1eb4a263f89dc698704d3a9a8467337e00a1b8f18cef76d4dc",
            ),
        ],
    },
    Divergence {
        reason: "Preserve the contents of unknown Less at-rule blocks",
        fixtures: &[stylesheet_fixture(
            "less/less-test-suite/snippet: tests-unit/css-3/css-3.less",
            DEFAULT,
            "30407f68549b47d6c462bac129b44d2b3f15005b43b44dcfb167949370899cfa",
        )],
    },
    Divergence {
        reason: "Keep embedded Less scripts verbatim",
        fixtures: &[stylesheet_fixture(
            "less/less-test-suite/snippet: tests-unit/javascript/javascript.less",
            DEFAULT,
            "e6eb7bcd5951017859c6cc67a20392ccb0e44d9a9b5cda28753df24c515f59e4",
        )],
    },
    Divergence {
        reason: "Preserve comments on their original side of operator and terminator tokens",
        fixtures: &[
            fixture("js/comments/empty-statements.js", BOTH_SEMI_OPTIONS),
            fixture("js/comments/variable-declarator.js", BOTH_SEMI_OPTIONS),
            fixture("typescript/as/comments/18160.ts", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep comments with the assignment target or value they describe",
        fixtures: &[
            fixture("js/assignment-expression/comments/string.js", DEFAULT),
            fixture("js/comments/assignment-pattern.js", BOTH_SEMI_OPTIONS),
            fixture("js/comments/assignment/variable-declarator.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep control flow comments on their original side of operators and parentheses",
        fixtures: &[
            fixture("js/comments/while-like/if.js", DEFAULT),
            fixture("js/comments/while-like/switch.js", DEFAULT),
            fixture("js/comments/while-like/while.js", DEFAULT),
            fixture("js/comments/while-like/with.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Preserve comment order around loop parentheses and the `for`, `await` and `using` keywords",
        fixtures: &[
            fixture("js/comments/dangling_for.js", BOTH_SEMI_OPTIONS),
            fixture(
                "js/explicit-resource-management/for-await-using-of-comments.js",
                DEFAULT,
            ),
            fixture(
                "js/explicit-resource-management/valid-await-using-comments.js",
                DEFAULT,
            ),
        ],
    },
    Divergence {
        reason: "Keep comments between a label and its statement",
        fixtures: &[fixture("js/label/comment.js", DEFAULT)],
    },
    Divergence {
        reason: "Keep comments before `try`, `catch` and `finally` blocks outside those blocks",
        fixtures: &[
            fixture("js/comments/try.js", BOTH_SEMI_OPTIONS),
            fixture("js/try-statement/try.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep comments on their original side of `as` within import and export specifiers",
        fixtures: &[
            fixture("js/comments/export-and-import.js", BOTH_SEMI_OPTIONS),
            fixture(
                "js/import-statement/comments.js",
                &["", "bracketSpacing: false"],
            ),
        ],
    },
    Divergence {
        reason: "Align `{}` with `export` after a line comment and keep alias comments after `as`",
        fixtures: &[fixture("js/comments/export.js", BOTH_SEMI_OPTIONS)],
    },
    Divergence {
        reason: "Keep dangling comments inside empty import attribute and assertion lists",
        fixtures: &[
            fixture("js/import-assertions/empty.js", DEFAULT),
            fixture("js/import-attributes/empty.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep comments on their original side of the `with` or `assert` keyword",
        fixtures: &[
            fixture("js/import-assertions/keyword-detect.js", DEFAULT),
            fixture("js/import-attributes/keyword-detect.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep comments between the optional call operator and the argument list",
        fixtures: &[fixture(
            "js/call-expression/no-argument/no-arguments.js",
            DEFAULT,
        )],
    },
    Divergence {
        reason: "Keep comments between `declare` and the declaration keyword or `readonly` and the key",
        fixtures: &[
            fixture(
                "typescript/conformance/types/moduleDeclaration/kind-detection.ts",
                DEFAULT,
            ),
            fixture("typescript/mapped-type/issue-11098.ts", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep comments after a mapped type key outside its brackets",
        fixtures: &[fixture("typescript/comments/mapped-types.ts", DEFAULT)],
    },
    Divergence {
        reason: "Keep comments inside retained operand parentheses",
        fixtures: &[fixture("js/comments/15661.js", BOTH_SEMI_OPTIONS)],
    },
    Divergence {
        reason: "Keep comments before the opening parenthesis outside the argument list",
        fixtures: &[
            fixture("js/import-sync/comments.js", DEFAULT),
            fixture("js/last-argument-expansion/edge_case.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Separate opening angles in heritage type arguments to preserve TypeScript syntax",
        fixtures: &[fixture(
            "typescript/type-arguments-bit-shift-left-like/3.ts",
            DEFAULT,
        )],
    },
    Divergence {
        reason: "Keep JSX attribute comments between the equals sign and the value",
        fixtures: &[fixture(
            "jsx/comments/in-attributes.js",
            &["bracketSameLine: true"],
        )],
    },
    Divergence {
        reason: "Keep leading comments before the import type they describe",
        fixtures: &[fixture(
            "typescript/import-type/long-module-name/long-module-name4.ts",
            DEFAULT,
        )],
    },
    Divergence {
        reason: "Keep ignore markers on their original verbatim target",
        fixtures: &[
            fixture("js/ignore/issue-11077.js", DEFAULT),
            fixture("js/ignore/issue-13737.js", DEFAULT),
            fixture("js/ignore/issue-14404.js", DEFAULT),
            fixture("js/ignore/issue-9335.js", DEFAULT),
            fixture(
                "js/ignore/semi/class-expression-decorator.js",
                BOTH_SEMI_OPTIONS,
            ),
            fixture("js/ignore/semi/head-ignored.js", BOTH_SEMI_OPTIONS),
            fixture("typescript/prettier-ignore/issue-14238.ts", DEFAULT),
            fixture("typescript/prettier-ignore/mapped-types.ts", DEFAULT),
            fixture(
                "typescript/prettier-ignore/prettier-ignore-nested-unions.ts",
                DEFAULT,
            ),
        ],
    },
    Divergence {
        reason: "Preserve whitespace before the semicolon in ignored class fields",
        fixtures: &[
            fixture("js/ignore/semi/class-property.js", BOTH_SEMI_OPTIONS),
            fixture(
                "typescript/prettier-ignore/no-semi/class-property.ts",
                BOTH_SEMI_OPTIONS,
            ),
        ],
    },
    Divergence {
        reason: "Avoid adding or removing JSDoc bindings on parenthesized expressions",
        fixtures: &[
            fixture("js/comments-closure-typecast/non-casts.js", DEFAULT),
            fixture("js/nullish-coalescing/comments.js", DEFAULT),
        ],
    },
    Divergence {
        reason: "Keep JSDoc casts bound to their original receiver",
        fixtures: &[
            fixture(
                "js/comments-closure-typecast/comment-in-the-middle.js",
                DEFAULT,
            ),
            fixture(
                "js/comments-closure-typecast/no-semi/not-on-same-line.js",
                NO_SEMI,
            ),
            fixture(
                "js/comments-closure-typecast/no-semi/with-other-comments.js",
                NO_SEMI,
            ),
        ],
    },
    Divergence {
        reason: "Keep ASI guards off the opening line of multiline JSDoc comments",
        fixtures: &[
            fixture("js/comments-closure-typecast/no-semi/multiline.js", NO_SEMI),
            fixture("js/comments/jsdoc.js", NO_SEMI),
        ],
    },
    Divergence {
        reason: "Keep comments before their array elision comma",
        fixtures: &[fixture("js/array-exprssion/numbers-with-holes.js", DEFAULT)],
    },
    Divergence {
        reason: "Place commas before trailing block comments for clearer multiline lists",
        fixtures: &[
            fixture("js/comments/last-arg.js", BOTH_SEMI_OPTIONS),
            fixture("typescript/comments/location.ts", DEFAULT),
            fixture(
                "typescript/tuple/tuple.ts",
                &[
                    "trailingComma: \"all\"",
                    "trailingComma: \"es5\"",
                    "trailingComma: \"none\"",
                ],
            ),
        ],
    },
    Divergence {
        reason: "Print tabbed indentation with the selected JavaScript statement",
        fixtures: &[Fixture {
            path: "js/range/ignore-indentation.js",
            options: &["rangeEnd: 225, rangeStart: 222"],
            output: Some(ExpectedOutput::Sha256(
                "ab61468289ec772cff0dbf089dd01b4725b0151d230318909fc476aaf84537bd",
            )),
        }],
    },
    Divergence {
        reason: "Indent ternary branches one level to keep the Doc independent of print settings",
        fixtures: &[
            fixture("js/ternaries/indent.js", &["tabWidth: 4"]),
            fixture("js/ternaries/nested-in-condition.js", &["tabWidth: 4"]),
            fixture("js/ternaries/nested.js", &["tabWidth: 4"]),
            fixture("js/ternaries/parenthesis.js", &["tabWidth: 4"]),
            fixture("js/ternaries/test.js", &["tabWidth: 4"]),
        ],
    },
    Divergence {
        reason: "Preserve the original rendered JSX text",
        fixtures: &[fixture("js/unicode/nbsp-jsx.js", DEFAULT)],
    },
    Divergence {
        reason: "Keep closing-tag line comments inside JSX",
        fixtures: &[fixture(
            "jsx/comments/in-end-tag.js",
            &["bracketSameLine: true"],
        )],
    },
    Divergence {
        reason: "Keep source parentheses around commented curried arrow bodies",
        fixtures: &[
            fixture(
                "js/arrow-function/arrow-chain-with-trailing-comments.js",
                BOTH_ARROW_PARENS,
            ),
            fixture("js/arrow-function/currying-4.js", BOTH_ARROW_PARENS),
        ],
    },
    Divergence {
        reason: "Preserve the complete hashbang payload",
        fixtures: &[fixture("js/comments/trailing_space.js", BOTH_SEMI_OPTIONS)],
    },
    Divergence {
        reason: "Keep signature comments outside the body they precede",
        fixtures: &[
            fixture("js/class-comment/misc.js", DEFAULT),
            fixture("js/comments/function-declaration.js", BOTH_SEMI_OPTIONS),
            fixture("js/comments/function/18146.js", DEFAULT),
            fixture(
                "js/comments/function/between-parentheses-and-function-body.js",
                DEFAULT,
            ),
            fixture("typescript/class-comment/declare.ts", DEFAULT),
            fixture("typescript/comments/before-body/before-body.ts", DEFAULT),
            fixture(
                "typescript/interface/comments-generic.ts",
                BOTH_SEMI_OPTIONS,
            ),
            fixture(
                "typescript/interface2/comments-declare.ts",
                ES5_TRAILING_COMMA,
            ),
            fixture("typescript/interface2/comments.ts", ES5_TRAILING_COMMA),
        ],
    },
    Divergence {
        reason: "Convert line endings only within the formatted range",
        fixtures: &[fixture(
            "js/eol/range-1.js",
            &[
                r#"endOfLine: "cr", rangeEnd: 26, rangeStart: 10"#,
                r#"endOfLine: "crlf", rangeEnd: 26, rangeStart: 10"#,
            ],
        )],
    },
    Divergence {
        reason: "Preserve class members when only their leading whitespace is selected",
        fixtures: &[fixture(
            "js/range/issue-3789-2.js",
            &["rangeEnd: 18, rangeStart: 17"],
        )],
    },
    Divergence {
        reason: "Keep MDX prose and inline tags in their Markdown paragraph across JSX boundaries",
        fixtures: &[Fixture {
            path: "mdx/mdx/jsx.mdx",
            options: &["", r#"{"semi":false}"#],
            output: Some(ExpectedOutput::Sha256(
                "48a800a26f2777c1dce97c4825a60d4a43efa93baca67c779c6f3398a9f54c27",
            )),
        }],
    },
    Divergence {
        reason: "Preserve explicit MDX space children and their adjacent text inside nested JSX",
        fixtures: &[
            Fixture {
                path: "mdx/mdx/levels.mdx",
                options: DEFAULT,
                output: Some(ExpectedOutput::Sha256(
                    "e4a20237049ba484a9f72003295bd3c289ed2813f86748554d30fe84e01442e9",
                )),
            },
            Fixture {
                path: "mdx/mdx/levels.mdx",
                options: &[r#"{"semi":false}"#],
                output: Some(ExpectedOutput::Sha256(
                    "a3a70fbcce2bd43dacb7892abe060b2910d6d857bed273fda03b6e9f2f33662f",
                )),
            },
        ],
    },
    Divergence {
        reason: "Preserve the entire MDX ignore range even when code immediately follows its marker",
        fixtures: &[fixture(
            "mdx/embedded-language-formatting/multiline-comments.mdx",
            &[r#"{"embeddedLanguageFormatting":"off"}"#],
        )],
    },
    Divergence {
        reason: concat!(
            "Recompute the available width after a hard break ",
            "([Prettier #20724](https://github.com/prettier/prettier/pull/20724))",
        ),
        fixtures: &[markdown_fixture(
            "markdown/break/wrap.md",
            concat!(
                "a  \n",
                "very-very-very-very-very-very-very-very-very-very-long-word\n",
                "very-very-very-very-very-very-very-very-very-very-long-word\n",
                "very-very-very-very-very-very-very-very-very-very-long-word\n",
                "\n\\\n",
                "word very-very-very-very-very-very-very-very-very-very-long-word\n",
                "very-very-very-very-very-very-very-very-very-very-long-word\n",
            ),
        )],
    },
    Divergence {
        reason: "Keep an unindented closing HTML tag outside nested list items",
        fixtures: &[Fixture {
            path: "markdown/html/html/problematic-1.md",
            options: DEFAULT,
            output: Some(ExpectedOutput::Sha256(
                "cd3da30bae124c696c634ca978e34e4f4143bfdf7c663ec39a6f3278358ce283",
            )),
        }],
    },
    Divergence {
        reason: "Keep GitHub alert markers on their own block quote line",
        fixtures: &[
            Fixture {
                path: "markdown/blockquote/notext-end.md",
                options: &[r#"{"proseWrap":"always"}"#],
                output: Some(ExpectedOutput::Sha256(
                    "066cac198b841380799dd9e83224c32f30de8f54533aacf7379d6498f30b8da8",
                )),
            },
            Fixture {
                path: "markdown/blockquote/notext-end.md",
                options: &[r#"{"proseWrap":"never"}"#],
                output: Some(ExpectedOutput::Sha256(
                    "7857cd504ac663ea6211b785c735490d49928e2bd9ae0d6dc75ec89990b3705b",
                )),
            },
        ],
    },
    Divergence {
        reason: "Preserve explicitly empty Markdown link titles",
        fixtures: &[
            Fixture {
                path: "markdown/linkReference/definition.md",
                options: &[r#"{"proseWrap":"always"}"#],
                output: Some(ExpectedOutput::Sha256(
                    "ff277eea23db07956e31c8330ebb86b1fc4feb0ce8b744e980fc0d5ccf3965cc",
                )),
            },
            Fixture {
                path: "markdown/linkReference/definition.md",
                options: &[r#"{"proseWrap":"never"}"#],
                output: Some(ExpectedOutput::Sha256(
                    "a56fb66eaa4164c4d6f835dfc340085e13ddce6693bb223183f681e69a0bb904",
                )),
            },
        ],
    },
    Divergence {
        reason: "Exclude paragraph indentation from reflowed Markdown code spans",
        fixtures: &[
            markdown_fixture(
                "markdown/commonmark-test-suite-legacy/snippet: 0.28/example-318.md (Code spans)",
                "`foo   bar baz`\n",
            ),
            markdown_fixture(
                "markdown/inlineCode/inline-code-multiple-spaces.md",
                concat!(
                    "`   three   spaces   everywhere   `\n\n",
                    "`   three   spaces everywhere   `\n\n",
                    "`   three   spaces  everywhere   `\n",
                ),
            ),
            markdown_fixture("markdown/inlineCode/snippet: #0", "`  `\n"),
        ],
    },
    Divergence {
        reason: "Preserve whitespace in unformatted Markdown code blocks",
        fixtures: &[
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-112.md (Indented code blocks)",
                "    chunk1\n      \n      chunk2\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-118.md (Indented code blocks)",
                "    foo  \n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-126.md (Fenced code blocks)",
                "```\n```\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-129.md (Fenced code blocks)",
                "```\n\n  \n```\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-130.md (Fenced code blocks)",
                "```\n```\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-144.md (Fenced code blocks)",
                "```;\n```\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-237.md (Block quotes)",
                "> ```\n> ```\n\nfoo\n\n```\n```\n",
            ),
        ],
    },
    Divergence {
        reason: "Preserve literal emphasis markers and their surrounding emphasis pairs",
        fixtures: &[
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-412.md (Emphasis and strong emphasis)",
                "_foo**bar_\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-438.md (Emphasis and strong emphasis)",
                "foo *_*\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-441.md (Emphasis and strong emphasis)",
                "foo **_**\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-450.md (Emphasis and strong emphasis)",
                "foo _*_\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-453.md (Emphasis and strong emphasis)",
                "foo __*__\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-469.md (Emphasis and strong emphasis)",
                "*foo _bar* baz_\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite/snippet: example-470.md (Emphasis and strong emphasis)",
                "*foo __bar *baz bim__ bam*\n",
            ),
            markdown_fixture(
                "markdown/commonmark-test-suite-legacy/snippet: 0.25/example-441.md (Emphasis and strong emphasis)",
                "**foo*bar**\n",
            ),
        ],
    },
]);

impl Divergences {
    pub(super) fn reason_for_fixture(
        &self,
        path: &str,
        options: &str,
        output: &str,
    ) -> Option<&'static str> {
        self.0
            .iter()
            .find(|divergence| {
                divergence.fixtures.iter().any(|fixture| {
                    fixture.path == path
                        && fixture.options.contains(&options)
                        && fixture
                            .output
                            .as_ref()
                            .is_none_or(|expected| expected.matches(output))
                })
            })
            .map(|divergence| divergence.reason)
    }

    pub(super) fn stale_errors(
        &self,
        config: ConformanceConfig,
        results: &[CaseResult],
    ) -> Vec<String> {
        let mismatches = results
            .iter()
            .filter(|result| matches!(result.status, CaseStatus::Mismatched(_)))
            .map(|result| (result.path.as_str(), result.options.as_str()));
        self.stale_fixtures(config.fixture_roots, mismatches)
    }

    pub(super) fn stale_fixtures<'a>(
        &self,
        roots: &[&str],
        mismatches: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Vec<String> {
        let mismatches = mismatches.collect::<BTreeSet<_>>();
        let mut errors = Vec::new();
        for divergence in self.0 {
            for fixture in divergence.fixtures {
                let (root, _) = fixture.path.split_once('/').unwrap();
                if !roots.contains(&root) {
                    continue;
                }
                for &options in fixture.options {
                    if !mismatches.contains(&(fixture.path, options)) {
                        let label = option_label(options);
                        errors.push(format!(
                            "{} ({label}): stale known divergence; no output mismatch",
                            fixture.path
                        ));
                    }
                }
            }
        }
        errors.sort();
        errors
    }
}

pub(super) fn option_label(options: &str) -> &str {
    if options.is_empty() {
        "default options"
    } else {
        options
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT, Divergence, Divergences, fixture, markdown_fixture, stylesheet_fixture};
    use crate::formatter::{CaseResult, CaseStatus, JAVASCRIPT, Replay, Replays};

    const PATH: &str = "js/example.js";
    const DIVERGENCES: Divergences = Divergences(&[Divergence {
        reason: "Example divergence",
        fixtures: &[fixture(PATH, DEFAULT)],
    }]);

    fn case_result(options: &str, status: CaseStatus) -> CaseResult {
        CaseResult {
            path: PATH.to_string(),
            options: options.to_string(),
            is_range: false,
            status,
            debug_diff: None,
            ast_debug_diff: None,
            ast_parity: Some(true),
            ast_error: None,
            replays: Replays {
                swc: Some(Replay::Unchanged),
                prettier: None,
            },
        }
    }

    fn mismatch_result(options: &str) -> CaseResult {
        let reason = DIVERGENCES.reason_for_fixture(PATH, options, "output");
        case_result(options, CaseStatus::Mismatched(reason))
    }

    #[test]
    fn divergence_options() {
        let mismatch = mismatch_result("");
        assert_eq!(mismatch.known_divergence(), Some("Example divergence"));
        assert!(DIVERGENCES.stale_errors(JAVASCRIPT, &[mismatch]).is_empty());

        let matched = case_result("", CaseStatus::Matched);
        let other_option = mismatch_result("semi: false");
        assert_eq!(other_option.known_divergence(), None);
        assert_eq!(
            DIVERGENCES
                .stale_errors(JAVASCRIPT, &[matched, other_option])
                .len(),
            1
        );
    }

    #[test]
    fn divergence_output_checks() {
        let mut ast_mismatch = mismatch_result("");
        ast_mismatch.ast_parity = Some(false);
        assert_eq!(ast_mismatch.known_divergence(), None);

        let mut unstable = mismatch_result("");
        unstable.replays.swc = Some(Replay::Changed);
        assert_eq!(unstable.known_divergence(), None);

        let invalid = case_result("", CaseStatus::StructuralError(String::new()));
        assert_eq!(invalid.known_divergence(), None);

        let panic = case_result("", CaseStatus::Panic(String::new()));
        assert_eq!(panic.known_divergence(), None);
    }

    #[test]
    fn pinned_stylesheet_output() {
        const PATH: &str = "less/example.less";
        const SPELLING: Divergences = Divergences(&[Divergence {
            reason: "Keep case in interpolated units",
            fixtures: &[stylesheet_fixture(
                PATH,
                DEFAULT,
                "d5ada38e5b4a044042ebbfe270bd0abda5fc8d7279197c45f51defbc25773533",
            )],
        }]);

        let preserved = SPELLING.reason_for_fixture(PATH, "", "@size: 1X;\n");
        assert_eq!(preserved, Some("Keep case in interpolated units"));

        let changed = SPELLING.reason_for_fixture(PATH, "", "@size: 1x;\n");
        assert_eq!(changed, None);
    }

    #[test]
    fn pinned_markdown_output() {
        const PATH: &str = "markdown/example.md";
        const OPTIONS: &str = r#"{"proseWrap":"always"}"#;
        const SPELLING: Divergences = Divergences(&[Divergence {
            reason: "Preserve literal emphasis markers",
            fixtures: &[markdown_fixture(PATH, "_a**b_\n")],
        }]);

        let preserved = SPELLING.reason_for_fixture(PATH, OPTIONS, "_a**b_\n");
        assert_eq!(preserved, Some("Preserve literal emphasis markers"));

        let escaped = SPELLING.reason_for_fixture(PATH, OPTIONS, "_a\\*\\*b_\n");
        assert_eq!(escaped, None);
    }
}
