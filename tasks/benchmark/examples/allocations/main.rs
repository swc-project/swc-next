//! Run each Gungraun case natively with allocation accounting enabled.

mod measure;

use std::{
    env, io,
    process::{Command, Stdio},
    thread,
};

struct Case {
    name: String,
    run: fn() -> measure::Snapshot,
}

// Evaluate #[bench] arguments, including setup, before starting the counters.
// The result stays alive until the counters have stopped.
macro_rules! workload {
    (
        #[library_benchmark $($config:tt)?]
        $(#[bench::$id:ident($($arg:expr),+)])+
        $vis:vis fn $name:ident $params:tt $(-> $ret:ty)? $body:block
    ) => {
        $vis fn $name(group: &str, cases: &mut Vec<Case>) {
            fn run $params $(-> $ret)? $body
            $(
                cases.push(Case {
                    name: format!("{group}::{}::{}", stringify!($name), stringify!($id)),
                    run: || workload!(@run run, $($arg),+),
                });
            )+
        }
    };
    (@run $run:ident, $input:expr) => {
        measure::run($input, $run)
    };
    (@run $run:ident, $left:expr, $right:expr) => {
        measure::run(($left, $right), |(left, right)| $run(left, right))
    };
}

macro_rules! group {
    (name = $group:ident, $(config = $config:expr,)? benchmarks = [$($name:ident),+]) => {
        pub(crate) fn $group(cases: &mut Vec<Case>) {
            $($name(stringify!($group), cases);)+
        }
    };
}

macro_rules! suite {
    (config = $config:expr, library_benchmark_groups = [$($group:ident),+]) => {
        fn cases() -> Vec<Case> {
            let mut cases = Vec::new();
            $($group(&mut cases);)+
            cases
        }
    };
}

macro_rules! allocation_boundary {
    () => {
        measure::boundary()
    };
}

include!("../../src/workloads.rs");

fn main() -> io::Result<()> {
    let cases = cases();
    if let Some(name) = env::args().nth(1) {
        let case = cases
            .into_iter()
            .find(|case| case.name == name)
            .ok_or_else(|| io::Error::other(format!("Unknown benchmark {name}")))?;
        // Match the extra stack space available to the formatter under Callgrind.
        let snapshot = thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(case.run)?
            .join()
            .unwrap();
        serde_json::to_writer(io::stdout(), &snapshot)?;
        return Ok(());
    }

    // Gungraun starts a process per case. Several setup functions intentionally
    // leak their AST for the lifetime of that process.
    let executable = env::current_exe()?;
    let mut snapshots = BTreeMap::new();
    for case in cases {
        let output = Command::new(&executable)
            .arg(&case.name)
            .stderr(Stdio::inherit())
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "{} failed with {}",
                case.name, output.status
            )));
        }
        let snapshot: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert!(snapshots.insert(case.name, snapshot).is_none());
    }
    println!("{}", serde_json::to_string_pretty(&snapshots)?);
    Ok(())
}
