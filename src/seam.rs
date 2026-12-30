//! The two functions that run scenarios with nothing supervising, for this
//! crate's own proofs. They are in the build only with the feature of
//! Cargo.toml that names them (a DRAFT name for the owner), hidden from the
//! docs, and each call says what it is. Ruled by the owner on 2026-12-29: a
//! project that uses them does so on purpose.

use std::io::Write;

use libtest_mimic::{Arguments, Trial};

use crate::report::RunReport;
use crate::{refusal, Features, Watch};

/// The text of the panic at a manifest request. A DRAFT for the owner. It has
/// no name in brackets: no user is meant to read it.
const ONLY_RUN_PLACES: &str = "only run() places a manifest";

/// The line of each call. A DRAFT for the owner. It is written to the standard
/// error itself, which the harness of a `#[test]` does not capture; a line
/// that cannot be written is dropped.
fn say_unsupervised(function: &str) {
    let _ = writeln!(
        std::io::stderr(),
        "{}{function} was called: this part of the run is not supervised. Nothing judges how it ends, and it places no manifest. Only run() gives a verdict.",
        refusal::PREFIX
    );
}

impl Features {
    /// Build every trial (guards + scenarios) without running them. A seam
    /// for testing the runner: no supervisor watches these trials.
    ///
    /// A refusal, and a fault of the folder or of a file, is put on the
    /// process-wide record here as in `__unsupervised_run_with`, whose
    /// comment says what a later call then does.
    ///
    /// Panics, at the caller's line, when `.manifest()` asked for one.
    #[doc(hidden)]
    #[track_caller]
    pub fn __unsupervised_build_trials(self) -> Vec<Trial> {
        say_unsupervised("__unsupervised_build_trials");
        assert!(self.manifest.is_none(), "{ONLY_RUN_PLACES}");
        let (planned, _) = self.off_the_drives().build(&Watch::new(None), None);
        planned.into_iter().map(|p| p.trial).collect()
    }

    /// Run the trials under `args` and apply the filter guard, without
    /// exiting. A seam for testing the runner: the trials run in this process
    /// with no supervisor, so an exit from a step ends the caller, and a
    /// caller that does not read the report ends green over a failed
    /// scenario.
    ///
    /// The guard: when a selection was given — a name filter, at least one
    /// `--skip`, or both — and no scenario trial's body ran, the run is
    /// refused, even though every trial that did run passed. The runner's own
    /// check trials do not count as a run: a filter matching only "step
    /// definitions are complete" would otherwise be the same vacuous green
    /// one level up. The filter is matched against the trial's full name,
    /// kind label included (`[skip] …`, `[unbound] …`). When the selection
    /// matched only parked scenarios (`@skip`, or unbound) and left them
    /// parked, the message says so instead. When every scenario it matched is
    /// one this host cannot run (`need`), the message is `all-unmet` and names
    /// the needs this host lacks.
    ///
    /// `--ignored` and `--include-ignored` get no exemption: under them a
    /// parked scenario's body really runs and counts, so a selection that
    /// still ran no scenario observed nothing and is refused like any other.
    ///
    /// No refusal is set when:
    ///
    ///  - `--list` was given: nothing runs, so nothing is claimed green; a
    ///    selection that lists nothing gets a `note` instead;
    ///  - a trial failed: the run is already red for a named reason, and
    ///    "pick another target" would point the wrong way;
    ///  - cargo-nextest runs the process (its `NEXTEST` or
    ///    `NEXTEST_EXECUTION_MODE` variable is set) AND the filter is
    ///    `--exact`, as nextest always passes it: nextest runs every trial in
    ///    its own process, check trials included, so "this process ran no
    ///    scenario" is its normal case. A leaked variable under an ordinary
    ///    substring filter is still refused, and so is a process that reached
    ///    only a scenario this host cannot run, without `--ignored` or
    ///    `--include-ignored` (nextest starts one only when the check answered
    ///    otherwise while it listed).
    ///
    /// The guard is per test target, because that is all one process can
    /// see. `cargo test -- "<filter>"` hands the filter to EVERY target, so
    /// with two runner targets the one that does not hold the scenario is
    /// refused, and cargo stops there. The message says to name the target.
    ///
    /// A refusal of a feature file, or of a folder (names that collide, a
    /// fault of a need), and a fault of one (a file that cannot be read or does
    /// not parse, a folder that is missing, empty, unreadable or no folder), is
    /// on the process-wide record and fails its check trial. A later call of
    /// one of these two functions in the same process is then stopped, by an
    /// unwind that prints nothing, and a later `run` ends with 101. When
    /// that trial did not run in this call (a selection left it out) nobody has
    /// said the refusal: the report's `refusal` holds its text,
    /// with the runner's prefix, one line per refusal, the folder's first and
    /// then the files' in their order, and under any selection (`--list` and
    /// `--ignored` too, and when another trial failed). It is then the
    /// report's `refusal` and the filter guard's verdict is not: the narrowest
    /// choice, since the run is red for the refusal and the guard's "pick
    /// another target" would point the wrong way. The call does not print the
    /// text; `run` does, once, at its end.
    ///
    /// Panics, at the caller's line, when `.manifest()` asked for one.
    #[doc(hidden)]
    #[track_caller]
    pub fn __unsupervised_run_with(self, args: &Arguments) -> RunReport {
        say_unsupervised("__unsupervised_run_with");
        assert!(self.manifest.is_none(), "{ONLY_RUN_PLACES}");
        let (mut report, _) = self.run_guarded(args, &Watch::new(None));
        // A refusal on record whose check trial did not run in this call:
        // the report says it, whatever the guard concluded.
        if let Some(lines) = refusal::unshown_lines() {
            report.refusal = Some(lines);
        }
        report
    }
}
