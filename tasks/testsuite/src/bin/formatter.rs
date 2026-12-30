use std::{fs, process::ExitCode};

use clap::Parser;
use testsuite::{
    formatter::{
        ConformanceOutput, JAVASCRIPT, TYPESCRIPT, run_conformance, run_graphql_conformance,
        run_json_conformance, run_markdown_conformance, run_markup_conformance,
        run_toml_conformance, run_yaml_conformance,
    },
    util::crate_root,
};

#[derive(Default, PartialEq, Eq, Parser)]
#[command(about = "Compare SWC formatter output with Prettier snapshots")]
struct Args {
    /// Run the CSS conformance suite.
    #[arg(long)]
    css: bool,
    /// Run the SCSS conformance suite.
    #[arg(long)]
    scss: bool,
    /// Run the Less conformance suite.
    #[arg(long)]
    less: bool,
    /// Run the GraphQL conformance suite.
    #[arg(long)]
    graphql: bool,
    /// Run the JSON, JSONC and JSON.stringify conformance suites.
    #[arg(long)]
    json: bool,
    /// Run the Markdown suite, including MDX.
    #[arg(long, alias = "markdown-prettier-fences")]
    markdown: bool,
    /// Run the HTML, Vue, Angular, Astro and Svelte suites together.
    #[arg(long)]
    markup: bool,
    #[arg(long)]
    html: bool,
    #[arg(long)]
    vue: bool,
    #[arg(long)]
    angular: bool,
    /// Compare whole documents with prettier-plugin-astro.
    #[arg(long)]
    astro: bool,
    /// Run both the formatting and printer suites from prettier-plugin-svelte.
    #[arg(long)]
    svelte: bool,
    /// Compare whole documents with prettier-plugin-toml.
    #[arg(long)]
    toml: bool,
    /// Run the YAML conformance suite.
    #[arg(long)]
    yaml: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let all = args == Args::default();
    let mut failed = false;
    if all {
        for config in [JAVASCRIPT, TYPESCRIPT] {
            println!("Running Prettier conformance for {}...", config.language);
            failed |= update_snapshot(config.language, run_conformance(config));
        }
    }
    for (enabled, language) in [(args.css, "css"), (args.scss, "scss"), (args.less, "less")] {
        if all || enabled {
            failed |= update_snapshot(language, ConformanceOutput::stylesheet(language));
        }
    }
    if all || args.graphql {
        failed |= update_report("graphql", run_graphql_conformance());
    }
    if all || args.json {
        failed |= update_json_snapshots();
    }
    if all || args.markdown {
        failed |= update_report("markdown", run_markdown_conformance());
    }
    for (enabled, language) in [
        (args.html, "html"),
        (args.vue, "vue"),
        (args.angular, "angular"),
        (args.astro, "astro"),
        (args.svelte, "svelte"),
        (args.svelte, "svelte-printer"),
    ] {
        if all || args.markup || enabled {
            failed |= update_report(language, run_markup_conformance(language));
        }
    }
    if all || args.toml {
        failed |= update_report("toml", run_toml_conformance());
    }
    if all || args.yaml {
        failed |= update_report("yaml", run_yaml_conformance());
    }
    ExitCode::from(u8::from(failed))
}

fn update_json_snapshots() -> bool {
    let reports = match run_json_conformance() {
        Ok(reports) => reports,
        Err(error) => {
            eprintln!("{error}");
            return true;
        }
    };
    let mut failed = false;
    for (language, report) in reports {
        failed |= write_report(language, report);
    }
    failed
}

fn update_report(language: &str, result: Result<Option<String>, String>) -> bool {
    match result {
        Ok(Some(report)) => write_report(language, report),
        Ok(None) => false,
        Err(error) => {
            eprintln!("{error}");
            true
        }
    }
}

fn update_snapshot(language: &str, output: ConformanceOutput) -> bool {
    let mut failed = !output.structural_errors.is_empty();
    for error in output.structural_errors {
        eprintln!("{error}");
    }

    if let Some(report) = output.report {
        failed |= write_report(language, report);
    }
    failed
}

fn write_report(language: &str, report: String) -> bool {
    let snapshot_path = crate_root()
        .join("snapshots")
        .join(format!("formatter_prettier_{language}.snap"));
    if let Err(error) = fs::write(&snapshot_path, report) {
        eprintln!("write {}: {error}", snapshot_path.display());
        return true;
    }
    println!("Updated {}", snapshot_path.display());
    false
}
