use std::process::ExitCode;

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
        ecma_exec,
        minifier_exec::MinifierExecRunner,
        minifier_snapshot::MinifierSnapshotRunner,
        parser::ParserRunner,
        transform::{TransformerV1Runner, TransformerV2Runner},
    },
    suite::write_snapshot,
    util::check_node_version,
};

pub fn main() -> ExitCode {
    if let Err(err) = check_node_version() {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    rayon::ThreadPoolBuilder::new()
        .stack_size(32 * 1024 * 1024)
        .build_global()
        .unwrap();
    let exec_panicked = match ecma_exec::update_snapshots() {
        Ok(panicked) => panicked,
        Err(error) => {
            eprintln!("ECMAScript execution conformance failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let test262_cases = Test262Case::read();
    let babel_transform_cases = BabelTransformCase::read();
    let swc_transform_cases = SwcTransformCase::read();
    let ts_transform_cases = TypeScriptTransformCase::read();
    let swc_minifier_cases = SwcMinifierCase::read();
    let terser_minifier_cases = TerserMinifierCase::read();
    let panicked = [
        exec_panicked,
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
    write_snapshot(R::NAME, C::NAME, &results)
}
