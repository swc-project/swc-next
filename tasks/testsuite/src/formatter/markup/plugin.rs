//! Checked-in whole-file expectations from the Astro and Svelte plugins.
use std::{env, fs, path::Path};

use jwalk::WalkDir;
use swc_next_formatter::markup::Dialect;

use super::configure;
use crate::{
    formatter::{OptionSet, options::take_file_pragma, report_path, snapshot::Results},
    util::{crate_root, read_optional, workspace_root},
};

struct Plugin {
    name: &'static str,
    version: &'static str,
    dialect: Dialect,
}

const ASTRO: Plugin = Plugin {
    name: "prettier-plugin-astro",
    version: "1.1.2",
    dialect: Dialect::Astro,
};
const SVELTE: Plugin = Plugin {
    name: "prettier-plugin-svelte",
    version: "4.2.0",
    dialect: Dialect::Svelte,
};

enum Layout {
    Pairs(&'static str),
    Printer,
}

pub(super) fn run(language: &str) -> Result<Option<String>, String> {
    let (plugin, directory, depth, layout) = match language {
        "astro" => (ASTRO, "test/fixtures", 2, Layout::Pairs("astro")),
        "svelte" => (SVELTE, "test/formatting/samples", 1, Layout::Pairs("html")),
        "svelte-printer" => (SVELTE, "test/printer/samples", 1, Layout::Printer),
        _ => return Err(format!("unknown markup language {language}")),
    };
    let root = crate_root().join("fixtures").join(plugin.name);
    let revision = fixture_revision(&root, plugin.name, plugin.version)?;
    let directory = root.join(directory);
    let filter = env::var("PRETTIER_FILTER").ok().filter(|s| !s.is_empty());
    let mut results = Results::default();
    for entry in WalkDir::new(&directory)
        .min_depth(depth)
        .max_depth(depth)
        .sort(true)
    {
        let entry = entry.map_err(|e| format!("{}: {e}", directory.display()))?;
        let path = entry.path();
        let (input, output, options_path) = match layout {
            // The Svelte printer samples are already formatted. Markdown
            // belongs to another host and *.html.skip is disabled upstream.
            Layout::Printer
                if entry.file_type().is_file()
                    && path.extension().is_some_and(|ext| ext == "html") =>
            {
                let options = path.with_extension("options.json");
                (path, None, options)
            }
            // Astro's diagnostic fixtures are individual files. Both suites
            // keep their document pairs in directories.
            Layout::Pairs(extension)
                if entry.file_type().is_dir()
                    && !path.extension().is_some_and(|ext| ext == "skip")
                    && !path.join("input.md").is_file() =>
            {
                (
                    path.join("input").with_extension(extension),
                    Some(path.join("output").with_extension(extension)),
                    path.join("options.json"),
                )
            }
            _ => continue,
        };
        let id = format!("{language}/{}", report_path(&input, &directory));
        if filter.as_ref().is_some_and(|filter| !id.contains(filter)) {
            continue;
        }
        let mut options = read_optional(&options_path)
            .map_err(|e| format!("{}: {e}", options_path.display()))?
            .map(|text| serde_json::from_str::<OptionSet>(&text))
            .transpose()
            .map_err(|e| format!("{}: {e}", options_path.display()))?
            .unwrap_or_default();
        if let Some(reason) = take_file_pragma(&mut options)
            .or_else(|| exclusion(plugin.dialect, &id, &options_path, &options))
        {
            results.exclude(&id, reason, filter.is_some());
            continue;
        }
        if plugin.dialect == Dialect::Svelte {
            // The runner sets tabWidth before applying the fixture options.
            // expectSyntaxErrors only controls logging of guest diagnostics.
            options.entry("tabWidth".into()).or_insert(4.into());
            options.remove("expectSyntaxErrors");
        }
        let source = read_document(&input)?;
        let expected = output.as_deref().map(read_document).transpose()?;
        let format =
            configure(plugin.dialect, &source, &mut options).map_err(|e| format!("{id}: {e}"))?;
        results.check_output(
            id,
            format(&source),
            expected.as_deref().unwrap_or(&source),
            format,
            false,
            filter.is_some(),
        )?;
    }
    if filter.is_some() {
        return Ok(None);
    }
    let scope = match layout {
        Layout::Printer => "already formatted whole documents",
        Layout::Pairs(_) => "whole-document input/output pairs",
    };
    let reference = format!("{} {}", plugin.name, plugin.version);
    results
        .report_for(language, scope, &reference, &revision)
        .map(Some)
}

fn read_document(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text.replace("\r\n", "\n"))
}

fn exclusion<'a>(
    dialect: Dialect,
    id: &str,
    options_path: &Path,
    options: &'a OptionSet,
) -> Option<&'a str> {
    // Astro supplies cursorOffset in its test driver, outside options.json.
    if dialect == Dialect::Astro && id.contains("cursor") {
        return Some("cursor request");
    }
    if options_path.with_extension("js").is_file() {
        return Some("custom plugin");
    }
    // Keep plugin-specific options visible until the native formatter can
    // honor them. Unknown common options still fail during configuration.
    options
        .keys()
        .map(String::as_str)
        .find(|key| key.starts_with("astro") || key.starts_with("svelte"))
}

fn fixture_revision(root: &Path, package: &str, version: &str) -> Result<String, String> {
    let path = root.join("package.json");
    let manifest: serde_json::Value = serde_json::from_str(&read_document(&path)?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if manifest["name"] != package || manifest["version"] != version {
        return Err(format!(
            "expected {package} {version} in {}",
            path.display()
        ));
    }
    let path = workspace_root()
        .map_err(|e| e.to_string())?
        .join("scripts/fixture-revisions.txt");
    let pins = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    pins.lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != package {
                return None;
            }
            fields.nth(1)
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("missing {package} revision in {}", path.display()))
}
