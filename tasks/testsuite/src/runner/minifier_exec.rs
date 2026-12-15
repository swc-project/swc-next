use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};

use js_exec::{ExecOutcome, eval_js};
use swc_next_ecma_ast::SourceType;

use crate::{
    cases::{ExecMode, MinifierExecCase},
    runner::{Runner, minifier_snapshot::minify},
    suite::TestResult,
};

const EXEC_TIMEOUT: Duration = Duration::from_secs(2);

pub struct MinifierExecRunner;

impl<C: MinifierExecCase> Runner<C> for MinifierExecRunner {
    const NAME: &'static str = "minifier_exec";

    fn should_run(case: &C) -> bool {
        case.exec_mode().is_some()
    }

    fn run(case: &C) -> TestResult {
        let path = case.relative_path().to_path_buf();
        match catch_unwind(AssertUnwindSafe(|| run_case(case))) {
            Ok(None) => TestResult::Skipped { path },
            Ok(Some((negative, Ok(())))) => TestResult::Passed { path, negative },
            Ok(Some((negative, Err(error)))) => TestResult::Failed {
                path,
                error,
                negative,
            },
            Err(_) => TestResult::Panic {
                path,
                negative: false,
            },
        }
    }
}

fn run_case<C: MinifierExecCase>(case: &C) -> Option<(bool, Result<(), String>)> {
    let mode = case.exec_mode()?;
    let options = case.minifier_options();
    let prelude = case.exec_prelude();

    let first = minify(case.code(), case.source_type(), options.clone()).ok()?;
    let is_module = first.module;
    let eval = |code: &str, module: bool| {
        eval_js(case.path(), prelude.as_deref(), code, module, EXEC_TIMEOUT)
    };

    match mode {
        ExecMode::Stdout => {
            let ExecOutcome::Ok(orig_stdout) = eval(case.code(), is_module) else {
                return None;
            };
            if orig_stdout.contains("function ") || orig_stdout.contains("function(") {
                return None;
            }
            let result = check_stdout(
                None,
                &orig_stdout,
                case.expected_stdout(),
                eval(&first.code, is_module),
            );
            Some((false, result))
        }
        ExecMode::RepeatStdout => {
            if is_module {
                return None;
            }
            let ExecOutcome::Ok(orig_stdout) = eval(case.code(), false) else {
                return None;
            };

            let result = check_stdout(
                Some(1),
                &orig_stdout,
                case.expected_stdout(),
                eval(&first.code, false),
            )
            .and_then(|()| {
                let second = minify(&first.code, SourceType::Script, options)
                    .map_err(|error| format!("round 2 minify failed: {error}"))?;
                check_stdout(
                    Some(2),
                    &orig_stdout,
                    case.expected_stdout(),
                    eval(&second.code, false),
                )
            });
            Some((false, result))
        }
        ExecMode::Test262 => {
            let orig = eval(case.code(), is_module);
            if let Some(expected_err) = case.expected_runtime_error() {
                // Skip if the original test does not throw the expected error in QuickJS.
                match &orig {
                    ExecOutcome::Exception {
                        error_type: Some(actual_type),
                        ..
                    } if actual_type == expected_err => {}
                    _ => return None,
                }

                let result = match eval(&first.code, is_module) {
                    ExecOutcome::Exception {
                        error_type: Some(actual_type),
                        ..
                    } if actual_type == expected_err => Ok(()),
                    ExecOutcome::Exception {
                        error_type,
                        message,
                        ..
                    } => Err(format!(
                        "expected {expected_err}, got {} ({})",
                        error_type.as_deref().unwrap_or("unknown"),
                        truncate(&message),
                    )),
                    ExecOutcome::Ok(_) => Err(format!(
                        "expected {expected_err}, but minified code succeeded"
                    )),
                    ExecOutcome::Timeout => Err("minified code timed out".into()),
                    ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
                };
                return Some((true, result));
            }

            if case.is_async() {
                let ExecOutcome::Ok(stdout) = &orig else {
                    return None;
                };
                if !is_async_complete(stdout) {
                    return None;
                }

                let result = match eval(&first.code, is_module) {
                    ExecOutcome::Ok(stdout) if is_async_complete(&stdout) => Ok(()),
                    ExecOutcome::Ok(stdout) => {
                        Err(format!("async test failed: {}", truncate(&stdout)))
                    }
                    ExecOutcome::Exception { message, .. } => {
                        Err(format!("minified code threw: {}", truncate(&message)))
                    }
                    ExecOutcome::Timeout => Err("minified code timed out".into()),
                    ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
                };
                return Some((false, result));
            }

            if !matches!(orig, ExecOutcome::Ok(_)) {
                return None;
            }

            let result = match eval(&first.code, is_module) {
                ExecOutcome::Ok(_) => Ok(()),
                ExecOutcome::Exception { message, .. } => {
                    Err(format!("minified code threw: {}", truncate(&message)))
                }
                ExecOutcome::Timeout => Err("minified code timed out".into()),
                ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
            };
            Some((false, result))
        }
    }
}

fn check_stdout(
    round: Option<usize>,
    expected: &str,
    fixture_expected: Option<&str>,
    outcome: ExecOutcome,
) -> Result<(), String> {
    let prefix = match round {
        Some(n) => format!("round {n} "),
        None => String::new(),
    };
    let subject = match round {
        Some(n) => format!("round {n}"),
        None => "minified code".into(),
    };
    match outcome {
        ExecOutcome::Ok(stdout) if stdout == expected => Ok(()),
        ExecOutcome::Ok(stdout)
            if fixture_expected.is_some_and(|fixture| {
                let fixture = fixture.trim_end_matches(['\r', '\n']);
                let orig = expected.trim_end_matches(['\r', '\n']);
                let actual = stdout.trim_end_matches(['\r', '\n']);
                orig != fixture && actual == fixture
            }) =>
        {
            Ok(())
        }
        ExecOutcome::Ok(stdout) => Err(format!(
            "{prefix}stdout differs: expected {:?}, got {:?}",
            truncate(expected),
            truncate(&stdout),
        )),
        ExecOutcome::Exception { message, .. } => {
            Err(format!("{subject} threw: {}", truncate(&message)))
        }
        ExecOutcome::Timeout => Err(format!("{subject} timed out")),
        ExecOutcome::PreludeError(error) => Err(format!("prelude error: {error}")),
    }
}

fn is_async_complete(stdout: &str) -> bool {
    stdout.contains("Test262:AsyncTestComplete") && !stdout.contains("Test262:AsyncTestFailure")
}

fn truncate(s: &str) -> String {
    const LIMIT: usize = 200;
    let single_line = s.replace(['\r', '\n'], "\\n");
    if single_line.len() <= LIMIT {
        single_line
    } else {
        let mut end = LIMIT;
        while !single_line.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &single_line[..end])
    }
}
