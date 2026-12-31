// Shared by the instruction and allocation runners. Case arguments are setup work.
use std::{collections::BTreeMap, hint::black_box};

use swc_next_allocator::Allocator;
use swc_next_css_parser::{self as css_parser, Dialect as CssDialect};
use swc_next_ecma_ast::{
    Ast, AstCtx, BindingIdentifier, Decorator, Diagnostic, IdentifierName, IdentifierReference,
    LabelIdentifier, Lang, PrivateIdentifier, SourceType, Traverse, TraverseCtx, TraverseWith,
    TsTypeAnnotation, Visit, VisitMut, VisitMutWith, VisitWith,
};
use swc_next_ecma_codegen::{Comments, NumberFormat, Options as GeneratorOptions, generate};
use swc_next_ecma_minifier::{Minifier, MinifierOptions};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, ParseReturn, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, SemanticAst, SyntaxChecks, analyze};
use swc_next_ecma_transformer::{
    DecoratorOptions, DefineOptions, FeatureSet, JsxOptions, ModuleFormat, PolyfillMode,
    PolyfillOptions, ReactRefreshOptions, ResolvedTarget, Transformer, TransformerOptions,
    TransformerReturn, TypeScriptOptions, normalize::Normalizer,
};
use swc_next_ecma_transformer_v1::{
    Transformer as TransformerV1, TransformerOptions as TransformerV1Options,
    TransformerReturn as TransformerV1Return,
    decorators::DecoratorOptions as V1DecoratorOptions,
    define::DefineOptions as V1DefineOptions,
    env::{
        Engine as V1Engine, EnvConfig as V1EnvConfig, EsVersion as V1EsVersion, Target as V1Target,
        Version as V1Version,
    },
    jsx::{
        JsxOptions as V1JsxOptions, JsxRuntime as V1JsxRuntime,
        ReactRefreshOptions as V1ReactRefreshOptions,
    },
    module::{ModuleOptions as V1ModuleOptions, ModuleType as V1ModuleType},
    polyfill::{PolyfillConfig as V1PolyfillConfig, PolyfillMode as V1PolyfillMode},
    typescript::TypeScriptOptions as V1TypeScriptOptions,
};
use swc_next_formatter::js::{FormatOptions, format_ast};
use swc_next_formatter::{css, graphql, json, markdown, markup, toml, yaml};
use swc_next_json_parser::{self as json_parser, ParseOptions as JsonParseOptions};
use swc_next_markdown_parser as markdown_parser;
use swc_next_markup_parser::{self as markup_parser, Dialect as MarkupDialect};
use swc_next_type_strip::strip_types;

const MINIFIER_SEMANTIC: &str =
    include_str!("../../../crates/swc_ecma_minifier/tests/fixtures/semantic/combined/input.js");

const ANGULAR: &str = include_str!("../files/angular-1.2.5.js");
const BACKBONE: &str = include_str!("../files/backbone-1.1.0.js");
const JQUERY: &str = include_str!("../files/jquery-1.9.1.js");
const JQUERY_MOBILE: &str = include_str!("../files/jquery.mobile-1.4.2.js");
const MOOTOOLS: &str = include_str!("../files/mootools-1.4.5.js");
const UNDERSCORE: &str = include_str!("../files/underscore-1.5.2.js");
const THREE: &str = include_str!("../files/three-0.138.3.js");
const YUI: &str = include_str!("../files/yui-3.12.0.js");
const TYPESCRIPT: &str = include_str!("../files/typescript.js");
const TYPESCRIPT_CHECKER: &str = include_str!("../files/checker.ts");
const CAL_COM_TSX: &str = include_str!("../files/cal.com.tsx");
const ASTRO_CONFIG: &str = include_str!("../files/astro-config.ts");
const EFFECT_SCHEMA_AST: &str = include_str!("../files/effect-schema-ast.ts");
const HONO_TYPES: &str = include_str!("../files/hono-types.ts");
const EXCALIDRAW_APP: &str = include_str!("../files/App.tsx");
const RADIX_UI_ADOPTION: &str = include_str!("../files/RadixUIAdoptionSection.jsx");
const KITCHEN_SINK: &str = include_str!("../files/kitchen-sink.tsx");
const STARLIGHT_UTIL: &str = include_str!("../fixtures/css/starlight-util.css");
const PRIMER_DIALOG: &str = include_str!("../fixtures/css/primer-dialog.css");
const PICO: &str = include_str!("../fixtures/css/pico.css");
const SASS_GRID: &str = include_str!("../fixtures/css/sass-grid.scss");
const BOOTSTRAP_FUNCTIONS: &str = include_str!("../fixtures/css/bootstrap-functions.scss");
const BULMA_NAVBAR: &str = include_str!("../fixtures/css/bulma-navbar.scss");
const BOOTSTRAP_GRID: &str = include_str!("../fixtures/css/bootstrap-grid.less");
const ANT_DESIGN_BUTTON: &str = include_str!("../fixtures/css/ant-design-button.less");
const SEMANTIC_UI_DROPDOWN: &str = include_str!("../fixtures/css/semantic-ui-dropdown.less");
const GRAPHQL_BASE_INTROSPECTION: &str =
    include_str!("../fixtures/graphql/base-introspection.graphql");
const GRAPHQL_SUPERGRAPH: &str = include_str!("../fixtures/graphql/supergraph.graphql");
const GRAPHQL_VSCODE_PULL_REQUESTS: &str =
    include_str!("../fixtures/graphql/vscode-pull-requests.graphql");
const SWC_NEXT_PACKAGE: &str = include_str!("../fixtures/json/swc-next-package.json");
const VSCODE_EMMET: &str = include_str!("../fixtures/json/vscode-emmet.json");
const TYPESCRIPT_DIAGNOSTICS: &str = include_str!("../fixtures/json/typescript-diagnostics.json");
const BIOME_TSCONFIG: &str = include_str!("../fixtures/json/biome-tsconfig.jsonc");
const VSCODE_LAUNCH: &str = include_str!("../fixtures/json/vscode-launch.jsonc");
const CHROMIUM_FLAG_METADATA: &str = include_str!("../fixtures/json/chromium-flag-metadata.jsonc");
const BIOME_README: &str = include_str!("../fixtures/markdown/biome-readme.zh-CN.md");
const PRETTIER_OPTIONS: &str = include_str!("../fixtures/markdown/prettier-options.md");
const NIX_CHANGELOG: &str = include_str!("../fixtures/markdown/nix-changelog.md");
const VSCODE_AUTH: &str = include_str!("../fixtures/markup/vscode-auth.html");
const BOOTSTRAP_COLOR_MODES: &str = include_str!("../fixtures/markup/bootstrap-color-modes.html");
const VSCODE_POLICY: &str = include_str!("../fixtures/markup/vscode-policy.html");
const POWERSHELL_APPX: &str = include_str!("../fixtures/markup/powershell-appx.xml");
const POWERSHELL_REGIONS: &str = include_str!("../fixtures/markup/powershell-regions.xml");
const RAZOR_SYNTAX: &str = include_str!("../fixtures/markup/razor-syntax.xml");
const VUE_VERSION_SELECT: &str = include_str!("../fixtures/markup/vue-version-select.vue");
const VUE_HEADER: &str = include_str!("../fixtures/markup/vue-header.vue");
const VUE_TIMELINE: &str = include_str!("../fixtures/markup/vue-timeline.vue");
const ASTRO_WORK: &str = include_str!("../fixtures/markup/astro-work.astro");
const STARLIGHT_TABS: &str = include_str!("../fixtures/markup/starlight-tabs.astro");
const ASTROWIND_HOME: &str = include_str!("../fixtures/markup/astrowind-home.astro");
const FLOWBITE_ALERT: &str = include_str!("../fixtures/markup/flowbite-alert.svelte");
const FLOWBITE_COMMAND_PALETTE: &str =
    include_str!("../fixtures/markup/flowbite-command-palette.svelte");
const FLOWBITE_SPLIT_PANE: &str = include_str!("../fixtures/markup/flowbite-split-pane.svelte");
const ANGULAR_SEARCH_HISTORY: &str =
    include_str!("../fixtures/markup/angular-search-history.component.html");
const ANGULAR_HOME: &str = include_str!("../fixtures/markup/angular-home.component.html");
const ANGULAR_NAVIGATION: &str =
    include_str!("../fixtures/markup/angular-navigation.component.html");
const RUFF_CARGO: &str = include_str!("../fixtures/toml/ruff-cargo.toml");
const RUFF_PYPROJECT: &str = include_str!("../fixtures/toml/ruff-pyproject.toml");
const SWC_NEXT_CLIFF: &str = include_str!("../fixtures/toml/swc-next-cliff.toml");
const BIOME_PULL_REQUEST_JS: &str = include_str!("../fixtures/yaml/biome-pull-request-js.yml");
const CSI_HOSTPATH_PLUGIN: &str = include_str!("../fixtures/yaml/csi-hostpath-plugin.yaml");
const VSCODE_PR: &str = include_str!("../fixtures/yaml/vscode-pr.yml");

macro_rules! markup_benchmark {
    ($($benchmark:tt)*) => {
        workload! {
            #[library_benchmark]
            #[bench::html_vscode_auth(VSCODE_AUTH, MarkupDialect::Html)]
            #[bench::html_bootstrap_color_modes(BOOTSTRAP_COLOR_MODES, MarkupDialect::Html)]
            #[bench::html_vscode_policy(VSCODE_POLICY, MarkupDialect::Html)]
            #[bench::xml_powershell_appx(POWERSHELL_APPX, MarkupDialect::Xml)]
            #[bench::xml_powershell_regions(POWERSHELL_REGIONS, MarkupDialect::Xml)]
            #[bench::xml_razor_syntax(RAZOR_SYNTAX, MarkupDialect::Xml)]
            #[bench::vue_version_select(VUE_VERSION_SELECT, MarkupDialect::Vue)]
            #[bench::vue_header(VUE_HEADER, MarkupDialect::Vue)]
            #[bench::vue_timeline(VUE_TIMELINE, MarkupDialect::Vue)]
            #[bench::astro_work(ASTRO_WORK, MarkupDialect::Astro)]
            #[bench::astro_starlight_tabs(STARLIGHT_TABS, MarkupDialect::Astro)]
            #[bench::astro_astrowind_home(ASTROWIND_HOME, MarkupDialect::Astro)]
            #[bench::svelte_flowbite_alert(FLOWBITE_ALERT, MarkupDialect::Svelte)]
            #[bench::svelte_flowbite_command_palette(FLOWBITE_COMMAND_PALETTE, MarkupDialect::Svelte)]
            #[bench::svelte_flowbite_split_pane(FLOWBITE_SPLIT_PANE, MarkupDialect::Svelte)]
            #[bench::angular_search_history(ANGULAR_SEARCH_HISTORY, MarkupDialect::Angular)]
            #[bench::angular_home(ANGULAR_HOME, MarkupDialect::Angular)]
            #[bench::angular_navigation(ANGULAR_NAVIGATION, MarkupDialect::Angular)]
            $($benchmark)*
        }
    };
}

mod parser_benches {
    use super::*;

    workload! {
        #[library_benchmark]
        #[bench::angular(ANGULAR, Lang::Js)]
        #[bench::backbone(BACKBONE, Lang::Js)]
        #[bench::jquery(JQUERY, Lang::Js)]
        #[bench::jquery_mobile(JQUERY_MOBILE, Lang::Js)]
        #[bench::mootools(MOOTOOLS, Lang::Js)]
        #[bench::underscore(UNDERSCORE, Lang::Js)]
        #[bench::three(THREE, Lang::Js)]
        #[bench::yui(YUI, Lang::Js)]
        #[bench::typescript(TYPESCRIPT, Lang::Js)]
        #[bench::cal_com_tsx(CAL_COM_TSX, Lang::Tsx)]
        #[bench::hono_types(HONO_TYPES, Lang::Ts)]
        pub fn bench_javascript(source: &str, lang: Lang) {
            let source = black_box(source);
            let allocator = Allocator::new();
            black_box(
                Parser::init(
                    &allocator,
                    source,
                    Options {
                        lang,
                        ..Options::default()
                    },
                    NoTokenParserConfig,
                )
                .parse(),
            );
        }
    }

    // Keep parser calls outside the function where Callgrind toggles collection.
    #[inline(never)]
    fn parse_css(source: &str, dialect: CssDialect) {
        css_parser::parse(
            source,
            css_parser::ParseOptions { dialect },
            css_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    workload! {
        #[library_benchmark]
        #[bench::css_starlight_util(STARLIGHT_UTIL, CssDialect::Css)]
        #[bench::css_primer_dialog(PRIMER_DIALOG, CssDialect::Css)]
        #[bench::css_pico(PICO, CssDialect::Css)]
        #[bench::scss_sass_grid(SASS_GRID, CssDialect::Scss)]
        #[bench::scss_bootstrap_functions(BOOTSTRAP_FUNCTIONS, CssDialect::Scss)]
        #[bench::scss_bulma_navbar(BULMA_NAVBAR, CssDialect::Scss)]
        #[bench::less_bootstrap_grid(BOOTSTRAP_GRID, CssDialect::Less)]
        #[bench::less_ant_design_button(ANT_DESIGN_BUTTON, CssDialect::Less)]
        #[bench::less_semantic_ui_dropdown(SEMANTIC_UI_DROPDOWN, CssDialect::Less)]
        pub fn bench_css(source: &str, dialect: CssDialect) {
            parse_css(black_box(source), dialect);
        }
    }

    #[inline(never)]
    fn parse_graphql(source: &str) {
        swc_next_graphql_parser::parse(
            source,
            swc_next_graphql_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    workload! {
        #[library_benchmark]
        #[bench::base_introspection(GRAPHQL_BASE_INTROSPECTION)]
        #[bench::supergraph(GRAPHQL_SUPERGRAPH)]
        #[bench::vscode_pull_requests(GRAPHQL_VSCODE_PULL_REQUESTS)]
        pub fn bench_graphql(source: &str) {
            parse_graphql(black_box(source));
        }
    }

    fn parse_json(source: &str, options: JsonParseOptions) {
        json_parser::parse(
            black_box(source),
            options,
            json_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    workload! {
        #[library_benchmark]
        #[bench::swc_next_package(SWC_NEXT_PACKAGE)]
        #[bench::vscode_emmet(VSCODE_EMMET)]
        #[bench::typescript_diagnostics(TYPESCRIPT_DIAGNOSTICS)]
        pub fn bench_json(source: &str) {
            parse_json(source, JsonParseOptions::JSON);
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::biome_tsconfig(BIOME_TSCONFIG)]
        #[bench::vscode_launch(VSCODE_LAUNCH)]
        #[bench::chromium_flag_metadata(CHROMIUM_FLAG_METADATA)]
        pub fn bench_jsonc(source: &str) {
            parse_json(source, JsonParseOptions::JSONC);
        }
    }

    #[inline(never)]
    fn parse_markdown(source: &str) {
        markdown_parser::parse(
            source,
            markdown::SyntaxOptions::default().parse_options(),
            markdown_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    workload! {
        #[library_benchmark]
        #[bench::biome_readme(BIOME_README)]
        #[bench::prettier_options(PRETTIER_OPTIONS)]
        #[bench::nix_changelog(NIX_CHANGELOG)]
        pub fn bench_markdown(source: &str) {
            parse_markdown(black_box(source));
        }
    }

    #[inline(never)]
    fn parse_markup(source: &str, dialect: MarkupDialect) {
        markup_parser::parse(
            source,
            markup_parser::ParseOptions { dialect },
            markup_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    markup_benchmark! {
        pub fn bench_markup(source: &str, dialect: MarkupDialect) {
            parse_markup(black_box(source), dialect);
        }
    }

    #[inline(never)]
    fn parse_toml(source: &str) {
        swc_next_toml_parser::parse(
            source,
            Default::default(),
            swc_next_toml_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    workload! {
        #[library_benchmark]
        #[bench::ruff_cargo(RUFF_CARGO)]
        #[bench::ruff_pyproject(RUFF_PYPROJECT)]
        #[bench::swc_next_cliff(SWC_NEXT_CLIFF)]
        pub fn bench_toml(source: &str) {
            parse_toml(black_box(source));
        }
    }

    // Callgrind toggles collection at bench_yaml. Keep the parser out of
    // that function so its internal calls cannot toggle collection again.
    #[inline(never)]
    fn parse_yaml(source: &str) {
        swc_next_yaml_parser::parse(
            source,
            swc_next_yaml_parser::events(|event| {
                black_box(event);
            }),
        );
    }

    workload! {
        #[library_benchmark]
        #[bench::biome_pull_request_js(BIOME_PULL_REQUEST_JS)]
        #[bench::csi_hostpath_plugin(CSI_HOSTPATH_PLUGIN)]
        #[bench::vscode_pr(VSCODE_PR)]
        pub fn bench_yaml(source: &str) {
            parse_yaml(black_box(source));
        }
    }

    group!(
        name = parser,
        benchmarks = [
            bench_javascript,
            bench_css,
            bench_graphql,
            bench_json,
            bench_jsonc,
            bench_markdown,
            bench_markup,
            bench_toml,
            bench_yaml
        ]
    );
}

use parser_benches::parser;

fn setup_program(source: &'static str, lang: Lang) -> AstCtx<'static> {
    let allocator = Box::leak(Box::new(Allocator::new()));
    let result = Parser::init(
        allocator,
        source,
        Options {
            lang,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(result.diagnostics.is_empty());
    result.ast
}

fn setup_minifier(source: &'static str) -> AstCtx<'static> {
    let allocator = Box::leak(Box::new(Allocator::new()));
    let result = Parser::init(
        allocator,
        source,
        Options {
            source_type: SourceType::Script,
            lang: Lang::Js,
            preserve_parens: false,
            comments: CommentMode::None,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(result.diagnostics.is_empty());
    let ast = result.ast;
    let analysis = analyze(
        &ast,
        AnalyzeOptions {
            check_syntax: SyntaxChecks::all(),
        },
    );
    assert!(analysis.diagnostics.is_empty());
    ast
}

workload! {
    #[library_benchmark]
    #[bench::underscore(setup_minifier(UNDERSCORE))]
    #[bench::angular(setup_minifier(ANGULAR))]
    #[bench::typescript(setup_minifier(TYPESCRIPT))]
    #[bench::semantic(setup_minifier(MINIFIER_SEMANTIC))]
    fn bench_minifier(ast: AstCtx<'static>) -> AstCtx<'static> {
        let mut ast = black_box(ast);
        Minifier::minify(&mut ast, black_box(MinifierOptions::default()));
        // Return the AST so its drop is outside the measured function.
        black_box(ast)
    }
}

workload! {
    #[library_benchmark]
    #[bench::typescript(setup_program(TYPESCRIPT, Lang::Js))]
    #[bench::cal_com_tsx(setup_program(CAL_COM_TSX, Lang::Tsx))]
    #[bench::typescript_checker(setup_program(TYPESCRIPT_CHECKER, Lang::Ts))]
    fn bench_analyze(ast: AstCtx<'static>) {
        black_box(analyze(&ast, AnalyzeOptions::default()));
    }
}

workload! {
    #[library_benchmark]
    #[bench::typescript(setup_program(TYPESCRIPT, Lang::Js))]
    #[bench::cal_com_tsx(setup_program(CAL_COM_TSX, Lang::Tsx))]
    #[bench::typescript_checker(setup_program(TYPESCRIPT_CHECKER, Lang::Ts))]
    fn bench_syntax_check(ast: AstCtx<'static>) {
        black_box(analyze(
            &ast,
            AnalyzeOptions {
                check_syntax: SyntaxChecks::all(),
            },
        ));
    }
}

fn setup_generate(source: &'static str, filename: &str) -> (AstCtx<'static>, GeneratorOptions) {
    let ast = setup_program(source, Lang::from_path(filename));
    let options = GeneratorOptions {
        ascii_only: true,
        inline_script: true,
        minify: true,
        source_map_path: Some(filename.into()),
        comments: Comments::all(),
        number_format: NumberFormat::Preserve,
    };
    (ast, options)
}

workload! {
    #[library_benchmark]
    #[bench::typescript(setup_generate(TYPESCRIPT, "typescript.js"))]
    #[bench::cal_com_tsx(setup_generate(CAL_COM_TSX, "cal.com.tsx"))]
    fn bench_generate(input: (AstCtx<'static>, GeneratorOptions)) {
        let (ast, options) = black_box(input);
        black_box(generate(&ast, options));
    }
}

fn setup_formatter_program(source: &'static str, lang: Lang) -> &'static AstCtx<'static> {
    // Each case runs in its own process. Keep parsing and AST destruction
    // outside the measured function.
    let allocator = Box::leak(Box::new(Allocator::new()));
    let parsed = Parser::init(
        allocator,
        source,
        Options {
            lang,
            comments: CommentMode::Flat,
            preserve_parens: true,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(parsed.diagnostics.is_empty());
    Box::leak(Box::new(parsed.ast))
}

mod formatter_benches {
    use super::*;

    workload! {
        #[library_benchmark]
        #[bench::angular(setup_formatter_program(ANGULAR, Lang::Js))]
        #[bench::backbone(setup_formatter_program(BACKBONE, Lang::Js))]
        #[bench::jquery_mobile(setup_formatter_program(JQUERY_MOBILE, Lang::Js))]
        #[bench::mootools(setup_formatter_program(MOOTOOLS, Lang::Js))]
        #[bench::underscore(setup_formatter_program(UNDERSCORE, Lang::Js))]
        #[bench::three(setup_formatter_program(THREE, Lang::Js))]
        #[bench::yui(setup_formatter_program(YUI, Lang::Js))]
        #[bench::typescript(setup_formatter_program(TYPESCRIPT, Lang::Js))]
        #[bench::astro_config(setup_formatter_program(ASTRO_CONFIG, Lang::Ts))]
        #[bench::effect_schema_ast(setup_formatter_program(EFFECT_SCHEMA_AST, Lang::Ts))]
        #[bench::hono_types(setup_formatter_program(HONO_TYPES, Lang::Ts))]
        pub fn bench_javascript(ast: &'static AstCtx<'static>) -> String {
            black_box(format_ast(black_box(ast), FormatOptions::prettier()).unwrap())
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::css_starlight_util(STARLIGHT_UTIL, CssDialect::Css)]
        #[bench::css_primer_dialog(PRIMER_DIALOG, CssDialect::Css)]
        #[bench::css_pico(PICO, CssDialect::Css)]
        #[bench::scss_sass_grid(SASS_GRID, CssDialect::Scss)]
        #[bench::scss_bootstrap_functions(BOOTSTRAP_FUNCTIONS, CssDialect::Scss)]
        #[bench::scss_bulma_navbar(BULMA_NAVBAR, CssDialect::Scss)]
        #[bench::less_bootstrap_grid(BOOTSTRAP_GRID, CssDialect::Less)]
        #[bench::less_ant_design_button(ANT_DESIGN_BUTTON, CssDialect::Less)]
        #[bench::less_semantic_ui_dropdown(SEMANTIC_UI_DROPDOWN, CssDialect::Less)]
        pub fn bench_css(source: &str, dialect: CssDialect) -> String {
            let mut options = css::FormatOptions::default();
            options.syntax.dialect = dialect;
            css::format(black_box(source), options).unwrap()
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::swc_next_package(SWC_NEXT_PACKAGE)]
        #[bench::vscode_emmet(VSCODE_EMMET)]
        #[bench::typescript_diagnostics(TYPESCRIPT_DIAGNOSTICS)]
        pub fn bench_json(source: &str) -> String {
            json::format(
                black_box(source),
                json::SourceKind::Json,
                json::FormatOptions::default(),
            )
            .unwrap()
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::biome_tsconfig(BIOME_TSCONFIG)]
        #[bench::vscode_launch(VSCODE_LAUNCH)]
        #[bench::chromium_flag_metadata(CHROMIUM_FLAG_METADATA)]
        pub fn bench_jsonc(source: &str) -> String {
            json::format(
                black_box(source),
                json::SourceKind::Jsonc,
                json::FormatOptions::default(),
            )
            .unwrap()
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::base_introspection(GRAPHQL_BASE_INTROSPECTION)]
        #[bench::supergraph(GRAPHQL_SUPERGRAPH)]
        #[bench::vscode_pull_requests(GRAPHQL_VSCODE_PULL_REQUESTS)]
        pub fn bench_graphql(source: &str) -> String {
            graphql::format(black_box(source), graphql::FormatOptions::default()).unwrap()
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::biome_readme(BIOME_README)]
        #[bench::prettier_options(PRETTIER_OPTIONS)]
        #[bench::nix_changelog(NIX_CHANGELOG)]
        pub fn bench_markdown(source: &str) -> String {
            markdown::format(black_box(source), markdown::FormatOptions::default()).unwrap()
        }
    }

    markup_benchmark! {
        pub fn bench_markup(source: &str, dialect: MarkupDialect) -> String {
            let mut options = markup::FormatOptions::default();
            options.syntax.dialect = dialect;
            markup::format(black_box(source), options).unwrap()
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::ruff_cargo(RUFF_CARGO)]
        #[bench::ruff_pyproject(RUFF_PYPROJECT)]
        #[bench::swc_next_cliff(SWC_NEXT_CLIFF)]
        pub fn bench_toml(source: &str) -> String {
            toml::format(black_box(source), toml::FormatOptions::default()).unwrap()
        }
    }

    workload! {
        #[library_benchmark]
        #[bench::biome_pull_request_js(BIOME_PULL_REQUEST_JS)]
        #[bench::csi_hostpath_plugin(CSI_HOSTPATH_PLUGIN)]
        #[bench::vscode_pr(VSCODE_PR)]
        pub fn bench_yaml(source: &str) -> String {
            yaml::format(black_box(source), yaml::FormatOptions::default()).unwrap()
        }
    }

    group!(
        name = formatter,
        config = LibraryBenchmarkConfig::default()
            .tool(Callgrind::with_args(["--main-stacksize=16777216"])),
        benchmarks = [
            bench_javascript,
            bench_css,
            bench_json,
            bench_jsonc,
            bench_graphql,
            bench_markdown,
            bench_markup,
            bench_toml,
            bench_yaml
        ]
    );
}

use formatter_benches::formatter;

type TransformInput = (
    SemanticAst<'static, &'static mut AstCtx<'static>>,
    TransformerOptions,
);

fn transform_options(filename: &str) -> TransformerOptions {
    TransformerOptions {
        supported: FeatureSet::from_edition(2015).unwrap(),
        decorators: Some(DecoratorOptions::default()),
        filename: Some(filename.to_owned()),
        typescript: Some(TypeScriptOptions::default()),
        jsx: Some(JsxOptions {
            development: true,
            source_self: true,
            display_name: true,
            refresh: Some(ReactRefreshOptions::default()),
            ..JsxOptions::default()
        }),
        ..TransformerOptions::default()
    }
}

fn setup_transform(source: &'static str, filename: &str) -> TransformInput {
    let options = transform_options(filename);
    let mut ast = setup_program(source, Lang::from_path(filename));
    Normalizer::normalize_runtime(&mut ast);
    // Setup owns the leaked context so the binding can borrow it outside timing.
    let ast = Box::leak(Box::new(ast));
    let analyzed = analyze(
        ast,
        AnalyzeOptions {
            check_syntax: SyntaxChecks::all(),
        },
    );
    assert!(analyzed.diagnostics.is_empty());
    (analyzed.semantic, options)
}

workload! {
    #[library_benchmark]
    // Class-heavy JS, real TSX, small JSX, type erasure, and broad modern syntax.
    #[bench::three(setup_transform(THREE, "three-0.138.3.js"))]
    #[bench::excalidraw_app(setup_transform(EXCALIDRAW_APP, "App.tsx"))]
    #[bench::radix_ui_adoption(setup_transform(RADIX_UI_ADOPTION, "RadixUIAdoptionSection.jsx"))]
    #[bench::hono_types(setup_transform(HONO_TYPES, "hono-types.ts"))]
    #[bench::kitchen_sink(setup_transform(KITCHEN_SINK, "kitchen-sink.tsx"))]
    fn bench_transform_v2(input: TransformInput) -> TransformerReturn<'static> {
        let (semantic, options) = black_box(input);
        let result = Transformer::transform(semantic, options);
        // Keep result destruction outside the measured function.
        black_box(result)
    }
}

type TransformEmitInput = (&'static mut AstCtx<'static>, TransformerOptions);

const TRANSFORM_DEFINES: [(&str, &str); 4] = [
    ("__DEV__", "false"),
    ("process.env.NODE_ENV", "\"production\""),
    ("import.meta.url", "\"file:///index.js\""),
    ("typeof window", "\"object\""),
];

fn setup_transform_emit(
    source: &'static str,
    filename: &str,
    format: ModuleFormat,
) -> TransformEmitInput {
    let ast = Box::leak(Box::new(setup_program(source, Lang::from_path(filename))));
    let mut options = transform_options(filename);
    options.module.format = format;
    options.define = Some(DefineOptions::new(TRANSFORM_DEFINES).unwrap());
    let target = ResolvedTarget::from_engines([("chrome", "71")]).unwrap();
    options.polyfill = PolyfillOptions::resolve(
        PolyfillMode::Usage,
        "3.38.0",
        Some(&target),
        false,
        &BTreeMap::new(),
    )
    .unwrap();
    (ast, options)
}

workload! {
    #[library_benchmark]
    #[bench::three(setup_transform_emit(THREE, "three-0.138.3.js", ModuleFormat::CommonJs))]
    #[bench::excalidraw_app(setup_transform_emit(EXCALIDRAW_APP, "App.tsx", ModuleFormat::CommonJs))]
    #[bench::radix_ui_adoption(setup_transform_emit(
        RADIX_UI_ADOPTION,
        "RadixUIAdoptionSection.jsx",
        ModuleFormat::CommonJs,
    ))]
    #[bench::hono_types(setup_transform_emit(HONO_TYPES, "hono-types.ts", ModuleFormat::CommonJs))]
    #[bench::kitchen_sink(setup_transform_emit(
        KITCHEN_SINK,
        "kitchen-sink.tsx",
        ModuleFormat::SystemJs
    ))]
    fn bench_transform_v2_emit(input: TransformEmitInput) -> Vec<Diagnostic> {
        let (ast, options) = black_box(input);
        Normalizer::normalize_runtime(ast);
        let analyzed = analyze(
            ast,
            AnalyzeOptions {
                check_syntax: SyntaxChecks::all(),
            },
        );
        debug_assert!(analyzed.diagnostics.is_empty());
        let diagnostics = Transformer::transform_for_emit(analyzed.semantic, options);
        debug_assert!(diagnostics.is_empty(), "{diagnostics:?}");
        black_box(diagnostics)
    }
}

type TransformV1Input = (&'static mut AstCtx<'static>, TransformerV1Options);

fn setup_transform_v1(source: &'static str, filename: &str) -> TransformV1Input {
    let lang = Lang::from_path(filename);
    let ast = Box::leak(Box::new(setup_program(source, lang)));
    let env = V1EnvConfig {
        target: Some(V1Target::EsVersion(V1EsVersion::Es2015)),
        ..V1EnvConfig::default()
    }
    .to_env_options()
    .unwrap();
    let polyfill = V1PolyfillConfig {
        mode: V1PolyfillMode::Usage,
        corejs: V1Version(3, 38, 0),
        target: Some(V1Target::Engines(BTreeMap::from([(
            V1Engine::Chrome,
            "71".to_owned(),
        )]))),
        proposals: false,
        modules: BTreeMap::new(),
    }
    .to_polyfill_options(None)
    .unwrap();
    let define = V1DefineOptions::new(TRANSFORM_DEFINES).unwrap();
    let options = TransformerV1Options {
        filename: Some(filename.to_owned()),
        decorators: Some(V1DecoratorOptions::default()),
        env,
        typescript: Some(V1TypeScriptOptions::default()),
        jsx: Some(V1JsxOptions {
            runtime: Some(V1JsxRuntime::Automatic),
            development: Some(true),
            refresh: Some(V1ReactRefreshOptions::default()),
            ..V1JsxOptions::default()
        }),
        module: V1ModuleOptions {
            r#type: V1ModuleType::CommonJs,
            ..Default::default()
        },
        polyfill: Some(polyfill),
        define: Some(define),
    };
    (ast, options)
}

workload! {
    #[library_benchmark]
    #[bench::three(setup_transform_v1(THREE, "three-0.138.3.js"))]
    #[bench::excalidraw_app(setup_transform_v1(EXCALIDRAW_APP, "App.tsx"))]
    #[bench::radix_ui_adoption(setup_transform_v1(RADIX_UI_ADOPTION, "RadixUIAdoptionSection.jsx"))]
    #[bench::hono_types(setup_transform_v1(HONO_TYPES, "hono-types.ts"))]
    #[bench::kitchen_sink(setup_transform_v1(KITCHEN_SINK, "kitchen-sink.tsx"))]
    fn bench_transform_v1(input: TransformV1Input) -> TransformerV1Return {
        let (ast, options) = black_box(input);
        let result = TransformerV1::transform(ast, options);
        // Keep result destruction outside the measured function.
        black_box(result)
    }
}

#[inline(never)]
fn benchmark_parse_boundary(parse: ParseReturn<'_>) -> ParseReturn<'_> {
    allocation_boundary!();
    black_box(parse)
}

workload! {
    #[library_benchmark(
        config = LibraryBenchmarkConfig::default().tool(
            Callgrind::with_args(["--dump-before=*benchmark_parse_boundary"]),
        )
    )]
    #[bench::astro_config(ASTRO_CONFIG)]
    #[bench::effect_schema_ast(EFFECT_SCHEMA_AST)]
    #[bench::hono_types(HONO_TYPES)]
    fn bench_type_strip(source: &str) {
        let allocator = Allocator::default();
        let options = Options {
            source_type: SourceType::Module,
            lang: Lang::Ts,
            preserve_parens: true,
            comments: CommentMode::None,
            ..Options::default()
        };
        let parsed = Parser::init(
            &allocator,
            black_box(source),
            black_box(options),
            NoTokenParserConfig,
        )
        .parse();
        let parsed = benchmark_parse_boundary(parsed);
        black_box(strip_types(&parsed.ast));
    }
}

struct VisitCounter<'visit, 'ast> {
    ast: &'visit Ast<'ast>,
    count: usize,
}

impl<'ast> Visit<'ast> for VisitCounter<'_, 'ast> {
    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }

    fn visit_identifier_reference(&mut self, _node: IdentifierReference) {
        self.count += 1;
    }

    fn visit_private_identifier(&mut self, _node: PrivateIdentifier) {
        self.count += 1;
    }

    fn visit_binding_identifier(&mut self, _node: BindingIdentifier) {
        self.count += 1;
    }

    fn visit_identifier_name(&mut self, _node: IdentifierName) {
        self.count += 1;
    }

    fn visit_label_identifier(&mut self, _node: LabelIdentifier) {
        self.count += 1;
    }
}

struct VisitMutCounter<'visit, 'ast> {
    ast: &'visit mut Ast<'ast>,
    count: usize,
}

impl<'ast> VisitMut<'ast> for VisitMutCounter<'_, 'ast> {
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    fn visit_mut_identifier_reference(
        &mut self,
        _node: IdentifierReference,
    ) -> Option<IdentifierReference> {
        self.count += 1;
        None
    }

    fn visit_mut_private_identifier(
        &mut self,
        _node: PrivateIdentifier,
    ) -> Option<PrivateIdentifier> {
        self.count += 1;
        None
    }

    fn visit_mut_binding_identifier(
        &mut self,
        _node: BindingIdentifier,
    ) -> Option<BindingIdentifier> {
        self.count += 1;
        None
    }

    fn visit_mut_identifier_name(&mut self, _node: IdentifierName) -> Option<IdentifierName> {
        self.count += 1;
        None
    }

    fn visit_mut_label_identifier(&mut self, _node: LabelIdentifier) -> Option<LabelIdentifier> {
        self.count += 1;
        None
    }

    fn visit_mut_ts_type_annotation(
        &mut self,
        _node: TsTypeAnnotation,
    ) -> Option<TsTypeAnnotation> {
        self.count += 1;
        None
    }

    fn visit_mut_decorator(&mut self, _node: Decorator) -> Option<Decorator> {
        self.count += 1;
        None
    }
}

struct TraverseCounter {
    count: usize,
}

impl<'ast> Traverse<'ast> for TraverseCounter {
    fn enter_identifier_reference(
        &mut self,
        _node: IdentifierReference,
        _ctx: &mut TraverseCtx<'_, 'ast>,
    ) {
        self.count += 1;
    }

    fn enter_private_identifier(
        &mut self,
        _node: PrivateIdentifier,
        _ctx: &mut TraverseCtx<'_, 'ast>,
    ) {
        self.count += 1;
    }

    fn enter_binding_identifier(
        &mut self,
        _node: BindingIdentifier,
        _ctx: &mut TraverseCtx<'_, 'ast>,
    ) {
        self.count += 1;
    }

    fn enter_identifier_name(&mut self, _node: IdentifierName, _ctx: &mut TraverseCtx<'_, 'ast>) {
        self.count += 1;
    }

    fn enter_label_identifier(&mut self, _node: LabelIdentifier, _ctx: &mut TraverseCtx<'_, 'ast>) {
        self.count += 1;
    }
}

workload! {
    #[library_benchmark]
    #[bench::typescript(setup_program(TYPESCRIPT, Lang::Js))]
    #[bench::cal_com_tsx(setup_program(CAL_COM_TSX, Lang::Tsx))]
    fn bench_visit(ast: AstCtx<'static>) {
        // SAFETY: The traversal only reads handles from this AST.
        let ast = unsafe { ast.ast() };
        let program = ast.root_program();
        let mut counter = VisitCounter { ast, count: 0 };
        program.visit_with(&mut counter);
        black_box(counter.count);
    }
}

workload! {
    #[library_benchmark]
    #[bench::typescript(setup_program(TYPESCRIPT, Lang::Js))]
    #[bench::cal_com_tsx(setup_program(CAL_COM_TSX, Lang::Tsx))]
    fn bench_visit_mut(mut ast: AstCtx<'static>) {
        // SAFETY: The visitor only uses handles from this AST.
        let ast = unsafe { ast.ast_mut() };
        let program = ast.root_program();
        let mut counter = VisitMutCounter { ast, count: 0 };
        program.visit_mut_with(&mut counter);
        black_box(counter.count);
    }
}

workload! {
    #[library_benchmark]
    #[bench::typescript(setup_program(TYPESCRIPT, Lang::Js))]
    #[bench::cal_com_tsx(setup_program(CAL_COM_TSX, Lang::Tsx))]
    fn bench_traverse(ast: AstCtx<'static>) {
        // SAFETY: The traversal only reads handles from this AST.
        let ast = unsafe { ast.ast() };
        let program = ast.root_program();
        let mut counter = TraverseCounter { count: 0 };
        program.traverse_with(&mut counter, &mut TraverseCtx::new(ast, ()));
        black_box(counter.count);
    }
}

group!(
    name = semantic,
    benchmarks = [bench_analyze, bench_syntax_check]
);

group!(name = generator, benchmarks = [bench_generate]);

group!(name = minifier, benchmarks = [bench_minifier]);

group!(
    name = transform,
    benchmarks = [
        bench_transform_v2,
        bench_transform_v2_emit,
        bench_transform_v1
    ]
);

group!(name = type_strip, benchmarks = [bench_type_strip]);

group!(
    name = visit,
    benchmarks = [bench_visit, bench_visit_mut, bench_traverse]
);

suite!(
    config =
        LibraryBenchmarkConfig::default().tool(
            Callgrind::with_args(["--branch-sim=no", "--cache-sim=no",]).format([EventKind::Ir]),
        ),
    library_benchmark_groups = [
        parser, semantic, generator, formatter, minifier, transform, type_strip, visit
    ]
);
