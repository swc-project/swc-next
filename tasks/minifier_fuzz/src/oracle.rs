//! Differential oracle: runs a program before and after minification in
//! Node.js and compares the console output and the thrown error type.
//!
//! Error messages are not compared because they contain binding names that
//! mangling changes.

use std::{
    any::Any,
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, Severity, SourceType};
use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, generate};
use swc_next_ecma_minifier::{Minifier, MinifierOptions};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};

use crate::{
    config::minifier_options,
    engine::{self, Outcome},
};

/// Time limit for the original program. Programs that run longer are skipped.
const ORIGINAL_TIMEOUT: Duration = Duration::from_millis(500);
/// Time limit for minified programs. A longer limit keeps slow but correct
/// output from being reported as a hang.
const MINIFIED_TIMEOUT: Duration = Duration::from_secs(3);

/// Observable behavior of one program run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Behavior {
    Completed { stdout: String },
    Threw { stdout: String, error: String },
    Timeout,
}

/// A minifier defect.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Finding {
    /// The minifier panicked.
    Panic { message: String },
    /// The minified code does not parse, has an early error, or V8 rejects
    /// it.
    InvalidOutput { error: String, output: String },
    /// The minified code behaves differently.
    Mismatch {
        expected: Behavior,
        actual: Behavior,
        output: String,
    },
    /// Minifying the output again without mangling changes the behavior.
    Unstable {
        expected: Behavior,
        actual: Behavior,
        output: String,
    },
}

impl Finding {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Panic { .. } => "panic",
            Self::InvalidOutput { .. } => "invalid_output",
            Self::Mismatch { .. } => "mismatch",
            Self::Unstable { .. } => "unstable",
        }
    }
}

/// Why a program or configuration cannot be checked.
#[derive(Debug)]
pub enum Skip {
    /// The input does not parse, has an early error, or V8 rejects it.
    InvalidInput(String),
    /// The original program times out, overflows the stack, or imports a
    /// module, or Node.js failed.
    Unsuitable(&'static str),
    /// The original program prints different output on each run.
    Nondeterministic,
}

impl Skip {
    pub fn reason(&self) -> String {
        match self {
            Self::InvalidInput(error) => format!("invalid input: {error}"),
            Self::Unsuitable(reason) => format!("unsuitable original program: {reason}"),
            Self::Nondeterministic => "nondeterministic original program".to_owned(),
        }
    }
}

/// A program and its original behavior.
pub struct Subject<'s> {
    pub source: &'s str,
    pub source_type: SourceType,
    pub behavior: Behavior,
}

impl<'s> Subject<'s> {
    /// Checks the input and runs the original program.
    pub fn new(source: &'s str, source_type: SourceType) -> Result<Self, Skip> {
        check_input(source, source_type)?;
        let behavior = match run(source, source_type, ORIGINAL_TIMEOUT)? {
            Run::Behavior(Behavior::Timeout) => return Err(Skip::Unsuitable("timeout")),
            Run::Behavior(behavior) => behavior,
            Run::Rejected(error) => return Err(Skip::InvalidInput(error)),
        };
        // Function and class source text changes with minification.
        let stdout = match &behavior {
            Behavior::Completed { stdout } | Behavior::Threw { stdout, .. } => stdout,
            Behavior::Timeout => unreachable!(),
        };
        if stdout.contains("function") || stdout.contains("=>") || stdout.contains("class ") {
            return Err(Skip::Unsuitable("prints source text"));
        }
        Ok(Self {
            source,
            source_type,
            behavior,
        })
    }

    /// Minifies with `minify` (the `minify` value of a fixture
    /// `options.json`) and compares the behavior.
    pub fn check(&self, minify: &Value) -> Result<Option<Finding>, Skip> {
        let options =
            minifier_options(minify).map_err(|error| Skip::InvalidInput(format!("{error:#}")))?;
        let output = match minify_source(self.source, self.source_type, options.clone()) {
            Ok(output) => output,
            Err(MinifyError::Panic(message)) => return Ok(Some(Finding::Panic { message })),
            Err(MinifyError::Input(error)) => return Err(Skip::InvalidInput(error)),
        };
        if let Err(error) = check_input(&output, self.source_type) {
            let error = match error {
                Skip::InvalidInput(error) => error,
                other => other.reason(),
            };
            return Ok(Some(Finding::InvalidOutput { error, output }));
        }
        let actual = match run(&output, self.source_type, MINIFIED_TIMEOUT)? {
            Run::Behavior(actual) => actual,
            Run::Rejected(error) => return Ok(Some(Finding::InvalidOutput { error, output })),
        };
        if actual != self.behavior {
            self.ensure_deterministic()?;
            return Ok(Some(Finding::Mismatch {
                expected: self.behavior.clone(),
                actual,
                output,
            }));
        }

        // Compression must keep the behavior when it runs again on its own
        // output.
        let repeat = MinifierOptions {
            mangle: None,
            ..options
        };
        let second = match minify_source(&output, self.source_type, repeat) {
            Ok(second) => second,
            Err(MinifyError::Panic(message)) => return Ok(Some(Finding::Panic { message })),
            Err(MinifyError::Input(error)) => {
                return Ok(Some(Finding::InvalidOutput { error, output }));
            }
        };
        if second == output {
            return Ok(None);
        }
        if let Err(error) = check_input(&second, self.source_type) {
            let error = match error {
                Skip::InvalidInput(error) => error,
                other => other.reason(),
            };
            return Ok(Some(Finding::InvalidOutput {
                error,
                output: second,
            }));
        }
        let actual = match run(&second, self.source_type, MINIFIED_TIMEOUT)? {
            Run::Behavior(actual) => actual,
            Run::Rejected(error) => {
                return Ok(Some(Finding::InvalidOutput {
                    error,
                    output: second,
                }));
            }
        };
        if actual != self.behavior {
            self.ensure_deterministic()?;
            return Ok(Some(Finding::Unstable {
                expected: self.behavior.clone(),
                actual,
                output: second,
            }));
        }
        Ok(None)
    }

    fn ensure_deterministic(&self) -> Result<(), Skip> {
        if run(self.source, self.source_type, ORIGINAL_TIMEOUT)?
            == Run::Behavior(self.behavior.clone())
        {
            Ok(())
        } else {
            Err(Skip::Nondeterministic)
        }
    }
}

#[derive(PartialEq, Eq)]
enum Run {
    Behavior(Behavior),
    /// V8 rejects the source with an early error.
    Rejected(String),
}

fn run(source: &str, source_type: SourceType, timeout: Duration) -> Result<Run, Skip> {
    let outcome = engine::run(source, source_type, timeout)
        .map_err(|_| Skip::Unsuitable("Node.js is not available"))?;
    Ok(Run::Behavior(match outcome {
        Outcome::Completed { stdout } => Behavior::Completed {
            stdout: hide_error_messages(&stdout),
        },
        Outcome::Threw {
            stdout,
            error,
            message,
        } => {
            if message.contains("call stack") || message.contains("out of memory") {
                return Err(Skip::Unsuitable("resource limit"));
            }
            Behavior::Threw {
                stdout: hide_error_messages(&stdout),
                error: error_name((!error.is_empty()).then_some(error)),
            }
        }
        Outcome::Timeout => Behavior::Timeout,
        Outcome::Rejected { message } => return Ok(Run::Rejected(format!("V8: {message}"))),
        Outcome::Unsupported { .. } => return Err(Skip::Unsuitable("unsupported by the runner")),
    }))
}

/// The name of a thrown value's constructor for built-in errors, `other` for
/// other objects (class names change with mangling), and `unknown` for
/// primitives.
pub fn error_name(constructor: Option<String>) -> String {
    const BUILTIN: &[&str] = &[
        "Error",
        "AggregateError",
        "EvalError",
        "RangeError",
        "ReferenceError",
        "SyntaxError",
        "TypeError",
        "URIError",
    ];
    match constructor {
        Some(name) if BUILTIN.contains(&name.as_str()) => name,
        Some(_) => "other".to_owned(),
        None => "unknown".to_owned(),
    }
}

/// Removes the message from printed errors (`TypeError: x is not a
/// function` becomes `TypeError`), because messages contain binding names
/// that mangling changes. The rest of the line is removed too.
pub fn hide_error_messages(stdout: &str) -> String {
    let mut normalized = String::with_capacity(stdout.len());
    for line in stdout.split_inclusive('\n') {
        match line.find("Error: ") {
            Some(index) => {
                normalized.push_str(&line[..index + "Error".len()]);
                if line.ends_with('\n') {
                    normalized.push('\n');
                }
            }
            None => normalized.push_str(line),
        }
    }
    normalized
}

fn parser_options(source_type: SourceType) -> ParserOptions {
    ParserOptions {
        source_type,
        lang: Lang::Js,
        preserve_parens: false,
        comments: CommentMode::Annotations,
        ..ParserOptions::default()
    }
}

/// Parses `source` and runs all early-error checks.
pub fn parse<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    source_type: SourceType,
) -> Result<AstCtx<'a>, String> {
    let parsed = Parser::init(
        allocator,
        source,
        parser_options(source_type),
        NoTokenParserConfig,
    )
    .parse();
    if let Some(error) = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Err(format!("parser: {}", error.message));
    }
    let analysis = analyze(
        &parsed.ast,
        AnalyzeOptions {
            check_syntax: SyntaxChecks::all(),
        },
    );
    if let Some(error) = analysis
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Err(format!("semantic: {}", error.message));
    }
    drop(analysis);
    Ok(parsed.ast)
}

fn check_input(source: &str, source_type: SourceType) -> Result<(), Skip> {
    let allocator = Allocator::new();
    parse(&allocator, source, source_type)
        .map(drop)
        .map_err(Skip::InvalidInput)
}

/// Prints `source` in a readable format, or returns `None` when it does not
/// parse.
pub fn pretty(source: &str, source_type: SourceType) -> Option<String> {
    let allocator = Allocator::new();
    let ast = parse(&allocator, source, source_type).ok()?;
    Some(generate(&ast, GeneratorOptions::default()).code)
}

enum MinifyError {
    Input(String),
    Panic(String),
}

thread_local! {
    static PANIC_MESSAGE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Replaces the panic hook so that a minifier panic records its message and
/// location instead of printing them.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|location| format!(" at {}:{}", location.file(), location.line()))
            .unwrap_or_default();
        let message = panic_text(info.payload());
        PANIC_MESSAGE.with(|cell| *cell.borrow_mut() = Some(format!("{message}{location}")));
    }));
}

fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown panic".to_owned()
    }
}

fn minify_source(
    source: &str,
    source_type: SourceType,
    options: MinifierOptions,
) -> Result<String, MinifyError> {
    let allocator = Allocator::new();
    let mut ast = parse(&allocator, source, source_type).map_err(MinifyError::Input)?;
    PANIC_MESSAGE.with(|cell| cell.borrow_mut().take());
    let result = catch_unwind(AssertUnwindSafe(|| {
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                comments: Comments::None,
                annotations: false,
                ..GeneratorOptions::default()
            },
        )
        .code
    }));
    result.map_err(|payload| {
        let message = PANIC_MESSAGE
            .with(|cell| cell.borrow_mut().take())
            .unwrap_or_else(|| panic_text(payload.as_ref()));
        MinifyError::Panic(message)
    })
}
