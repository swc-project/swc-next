//! Differential fuzzer for the ECMAScript minifier.
//!
//! See the README for usage.

mod config;
mod fuzz;
mod generate;
mod node;
mod oracle;
mod reduce;
mod rng;
mod store;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use swc_next_ecma_ast::SourceType;

use crate::{
    fuzz::{Limits, Source, corpus_source_type},
    store::Store,
};

#[derive(Parser)]
#[command(about = "Differential fuzzer for the ECMAScript minifier")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check generated programs or corpus files and store reduced findings.
    Run {
        /// First generator seed. Defaults to the current time.
        #[arg(long)]
        seed: Option<u64>,
        /// Maximum number of programs.
        #[arg(long)]
        count: Option<u64>,
        /// Maximum run time in seconds.
        #[arg(long)]
        duration: Option<u64>,
        /// Worker threads. Defaults to the number of CPUs.
        #[arg(long)]
        jobs: Option<usize>,
        /// Output directory for findings.
        #[arg(long, default_value = "target/minifier-fuzz")]
        out: PathBuf,
        /// Cases to keep in each bucket.
        #[arg(long, default_value_t = 3)]
        max_shapes: usize,
        /// Check the `.js` and `.mjs` files in this directory (recursively)
        /// instead of generated programs.
        #[arg(long)]
        corpus: Option<PathBuf>,
    },
    /// Print the program for a seed.
    Gen { seed: u64 },
    /// Check one file with the configuration in an `options.json` file, or
    /// with the standard configurations.
    Check {
        file: PathBuf,
        /// A fixture `options.json` file. Defaults to the `options.json` next
        /// to the file when it exists.
        #[arg(long)]
        options: Option<PathBuf>,
        /// Also report whether Node.js reproduces a behavior difference.
        #[arg(long)]
        node: bool,
    },
    /// Reduce one file that fails with the configuration in an
    /// `options.json` file, and print the result.
    Reduce {
        file: PathBuf,
        #[arg(long)]
        options: Option<PathBuf>,
        /// Keep only reductions whose behavior difference Node.js reproduces.
        #[arg(long)]
        node: bool,
    },
    /// Run the original and minified program of a stored case in Node.js and
    /// write `node.json`.
    Confirm {
        /// Case directories.
        cases: Vec<PathBuf>,
    },
}

fn main() -> Result<()> {
    oracle::install_panic_hook();
    match Cli::parse().command {
        Command::Run {
            seed,
            count,
            duration,
            jobs,
            out,
            max_shapes,
            corpus,
        } => {
            let source = match corpus {
                Some(directory) => {
                    let mut files = Vec::new();
                    collect_js(&directory, &mut files)?;
                    files.sort();
                    eprintln!("corpus: {} files", files.len());
                    Source::Corpus(files)
                }
                None => {
                    let seed = seed.unwrap_or_else(|| {
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map_or(0, |time| time.as_secs() << 20)
                    });
                    eprintln!("first seed: {seed}");
                    Source::Generator { seed }
                }
            };
            let jobs = jobs.unwrap_or_else(|| {
                std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
            });
            let store = Store::open(&out, max_shapes)?;
            let limits = Limits {
                count,
                duration: duration.map(Duration::from_secs),
            };
            fuzz::run(source, limits, jobs, &store)
        }
        Command::Gen { seed } => {
            let program = generate::generate(seed);
            if program.source_type == SourceType::Module {
                eprintln!("(module)");
            }
            print!("{}", program.code);
            Ok(())
        }
        Command::Check {
            file,
            options,
            node,
        } => {
            let node = node_runner(node)?;
            let source = fs::read_to_string(&file)?;
            let (source_type, configs) = match load_options(&file, options.as_deref())? {
                Some((source_type, config)) => (source_type, vec![config]),
                None => (corpus_source_type(&file), standard_configs()),
            };
            let results = fuzz::check_file(&source, source_type, &configs, node.as_ref())?;
            let results: Vec<Value> = results
                .into_iter()
                .map(|(config, result)| json!({ "config": config, "outcome": result }))
                .collect();
            println!("{}", serde_json::to_string_pretty(&results)?);
            Ok(())
        }
        Command::Reduce {
            file,
            options,
            node,
        } => {
            let node = node_runner(node)?;
            let source = fs::read_to_string(&file)?;
            let (source_type, config) = load_options(&file, options.as_deref())?
                .unwrap_or_else(|| (corpus_source_type(&file), json!({})));
            let reduced = fuzz::reduce_file(&source, source_type, &config, node.as_ref())?;
            print!("{reduced}");
            Ok(())
        }
        Command::Confirm { cases } => {
            for case in cases {
                let (source_type, _) = load_options(&case.join("input.js"), None)?
                    .context("the case has no options.json")?;
                let confirmation = node::confirm(&case, source_type)?;
                println!(
                    "{}: {}",
                    case.display(),
                    if confirmation.reproduces {
                        "reproduces in Node.js"
                    } else {
                        "does not reproduce in Node.js"
                    }
                );
            }
            Ok(())
        }
    }
}

/// A Node.js runner in a temporary directory when `enabled`.
fn node_runner(enabled: bool) -> Result<Option<node::NodeRunner>> {
    if !enabled {
        return Ok(None);
    }
    let work = std::env::temp_dir().join(format!("minifier-fuzz-node-{}", std::process::id()));
    node::NodeRunner::new(&work)?
        .context("Node.js is not available")
        .map(Some)
}

/// Configurations for `check` without an `options.json` file.
fn standard_configs() -> Vec<Value> {
    vec![
        json!({}),
        json!({ "compress": { "topLevel": true }, "mangle": { "topLevel": true } }),
        json!({ "mangle": false }),
        json!({ "compress": false }),
    ]
}

/// Reads a fixture `options.json`: the explicit path, or the file next to
/// `file`.
fn load_options(file: &Path, explicit: Option<&Path>) -> Result<Option<(SourceType, Value)>> {
    let path = match explicit {
        Some(path) => path.to_owned(),
        None => {
            let path = file.with_file_name("options.json");
            if !path.exists() {
                return Ok(None);
            }
            path
        }
    };
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let options: Value =
        serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    let source_type = if options["source_type"] == json!("module") {
        SourceType::Module
    } else {
        SourceType::Script
    };
    let minify = options.get("minify").cloned().unwrap_or_else(|| json!({}));
    Ok(Some((source_type, minify)))
}

fn collect_js(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory).with_context(|| format!("read {}", directory.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            collect_js(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "js" || extension == "mjs")
        {
            files.push(path);
        }
    }
    Ok(())
}
