use std::{
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, ValueEnum};
use swc_next_ecma_ast::{Lang, Severity, SourceType};
use swc_next_ecma_parser::Options as ParserOptions;
use swc_next_formatter::{css, graphql, js, json, markdown, markup, toml, yaml};
use tempfile::NamedTempFile;

#[derive(Parser)]
#[command(
    about = "Format JavaScript, JSX, TypeScript, TSX, JSON, JSONC, CSS, SCSS, Less, GraphQL, Markdown, MDX, HTML, Vue, Angular, Astro, Svelte, XML, TOML or YAML"
)]
struct Args {
    /// Files to format. With no files, read stdin.
    #[arg(required_unless_present_any = ["stdin_filepath", "parser"])]
    files: Vec<PathBuf>,

    /// Infer the parser and source type for stdin from this path.
    #[arg(long, conflicts_with = "files")]
    stdin_filepath: Option<PathBuf>,

    /// Override the parser inferred from the input path.
    #[arg(long, value_enum)]
    parser: Option<InputParser>,

    /// Sort package.json fields, dependencies and export conditions.
    #[arg(long)]
    sort_package_json: bool,

    /// Report inputs that would change.
    #[arg(long, conflicts_with = "write")]
    check: bool,

    /// Replace each file whose formatting changes.
    #[arg(long, requires = "files")]
    write: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum InputParser {
    #[value(alias = "javascript")]
    Js,
    Jsx,
    #[value(alias = "typescript")]
    Ts,
    Tsx,
    Dts,
    #[value(alias = "wxss")]
    Css,
    #[value(name = "postcss", alias = "pcss")]
    PostCss,
    Scss,
    Less,
    #[value(alias = "gql")]
    Graphql,
    Json,
    Jsonc,
    JsonStringify,
    #[value(alias = "md")]
    Markdown,
    Mdx,
    Html,
    Vue,
    Angular,
    Astro,
    Svelte,
    Xml,
    Toml,
    #[value(alias = "yml")]
    Yaml,
}

enum InputFormat {
    Ecma(ParserOptions),
    Css(css::Dialect),
    Graphql,
    Json(json::SourceKind),
    Markdown(markdown::Dialect),
    Markup(markup::Dialect),
    Toml,
    Yaml,
}

impl InputFormat {
    fn resolve(path: Option<&Path>, parser: Option<InputParser>) -> Result<Self> {
        if parser.is_none()
            && let Some(dialect) = path.and_then(markup::Dialect::from_path)
        {
            return Ok(Self::Markup(dialect));
        }
        let json_kind = path.and_then(json::SourceKind::from_path);
        if let (None, Some(kind)) = (parser, json_kind) {
            return Ok(Self::Json(kind));
        }
        let mut filename = path
            .and_then(Path::file_name)
            .map(|filename| filename.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Preserve TypeScript's case-sensitive `.d.` marker in the stem.
        if let Some(dot) = filename.rfind('.') {
            filename[dot..].make_ascii_lowercase();
        }
        let extension = Path::new(&filename).extension().and_then(OsStr::to_str);
        if parser.is_none()
            && let Some(dialect) = extension.and_then(css::Dialect::from_extension)
        {
            return Ok(Self::Css(dialect));
        }
        let lang = match (parser, extension) {
            (Some(InputParser::Html), _) => return Ok(Self::Markup(markup::Dialect::Html)),
            (Some(InputParser::Vue), _) => return Ok(Self::Markup(markup::Dialect::Vue)),
            (Some(InputParser::Angular), _) => return Ok(Self::Markup(markup::Dialect::Angular)),
            (Some(InputParser::Astro), _) => return Ok(Self::Markup(markup::Dialect::Astro)),
            (Some(InputParser::Svelte), _) => return Ok(Self::Markup(markup::Dialect::Svelte)),
            (Some(InputParser::Xml), _) => return Ok(Self::Markup(markup::Dialect::Xml)),
            (Some(InputParser::Css), _) => return Ok(Self::Css(css::Dialect::Css)),
            (Some(InputParser::PostCss), _) => return Ok(Self::Css(css::Dialect::PostCss)),
            (Some(InputParser::Scss), _) => return Ok(Self::Css(css::Dialect::Scss)),
            (Some(InputParser::Less), _) => return Ok(Self::Css(css::Dialect::Less)),
            (Some(InputParser::Graphql), _) | (None, Some("graphql" | "gql" | "graphqls")) => {
                return Ok(Self::Graphql);
            }
            (Some(InputParser::Json), _) => return Ok(Self::Json(json::SourceKind::Json)),
            (Some(InputParser::Jsonc), _) => {
                return Ok(Self::Json(json::SourceKind::Jsonc));
            }
            (Some(InputParser::JsonStringify), _) => {
                return Ok(Self::Json(match json_kind {
                    Some(json::SourceKind::PackageJson) => json::SourceKind::PackageJson,
                    _ => json::SourceKind::JsonStringify,
                }));
            }
            (Some(InputParser::Toml), _) | (None, Some("toml")) => return Ok(Self::Toml),
            (Some(InputParser::Yaml), _) | (None, Some("yaml" | "yml")) => return Ok(Self::Yaml),
            (Some(InputParser::Mdx), _) | (None, Some("mdx")) => {
                return Ok(Self::Markdown(markdown::Dialect::Mdx));
            }
            (Some(InputParser::Markdown), _)
            | (
                None,
                Some("md" | "markdown" | "mdown" | "mdwn" | "mkd" | "mkdn" | "mkdown" | "ronn"),
            ) => {
                return Ok(Self::Markdown(markdown::Dialect::Markdown));
            }
            (Some(InputParser::Js | InputParser::Jsx), _)
            | (None, Some("js" | "jsx" | "mjs" | "cjs")) => Lang::Jsx,
            (Some(InputParser::Ts) | None, Some("ts" | "mts" | "cts")) => {
                Lang::from_path(&filename)
            }
            (Some(InputParser::Ts), _) => Lang::Ts,
            (Some(InputParser::Tsx), _) | (None, Some("tsx")) => Lang::Tsx,
            (Some(InputParser::Dts), _) => Lang::Dts,
            (None, _) => bail!("cannot infer a parser from this path. Specify --parser"),
        };
        Ok(Self::Ecma(ParserOptions {
            lang,
            source_type: SourceType::from_path(&filename),
            ..Default::default()
        }))
    }

    fn format(self, source: &str, args: &Args) -> Result<String> {
        match self {
            Self::Ecma(options) => {
                js::format(source, options, js::FormatOptions::prettier()).map_err(format_error)
            }
            Self::Json(kind) => {
                let mut options = json::FormatOptions::default();
                options.syntax.sort_package_json = args.sort_package_json;
                Ok(json::format(source, kind, options)?)
            }
            Self::Markdown(dialect) => {
                let mut options = markdown::FormatOptions::default();
                options.syntax.dialect = dialect;
                Ok(markdown::format(source, options)?)
            }
            Self::Markup(dialect) => {
                let mut options = markup::FormatOptions::default();
                options.syntax.dialect = dialect;
                Ok(markup::format(source, options)?)
            }
            Self::Css(dialect) => {
                let mut options = css::FormatOptions::default();
                options.syntax.dialect = dialect;
                Ok(css::format(source, options)?)
            }
            Self::Graphql => Ok(graphql::format(source, Default::default())?),
            Self::Toml => Ok(toml::format(source, Default::default())?),
            Self::Yaml => Ok(yaml::format(source, Default::default())?),
        }
    }
}

#[derive(Clone, Copy)]
enum Input<'a> {
    File(&'a Path),
    Stdin(Option<&'a Path>),
}

impl<'a> Input<'a> {
    fn path(self) -> Option<&'a Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Stdin(path) => path,
        }
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let mut stdout = io::stdout().lock();
    let mut status = 0;
    if args.files.is_empty() {
        status = run_input(
            Input::Stdin(args.stdin_filepath.as_deref()),
            &args,
            &mut stdout,
        );
    } else {
        for path in &args.files {
            status = status.max(run_input(Input::File(path), &args, &mut stdout));
        }
    }
    if let Err(error) = stdout.flush() {
        eprintln!("stdout: {error}");
        return ExitCode::from(2);
    }
    ExitCode::from(status)
}

fn run_input(input: Input<'_>, args: &Args, stdout: &mut impl Write) -> u8 {
    let label = input
        .path()
        .unwrap_or_else(|| Path::new("<stdin>"))
        .display();
    match format_input(input, args, stdout) {
        Ok(true) => {
            eprintln!("{label} needs formatting");
            1
        }
        Ok(false) => 0,
        Err(error) => {
            eprintln!("{label}: {error:#}");
            2
        }
    }
}

fn format_input(input: Input<'_>, args: &Args, stdout: &mut impl Write) -> Result<bool> {
    let format = InputFormat::resolve(input.path(), args.parser)?;
    let source = match input {
        Input::File(path) => fs::read_to_string(path).context("read file")?,
        Input::Stdin(_) => io::read_to_string(io::stdin().lock()).context("read stdin")?,
    };
    let output = format.format(&source, args)?;
    if args.check {
        return Ok(source != output);
    }
    if args.write {
        let Input::File(path) = input else {
            bail!("--write requires a file path");
        };
        if source != output {
            replace_file(path, output.as_bytes())?;
        }
    } else {
        stdout
            .write_all(output.as_bytes())
            .context("write stdout")?;
    }
    Ok(false)
}

fn replace_file(path: &Path, output: &[u8]) -> Result<()> {
    let path = path.canonicalize().context("resolve input path")?;
    let permissions = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .context("open input for writing")?
        .metadata()
        .context("read input metadata")?
        .permissions();
    let directory = path.parent().context("find the input directory")?;
    let mut temporary = NamedTempFile::new_in(directory).context("create temporary output")?;
    temporary
        .write_all(output)
        .context("write temporary output")?;
    temporary
        .as_file()
        .set_permissions(permissions)
        .context("preserve file permissions")?;
    temporary.persist(path).context("replace input file")?;
    Ok(())
}

fn format_error(error: js::FormatError) -> anyhow::Error {
    if let js::FormatErrorKind::Parse(diagnostics) = error.kind()
        && let Some(first) = diagnostics
            .iter()
            .find(|entry| entry.severity == Severity::Error)
    {
        return anyhow!(
            "{} at {}..{}",
            first.message,
            first.span.start,
            first.span.end
        );
    }
    error.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_dialects() {
        fn dialect(path: &str, parser: Option<InputParser>) -> (Lang, SourceType) {
            let InputFormat::Ecma(options) =
                InputFormat::resolve(Some(Path::new(path)), parser).unwrap()
            else {
                panic!("expected a script")
            };
            (options.lang, options.source_type)
        }

        for parser in [None, Some(InputParser::Ts)] {
            assert_eq!(dialect("Widget.D.test.ts", parser).0, Lang::Ts);
            assert_eq!(dialect("Widget.d.test.ts", parser).0, Lang::Dts);
            assert_eq!(
                dialect("Widget.D.MTS", parser),
                (Lang::Mts, SourceType::Module)
            );
            assert_eq!(
                dialect("Widget.D.CTS", parser),
                (Lang::Cts, SourceType::CommonJs)
            );
        }
    }

    #[test]
    fn stylesheet_dialects() {
        fn dialect(path: &str, parser: Option<InputParser>) -> css::Dialect {
            let InputFormat::Css(dialect) =
                InputFormat::resolve(Some(Path::new(path)), parser).unwrap()
            else {
                panic!("expected a stylesheet")
            };
            dialect
        }

        for extension in ["css", "wxss"] {
            let path = format!("style.{extension}");
            assert_eq!(dialect(&path, None), css::Dialect::Css);

            let args = Args::parse_from(["format", "--parser", extension]);
            assert_eq!(dialect("style.less", args.parser), css::Dialect::Css);
        }

        for extension in ["pcss", "postcss"] {
            let path = format!("style.{extension}");
            assert_eq!(dialect(&path, None), css::Dialect::PostCss);

            let args = Args::parse_from(["format", "--parser", extension]);
            assert_eq!(dialect("style.less", args.parser), css::Dialect::PostCss);
        }

        assert_eq!(dialect("index.SCSS", None), css::Dialect::Scss);
        assert_eq!(dialect("index.less", None), css::Dialect::Less);
        assert_eq!(
            dialect("index.css", Some(InputParser::Scss)),
            css::Dialect::Scss
        );
        assert_eq!(
            dialect("index.scss", Some(InputParser::Less)),
            css::Dialect::Less
        );
        assert!(InputFormat::resolve(Some(Path::new("index.sass")), None).is_err());
        assert!(Args::try_parse_from(["format", "--parser", "sass"]).is_err());
    }

    #[test]
    fn css_files() {
        let dir = tempfile::tempdir().unwrap();
        for file in ["style.css", "style.scss", "style.less"] {
            let path = dir.path().join(file);
            let input = Input::File(&path);
            let print = Args::parse_from(["format", file]);
            let write = Args::parse_from(["format", "--write", file]);
            let check = Args::parse_from(["format", "--check", file]);
            let mut stdout = Vec::new();

            let source = "a{color:red}\n@media (";
            fs::write(&path, source).unwrap();
            assert_eq!(run_input(input, &print, &mut stdout), 2);
            assert_eq!(run_input(input, &write, &mut stdout), 2);
            assert!(stdout.is_empty());
            assert_eq!(fs::read_to_string(&path).unwrap(), source);

            fs::write(&path, "a{color:red}").unwrap();
            assert_eq!(run_input(input, &check, &mut stdout), 1);
            assert_eq!(run_input(input, &write, &mut stdout), 0);
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                "a {\n  color: red;\n}\n"
            );
            assert_eq!(run_input(input, &check, &mut stdout), 0);
        }
    }
}
