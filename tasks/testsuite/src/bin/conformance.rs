use std::{
    fs,
    process::{Command, ExitCode},
};

use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use testsuite::{
    cases::{
        Case,
        babel::{BabelParserCase, BabelTransformCase},
        swc::{SwcMinifierCase, SwcTransformCase},
        terser::TerserMinifierCase,
        test262::Test262Case,
        typescript::{TypeScriptParserCase, TypeScriptTransformCase},
    },
    runner::{
        Runner,
        codegen::CodegenRunner,
        minifier_exec::MinifierExecRunner,
        minifier_snapshot::MinifierSnapshotRunner,
        parser::ParserRunner,
        transform::{TransformerV1Runner, TransformerV2Runner},
    },
    suite::{TestResult, to_snapshot},
    util::crate_root,
};

const EXPECTED_NODE_VERSION: &str = include_str!("../../../../.node-version");

fn check_node_version() -> Result<(), String> {
    let expected = format!("v{}", EXPECTED_NODE_VERSION.trim());
    let output = Command::new("node")
        .arg("--version")
        .output()
        .map_err(|err| format!("Failed to run `node --version`: {err}"))?;
    if !output.status.success() {
        return Err(format!("`node --version` exited with {}", output.status));
    }
    let actual = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if actual != expected {
        return Err(format!(
            "Conformance requires Node.js {expected} (pinned in .node-version), found {actual}"
        ));
    }
    Ok(())
}

pub fn main() -> ExitCode {
    if let Err(err) = check_node_version() {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    rayon::ThreadPoolBuilder::new()
        .stack_size(32 * 1024 * 1024)
        .build_global()
        .unwrap();
    let test262_cases = Test262Case::read();
    let babel_transform_cases = BabelTransformCase::read();
    let swc_transform_cases = SwcTransformCase::read();
    let ts_transform_cases = TypeScriptTransformCase::read();
    let swc_minifier_cases = SwcMinifierCase::read();
    let terser_minifier_cases = TerserMinifierCase::read();
    let panicked = [
        update_snapshot::<ParserRunner, Test262Case>(&test262_cases),
        update_snapshot::<CodegenRunner, Test262Case>(&test262_cases),
        update_snapshots::<TypeScriptParserCase>(),
        update_snapshots::<BabelParserCase>(),
        update_snapshot::<TransformerV2Runner, BabelTransformCase>(&babel_transform_cases),
        update_snapshot::<TransformerV1Runner, SwcTransformCase>(&swc_transform_cases),
        update_snapshot::<TransformerV2Runner, SwcTransformCase>(&swc_transform_cases),
        update_snapshot::<TransformerV1Runner, TypeScriptTransformCase>(&ts_transform_cases),
        update_snapshot::<TransformerV2Runner, TypeScriptTransformCase>(&ts_transform_cases),
        update_snapshot::<MinifierSnapshotRunner, SwcMinifierCase>(&swc_minifier_cases),
        update_snapshot::<MinifierExecRunner, SwcMinifierCase>(&swc_minifier_cases),
        update_snapshot::<MinifierExecRunner, TerserMinifierCase>(&terser_minifier_cases),
        update_snapshot::<MinifierExecRunner, Test262Case>(&test262_cases),
    ]
    .contains(&true);

    if panicked {
        eprintln!("Conformance run contained one or more panics");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn update_snapshots<C: Case>() -> bool {
    let cases = C::read();
    [
        update_snapshot::<ParserRunner, C>(&cases),
        update_snapshot::<CodegenRunner, C>(&cases),
    ]
    .contains(&true)
}

fn update_snapshot<R: Runner<C>, C: Case>(cases: &[C]) -> bool {
    let results = cases
        .par_iter()
        .filter(|case| R::should_run(*case))
        .map(R::run)
        .collect::<Vec<_>>();
    let panicked = results
        .iter()
        .any(|result| matches!(result, TestResult::Panic { .. }));
    let snapshot = to_snapshot(R::NAME, C::NAME, &results);
    let filename = format!("{}_{}.snap", R::NAME, C::NAME);
    let snapshot_path = crate_root().join("snapshots").join(filename);
    fs::write(&snapshot_path, snapshot).unwrap();
    println!("Updated {}", snapshot_path.display());
    panicked
}
