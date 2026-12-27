//! Whole-document checks use the same formatter on SWC and Prettier output.

use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Replay {
    Unchanged,
    Changed,
    Rejected,
}

impl Replay {
    pub fn compare(input: &str, output: &str) -> Self {
        if input == output {
            Self::Unchanged
        } else {
            Self::Changed
        }
    }
}

#[derive(Default)]
pub(super) struct Replays {
    pub swc: Option<Replay>,
    pub prettier: Option<Replay>,
}

impl Replays {
    pub fn idempotent(&self) -> Option<bool> {
        self.swc.map(|result| result == Replay::Unchanged)
    }

    /// Either printer can reject the original input. Replay each available
    /// output independently, sharing one call when the two inputs are identical.
    pub fn check(
        actual: Option<&str>,
        expected: Option<&str>,
        mut replay: impl FnMut(&str) -> Result<Replay, String>,
    ) -> Result<Self, String> {
        let swc = actual.map(&mut replay).transpose()?;
        let prettier = if actual == expected {
            swc
        } else {
            expected.map(replay).transpose()?
        };
        Ok(Self { swc, prettier })
    }
}

#[derive(Default)]
pub(super) struct Migration {
    total: usize,
    changed: usize,
    rejected: usize,
}

impl Migration {
    pub fn record(&mut self, replays: &Replays) {
        let Some(prettier) = replays.prettier else {
            return;
        };
        self.total += 1;
        match prettier {
            Replay::Unchanged => {}
            Replay::Changed => self.changed += 1,
            Replay::Rejected => self.rejected += 1,
        }
    }

    pub fn write_report(&self, report: &mut String) {
        let Self {
            total,
            changed,
            rejected,
        } = *self;
        if total == 0 {
            return;
        }
        let affected = changed + rejected;
        let rate = 100.0 * affected as f64 / total as f64;
        let outcome = match (changed, rejected) {
            (_, 0) => "changed",
            (0, _) => "rejected",
            _ => "changed or rejected",
        };
        write!(
            report,
            "Migration from Prettier: {affected}/{total} {outcome} ({rate:.2}%)"
        )
        .unwrap();
        if changed != 0 && rejected != 0 {
            write!(report, ", {changed} changed, {rejected} rejected").unwrap();
        }
        report.push('\n');
    }
}
