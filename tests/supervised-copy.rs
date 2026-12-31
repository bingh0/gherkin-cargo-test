// Executed proof of the supervised copy and of the placing of the manifest
// (0.13.0; D17, D18, D20, D59, D103, D132, D134). Each case makes a project in
// a folder of its own under the system's temporary folder, runs this binary
// again there as a project's test target (child mode), and reads the exit
// code, the output and what the run left on disk.
//
// harness = false: main() prints one line per case and exits nonzero if any
// expectation does not hold. A name given as argument runs that case alone.

use std::fs;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{exit, Stdio};
use std::time::{Duration, Instant};

#[path = "evidence/evidence.rs"]
mod evidence;
#[path = "supervised/project.rs"]
mod project;

use evidence::{Child, Command};
use gherkin_cargo_test::{Features, StepRegistry};
use project::*;

// --- The cases -------------------------------------------------------------------

const THREE: [Sc; 3] = [("one", "nothing"), ("two", "nothing"), ("three", "nothing")];
fn a_run_that_ends_by_itself() {
    let p = Project::new(&THREE);
    p.run("plain", &[]).is(0, &[]);
    // The process cargo started and the copy, and no scenario in the first.
    assert_eq!(p.read("starts.log"), "start\nstart\n");
    let red = Project::new(&[("one", "nothing"), ("two", "fail")]);
    let ran = red.run("plain", &[]);
    ran.is(101, &[]);
    assert_eq!(
        ran.stdout
            .matches("test result: FAILED. 3 passed; 1 failed")
            .count(),
        1
    );
}

/// A definer's own panic, on record nowhere, ends the run before any trial as
/// it did in 0.12.0: the panic is said once and the supervisor adds nothing.
fn a_definer_that_panics() {
    let p = Project::new(&THREE);
    p.write("features/zz-late.feature", &feature_text("Late", &THREE));
    p.write(MANIFEST, OLDER);
    let ran = p.run("definer manifest", &[]);
    ran.is(101, &[]);
    assert_eq!(ran.stderr.matches("a definer's own").count(), 1);
    assert_eq!(ran.stdout, "", "no trial ran");
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// A refused feature file whose check trial never runs, because a later definer
/// panics: the refusal is said all the same, once, after the panic.
fn a_refused_file_then_a_definer_that_panics() {
    let p = Project::new(&THREE);
    p.write("features/Aa.feature", "Feature: A\u{200B}\n");
    p.write("features/zz-late.feature", &feature_text("Late", &THREE));
    let ran = p.run("definer", &[]);
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert_eq!(ran.stdout, "", "no trial ran");
    assert_eq!(ran.stderr.matches("a definer's own").count(), 1);
    let said = ran.said();
    assert!(
        said.len() == 1
            && said[0].starts_with("features/Aa.feature:1: error[invisible-character]: ")
            && said[0].contains("U+200B"),
        "{}",
        ran.stderr
    );
}

fn an_exit_with_0_while_scenarios_run() {
    let p = Project::new(&[
        ("one", "nothing"),
        ("saved", "exit 0"),
        ("shown", "nothing"),
    ]);
    p.write(MANIFEST, OLDER);
    let line = early("while the scenario \"The counter :: saved\" was running");
    p.run("manifest", &IN_ORDER).is(101, &[&line]);
    assert_eq!(p.read(MANIFEST), OLDER);
    assert!(!p.dir.join(PENDING).exists(), "no pending file was due");

    // Two at once: both are named, in the order they started.
    let two = Project::new(&[("saved", "meet 0"), ("shown", "meet")]);
    let ran = two.run("plain", &["--test-threads", "2"]);
    let named = |a: &str, b: &str| {
        early(&format!(
            "while these scenarios were running: \"The counter :: {a}\"; \"The counter :: {b}\""
        ))
    };
    assert_eq!(ran.code, Some(101));
    let either = [named("saved", "shown"), named("shown", "saved")];
    assert!(
        ran.said().len() == 1 && either.iter().any(|l| l == ran.said()[0]),
        "{:?}",
        ran.said()
    );
}

fn an_exit_with_0_after_the_last_scenario() {
    // After a failure, nothing running: red, and it names the failed one.
    let p =
        Project::new(&[("shown", "nothing"), ("saved", "later 0 fail")]).with_a_long_last_check();
    let line = early_short("after the scenario \"The counter :: saved\" had failed");
    until_the_exit_came_first(&p, "manifest", Some(OLDER)).is(101, &[&line]);
    assert_eq!(p.read(MANIFEST), OLDER);

    // Two failed scenarios: the first is named.
    let p = Project::new(&[("shown", "fail"), ("saved", "later 0 fail")]).with_a_long_last_check();
    let line = early_short("after the scenario \"The counter :: shown\" had failed");
    let ran = until_the_exit_came_first(&p, "plain", None);
    ran.is(101, &[&line]);
    // Both had failed before the exit, or the first named is the only one.
    assert_eq!(
        ran.stdout.matches("... FAILED").count(),
        2,
        "{}",
        ran.stdout
    );

    // Every scenario passed and no manifest asked for, and the exit left out
    // a check trial of the runner's own: red (D176).
    let p = Project::new(&[("shown", "nothing"), ("saved", "later 0")]).with_a_long_last_check();
    // Come after the long check, the exit is green (D103): such a try, in
    // which the next trial had started, shows that case and is taken again.
    until_the_exit_came_before(&p, "plain", "The ledger :: parked")
        .is(101, &[&early_short(BEFORE_EVERY_CHECK)]);
    // The same with a manifest asked for: a check was still due, so the same
    // line, and nothing is placed.
    until_the_exit_came_before(&p, "manifest", "The ledger :: parked")
        .is(101, &[&early_short(BEFORE_EVERY_CHECK)]);
    assert_eq!(p.read(MANIFEST), OLDER);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());

    // The same with a refusal on record that a step caught: never green.
    let p = Project::new(&[("shown", "refusal"), ("saved", "later 0")]).with_a_long_last_check();
    until_the_exit_came_first(&p, "plain", Some(OLDER))
        .is(101, &[&stopped("ended with code 0", "")]);
}

/// The line of `early-exit` after a check of the runner's own failed.
fn after_check(name: &str) -> String {
    early_short(&format!(
        "after the runner's own check \"{name}\" had failed"
    ))
}

/// Run until the exit of `later` came before the trial `next`, which follows
/// the long check, had started. The thread's sleep can take several times what
/// it asks for (a loaded macOS runner: CI rounds 4 and 5), so that the exit
/// comes after the check: that try shows another case and is taken again.
fn until_the_exit_came_before(p: &Project, mode: &str, next: &str) -> Ran {
    // With one test thread the harness prints a trial's name before it runs it.
    let started = |ran: &Ran| {
        let mut trials = ran.stdout.lines().filter(|line| line.starts_with("test "));
        trials.any(|line| line.contains(next))
    };
    (0..10)
        .map(|_| until_the_exit_came_first(p, mode, Some(OLDER)))
        .find(|ran| !started(ran))
        .unwrap_or_else(|| panic!("in ten tries the exit never came before \"{next}\""))
}

fn an_exit_with_0_between_scenarios() {
    // Nothing running, none failed, scenarios left: the exit comes while the
    // check trial of the second file runs, before its scenario.
    let p = Project::new(&[("saved", "later 0")]).with_a_long_last_check();
    let ledger = p.read("features/ledger.feature").replace("  @skip\n", "");
    p.write("features/ledger.feature", &ledger);
    // Come later, it shows the case of "an exit with 0 while scenarios run".
    until_the_exit_came_before(&p, "manifest", "The ledger :: parked")
        .is(101, &[&early_short(BEFORE_EVERY_SCENARIO)]);
    assert_eq!(p.read(MANIFEST), OLDER);

    // The same with no race for the moment: the harness is held at the
    // outcome of the first scenario, and the second has not started.
    let p = Project::new(&[("saved", "stall 0"), ("shown", "nothing")]);
    for mode in ["plain", "manifest"] {
        p.write(MANIFEST, OLDER);
        let ran = until_the_exit_came_after(&p, "saved", || p.command(mode, &IN_ORDER));
        ran.is(101, &[&early_short(BEFORE_EVERY_SCENARIO)]);
        assert_eq!(p.read(MANIFEST), OLDER);
    }
    // A selection that leaves the second scenario out: every scenario that
    // was to run has passed, and the run is green.
    for args in [
        &["saved"][..],
        &["--skip", "shown"],
        &["--exact", "The counter :: saved"],
    ] {
        let args: Vec<&str> = IN_ORDER.iter().chain(args).copied().collect();
        until_the_exit_came_after(&p, "saved", || p.command("plain", &args)).is(0, &[]);
    }
    // With a refusal on record that a step caught, the run was red already:
    // the line stays the one of a copy that was stopped.
    let p = Project::new(&[
        ("first", "refusal"),
        ("saved", "stall 0"),
        ("shown", "nothing"),
    ]);
    until_the_exit_came_after(&p, "saved", || p.command("plain", &IN_ORDER))
        .is(101, &[&stopped("ended with code 0", "")]);
}

/// A definer ends the copy while it builds its trials: it has not said how
/// many scenarios it is to run, so no clause of `early-exit` is known to be
/// true (under `--list` none was to run), and the line is `copy-stopped`.
fn an_exit_with_0_before_the_copy_knew_its_trials() {
    let p = Project::new(&THREE);
    p.write("features/zz-late.feature", &feature_text("Late", &THREE));
    p.write(MANIFEST, OLDER);
    for (mode, args) in [
        ("quits", &[][..]),
        ("quits manifest", &[]),
        ("quits", &["The counter"]),
        ("quits", &["--list"]),
    ] {
        let ran = p.run(mode, args);
        ran.is(101, &[&stopped("ended with code 0", "")]);
        assert_eq!(ran.stdout, "", "no trial ran");
    }
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// D176: a clean run is one in which every scenario passed
/// and every check trial of the runner's own that the selection lets run has
/// ended. An exit with 0 before that is red; one after it stays green (D103).
fn an_exit_with_0_before_the_runners_checks_ran() {
    // The stage: the harness is held at the outcome of the last scenario
    // that runs, and the binding check of a second feature file, whose one
    // scenario is parked, has not started.
    let p = Project::new(&[("shown", "nothing"), ("saved", "stall 0")]);
    p.write(
        "features/ledger.feature",
        "Feature: The ledger\n\n  @skip\n  Scenario: parked\n    Given it does \"nothing\"\n",
    );
    let check = early_short(BEFORE_EVERY_CHECK);
    let scenario = early_short(BEFORE_EVERY_SCENARIO);
    // The arguments, the exit code and the line.
    let table: [(&[&str], i32, &[&str]); 7] = [
        // A plain run: the check of the second file was due.
        (&[], 101, &[&check]),
        // A name filter, a skip pattern and an exact name that leave that
        // check out: it was not due, and the run is green again.
        (&["The counter"], 0, &[]),
        (&["--skip", "ledger"], 0, &[]),
        (&["--exact", "The counter :: saved"], 0, &[]),
        // A filter that reaches the check and the scenario before it.
        (&["e"], 101, &[&check]),
        // The parked scenario runs too: a scenario had not run, and that is
        // said first.
        (&["--include-ignored"], 101, &[&scenario]),
        // The check's own name skipped, the parked scenario still out.
        (&["--skip", "step definitions"], 0, &[]),
    ];
    for (args, code, said) in table {
        let args: Vec<&str> = IN_ORDER.iter().chain(args).copied().collect();
        let ran = until_the_exit_came_after(&p, "saved", || p.command("plain", &args));
        assert_eq!(
            (ran.code, ran.said()),
            (Some(code), said.to_vec()),
            "{args:?}\nstdout:\n{}\nstderr:\n{}",
            ran.stdout,
            ran.stderr
        );
    }
    // cargo-nextest's one process for the scenario: no check is due in it.
    let nextest = || {
        let mut cmd = p.command("plain", &["--exact", "The counter :: saved", "--nocapture"]);
        cmd.env("NEXTEST", "1");
        cmd
    };
    until_the_exit_came_after(&p, "saved", nextest).is(0, &[]);
    // And its one process for a check: that check is due in it, and no
    // scenario is. The harness is held before it runs a trial. Held there
    // too, a run of benchmarks, which leaves every test out, and a list, which
    // runs none: no scenario was to run, so the exit is red.
    #[cfg(target_os = "linux")]
    {
        let name = "ledger :: step definitions are complete and unambiguous";
        let mut nextest = p.command("plain", &["--exact", name, "--nocapture"]);
        nextest.env("NEXTEST", "1");
        blocked_at_once(&p, nextest).is(101, &[&check]);
        for args in [&["--bench"], &["--list"]] {
            let ran = blocked_at_once(&p, p.command("plain", args));
            assert_eq!(
                (ran.code, ran.said()),
                (Some(101), vec![stopped("ended with code 0", "").as_str()]),
                "{args:?}"
            );
        }
        // A list is no full run: cut short it owes no manifest, and no
        // scenario was to run.
        let parked = Project::new(&[]);
        parked.write(
            "features/counter.feature",
            &p.read("features/ledger.feature"),
        );
        blocked_at_once(&parked, parked.command("manifest", &["--list"]))
            .is(101, &[&stopped("ended with code 0", "")]);
    }
    // `--ignored` runs the parked scenarios alone: the check that follows the
    // one that stalls is not due, nor is the scenario of the second file.
    let parked = Project::new(&[]);
    parked.write(
        "features/counter.feature",
        "Feature: The counter\n\n  @skip\n  Scenario: saved\n    Given it does \"stall 0\"\n",
    );
    parked.write(
        "features/ledger.feature",
        &feature_text("The ledger", &[("kept", "nothing")]),
    );
    let args: Vec<&str> = IN_ORDER.iter().chain(&["--ignored"]).copied().collect();
    until_the_exit_came_after(&parked, "saved", || parked.command("plain", &args)).is(0, &[]);
    // A manifest asked for and a check still due: cut before every check, and
    // that is the line.
    p.write(MANIFEST, OLDER);
    until_the_exit_came_after(&p, "saved", || p.command("manifest", &IN_ORDER)).is(101, &[&check]);
    // A run that is not full owes no manifest (D134), also one that leaves
    // out only the parked scenario and its check: the exit is judged as if
    // none was asked for.
    for (skipped, code, said) in [
        (&["--skip", "shown"][..], 101, check.as_str()),
        (&["--skip", "shown", "--skip", "ledger"], 0, ""),
        (&["--skip", "ledger"], 0, ""),
    ] {
        let args: Vec<&str> = IN_ORDER.iter().chain(skipped).copied().collect();
        let ran = until_the_exit_came_after(&p, "saved", || p.command("manifest", &args));
        assert_eq!(
            (ran.code, ran.said().join("|")),
            (Some(code), said.into()),
            "{args:?}"
        );
    }
    assert_eq!(p.read(MANIFEST), OLDER);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());

    // Every check that was due has ended, and then the exit: green, and no
    // line (D103). The last trial of this folder is its last scenario.
    let clean = Project::new(&[
        ("one", "nothing"),
        ("shown", "nothing"),
        ("saved", "stall 0"),
    ]);
    let ran = until_the_exit_came_after(&clean, "saved", || clean.command("plain", &IN_ORDER));
    ran.is(0, &[]);
    assert!(!ran.stdout.contains("test result: "), "{}", ran.stdout);
    // The same with a manifest asked for: red (D134).
    until_the_exit_came_after(&clean, "saved", || clean.command("manifest", &IN_ORDER))
        .is(101, &[UNPLACED]);
    // The border, over the same project: a second feature file adds a check
    // that is still due at that exit, and the line is that of a cut run.
    clean.write(
        "features/ledger.feature",
        &p.read("features/ledger.feature"),
    );
    until_the_exit_came_after(&clean, "saved", || clean.command("manifest", &IN_ORDER))
        .is(101, &[&check]);

    // A check that had failed and one that had not run: the line names the
    // one that failed.
    let failed = Project::new(&[("shown", "nothing"), ("saved", "stall 0")]);
    failed.write(
        "features/Aa.feature",
        "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n",
    );
    failed.write(
        "features/ledger.feature",
        &p.read("features/ledger.feature"),
    );
    until_the_exit_came_after(&failed, "saved", || failed.command("plain", &IN_ORDER))
        .is(101, &[&after_check("Aa :: parses")]);
}

/// The experiment behind working assumption 3: the copy has written its
/// pending file, and another thread's exit beats its own. Every try is judged,
/// whichever exit won; the case fails if the thread never won.
fn an_exit_that_beats_the_copys_own() {
    let after = early_short("after the scenario \"The counter :: saved\" had failed");
    let three = stopped("ended with code 3", " with code 3");
    // The action, the code and the line when the thread wins, and the code
    // when it does not.
    let table: [(&str, i32, &str, i32); 3] = [
        ("beat 0 fail", 101, &after, 101),
        ("beat 3", 3, &three, 0),
        ("beat 0", 101, UNPLACED, 0),
    ];
    // The harness pads every name to the longest and cannot pad past 65535
    // characters, so the length is made of many rows.
    let mut long = String::from("Feature: Long\n");
    for i in 0..40 {
        let title = format!("{i} {}", "x".repeat(50_000));
        long.push_str(&format!(
            "\n  @skip\n  Scenario: {title}\n    Given it does \"nothing\"\n"
        ));
    }
    for (action, code, line, own) in table {
        let mut won = 0;
        for _ in 0..200 {
            let p = Project::new(&[("saved", action)]);
            // A long row in the manifest: between the pending file and the
            // copy's last report lies the write of the manifest's text, so an
            // optimised build or one processor still leaves the thread room.
            p.write("features/long.feature", &long);
            p.write(MANIFEST, OLDER);
            let ran = p.run("manifest", &IN_ORDER);
            if ran.said().is_empty() {
                // The copy ended as it said it would: its manifest is placed.
                assert_eq!(ran.code, Some(own), "{action}");
                assert_ne!(p.read(MANIFEST), OLDER, "{action}");
                assert!(!p.dir.join(PENDING).exists(), "{action}");
                continue;
            }
            ran.is(code, &[line]);
            assert_eq!(p.read(MANIFEST), OLDER, "{action}: nothing is placed");
            assert_eq!(pending_run_id(&p).len(), 36, "{action}: the record stays");
            won += 1;
            if won == 5 {
                break;
            }
        }
        assert!(won > 0, "{action}: the thread never won in 200 tries");
        println!("supervised-copy: {action}: the thread won {won} times");
    }
}

/// The same end with no race: the copy has written its pending file, reported
/// the manifest's bytes and said its code, and the process then ends with
/// another. The supervisor holds everything it needs to place the manifest, on
/// any number of processors, and must place nothing.
#[cfg(target_os = "linux")]
fn a_copy_that_ends_with_another_code_than_it_said() {
    let after = early_short("after the scenario \"The counter :: saved\" had failed");
    let zero = stopped("ended with code 0", "");
    let three = stopped("ended with code 3", " with code 3");
    let table: [(&str, &str, i32, Option<&str>); 5] = [
        ("fail", "0", 101, Some(&after)),
        ("fail", "3", 3, Some(&three)),
        ("nothing", "3", 3, Some(&three)),
        // A refusal the step caught: the copy was about to end with 101.
        ("refusal", "0", 101, Some(&zero)),
        // The code it said: its manifest is placed.
        ("nothing", "0", 0, None),
    ];
    for (action, last, code, line) in table {
        let p = Project::new(&[("saved", action)]);
        p.write(MANIFEST, OLDER);
        let mut cmd = p.command("manifest", &IN_ORDER);
        let ran = Ran::of(cmd.env("GCT_LAST_WORD", last).output().unwrap());
        // A refusal the step caught is said by the copy before the verdict
        // (no trial failed).
        let caught = ran.said().first().filter(|_| action == "refusal").copied();
        if action == "refusal" {
            assert!(
                caught.is_some_and(|l| l.starts_with("error[whole-sentence]: ")),
                "{:?}",
                ran.said()
            );
        }
        let lines: Vec<&str> = caught.into_iter().chain(line).collect();
        ran.is(code, &lines);
        // The copy itself came to its end.
        assert!(ran.stdout.contains("test result: "), "{}", ran.stdout);
        if line.is_none() {
            assert_eq!(p.read(MANIFEST), rows(&[("saved", "passed")]));
            assert!(!p.dir.join(PENDING).exists());
            continue;
        }
        assert_eq!(p.read(MANIFEST), OLDER, "{action}, {last}: nothing placed");
        if action == "refusal" {
            assert!(!p.dir.join(PENDING).exists(), "no pending file was due");
        } else {
            assert_eq!(pending_run_id(&p).len(), 36, "{action}: the record stays");
        }
    }
}

fn an_exit_with_another_code_keeps_it() {
    let p = Project::new(&[("one", "exit 3"), ("two", "nothing")]);
    p.run("plain", &IN_ORDER)
        .is(3, &[&stopped("ended with code 3", " with code 3")]);
}

#[cfg(unix)]
fn a_copy_stopped_by_a_signal() {
    for (signal, number) in [("KILL", 9), ("TERM", 15), ("INT", 2)] {
        let p = Project::new(&[("one", "wait")]);
        p.write(MANIFEST, OLDER);
        let (child, pid) = held(&p, &mut p.command("manifest", &[]));
        kill(signal, &pid);
        let line = stopped(&format!("was stopped by signal {number}"), "");
        Ran::of(child.wait_with_output().unwrap()).is(101, &[&line]);
        assert_eq!(p.read(MANIFEST), OLDER);
        assert_eq!(p.left_in_tmp(), Vec::<String>::new());
        assert_eq!(p.files().len(), 3, "{:?}", p.files());
    }
}

/// An interrupt that reaches both processes, as from a keyboard: the
/// supervisor cannot catch it without unsafe code, so it ends with no line,
/// and the system records the signal (map question 17, a declared limit).
#[cfg(unix)]
fn an_interrupt_of_both_processes() {
    let p = Project::new(&[("one", "wait")]);
    let (child, _) = held(&p, p.command("plain", &[]).process_group(0));
    let group = format!("-{}", child.id());
    kill("INT", &group);
    let ran = Ran::of(child.wait_with_output().unwrap());
    assert_eq!((ran.code, ran.signal, ran.said()), (None, Some(2), vec![]));
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

/// The supervisor alone killed: its copy goes on, writes its pending file, and
/// nobody places it (a kill between the two steps of the placing). The next
/// full run replaces the record.
#[cfg(unix)]
fn a_killed_supervisor() {
    let p = Project::new(&[("one", "wait")]);
    p.write(MANIFEST, OLDER);
    let (mut child, _) = held(&p, &mut p.command("manifest", &[]));
    kill("KILL", &child.id().to_string());
    assert_eq!(child.wait().unwrap().code(), None);
    p.write("go-on", "");
    wait_for(&p.dir.join(PENDING));
    assert_eq!(p.read(MANIFEST), OLDER);
    let first = pending_run_id(&p);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
    // A record of that run, whole, beside the older manifest, and no more.
    assert!(p.read(PENDING).ends_with(&rows(&[("one", "passed")])));
    assert_eq!(p.files().len(), 4, "{:?}", p.files());

    // A later run that ends early leaves it; a later full run replaces it.
    p.write(
        "features/counter.feature",
        &feature_text("The counter", &[("one", "exit 0")]),
    );
    assert_eq!(p.run("manifest", &[]).code, Some(101));
    assert_eq!(pending_run_id(&p), first);
    p.write(
        "features/counter.feature",
        &feature_text("The counter", &THREE),
    );
    p.run("manifest", &[]).is(0, &[]);
    assert!(!p.dir.join(PENDING).exists());
    assert_eq!(
        p.read(MANIFEST),
        rows(&[("one", "passed"), ("three", "passed"), ("two", "passed")])
    );
}

/// The run whose copy could not start, for this reason: one line, no trial, one
/// process, and nothing left.
#[track_caller]
fn refused(p: &Project, ran: Ran, why: &str) {
    let start = "error[copy-start-failed]: the supervised copy of ";
    let end = " This run ran no scenario; the runner never runs without supervision. Fix the cause named and run again.";
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert_eq!(ran.stdout, "", "no trial ran");
    let said = ran.said();
    assert!(
        said.len() == 1
            && said[0].starts_with(start)
            && said[0].ends_with(end)
            && said[0].contains(why),
        "{said:?}"
    );
    assert_eq!(p.read("starts.log"), "start\n", "one process only");
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

fn a_copy_that_cannot_start() {
    #[cfg(unix)]
    {
        let p = Project::new(&THREE);
        let exe = p.dir.with_file_name("binary");
        fs::copy(std::env::current_exe().unwrap(), &exe).expect("copy the binary");
        let ran = run_fresh(&mut p.command_of(&exe, "unstartable", &[]));
        refused(
            &p,
            ran,
            " could not start the run: Permission denied (os error 13).",
        );
    }
    // The run's file cannot be made.
    let p = Project::new(&THREE);
    let mut cmd = p.command("plain", &[]);
    for name in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(name, p.dir.join("no-such-folder"));
    }
    refused(&p, Ran::of(cmd.output().unwrap()), "no-such-folder");
    // The temporary folder is inside the project.
    let p = Project::new(&THREE);
    fs::create_dir(p.dir.join("tmp")).unwrap();
    let mut cmd = p.command("plain", &[]);
    for name in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(name, p.dir.join("tmp"));
    }
    refused(
        &p,
        Ran::of(cmd.output().unwrap()),
        " is inside the project ",
    );
    assert_eq!(fs::read_dir(p.dir.join("tmp")).unwrap().count(), 0);
}

/// README, "Named refusals": a copy that cannot take the run's file says so,
/// and the supervising process adds `copy-stopped`. It cannot tell this end
/// from a `main` that ends with 101 before `run()`, whose line it must say.
#[cfg(unix)]
fn a_copy_that_cannot_take_the_runs_file() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    let ran = p.run("no-run-file manifest", &[]);
    assert_eq!((ran.code, ran.stdout.as_str()), (Some(101), ""));
    let said = ran.said();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with("error[copy-start-failed]: ") && said[0].contains(" cannot be taken: "),
        "{said:?}"
    );
    assert_eq!(said[1], stopped("ended with code 101", " with code 101"));
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// A run with this temporary folder, written as given.
fn run_with_tmp(p: &Project, temp: &std::path::Path) -> Ran {
    let mut cmd = p.command("plain", &[]);
    for name in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(name, temp);
    }
    Ran::of(cmd.output().expect("start a run"))
}

/// The temporary folder given as a relative path is judged by the folder it
/// names: inside the project it is refused, beside it the run goes on.
fn a_temporary_folder_given_as_a_relative_path() {
    let p = Project::new(&THREE);
    fs::create_dir(p.dir.join("tmp")).unwrap();
    refused(
        &p,
        run_with_tmp(&p, "tmp".as_ref()),
        " is inside the project ",
    );
    assert_eq!(fs::read_dir(p.dir.join("tmp")).unwrap().count(), 0);

    let p = Project::new(&THREE);
    run_with_tmp(&p, "../tmp".as_ref()).is(0, &[]);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

/// The same for a link: outside the project and leading into it, refused;
/// inside the project and leading out of it, the run goes on.
#[cfg(unix)]
fn a_temporary_folder_that_is_a_link() {
    use std::os::unix::fs::symlink;
    let p = Project::new(&THREE);
    fs::create_dir(p.dir.join("tmp")).unwrap();
    let link = p.dir.with_file_name("into");
    symlink(p.dir.join("tmp"), &link).unwrap();
    refused(&p, run_with_tmp(&p, &link), " is inside the project ");
    assert_eq!(fs::read_dir(p.dir.join("tmp")).unwrap().count(), 0);

    let p = Project::new(&THREE);
    let link = p.dir.join("out-of");
    symlink(p.tmp(), &link).unwrap();
    run_with_tmp(&p, &link).is(0, &[]);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

/// A run started by a step, or by `main` before the run, inherits the
/// variable and is not the copy: it is supervised itself. Its early exit is
/// its own red, and the outer run is judged on its own scenarios.
fn a_run_started_inside_a_run() {
    let inner = early("while the scenario \"Inner :: ends early\" was running");
    let outer = [("starts a run", "start same"), ("two", "nothing")];
    let other = [("starts a run", "start other"), ("two", "nothing")];
    for (mode, scenarios) in [
        ("plain", &outer),
        ("plain", &other),
        ("before", &[THREE[0], THREE[1]]),
    ] {
        let p = Project::new(scenarios).with_inner(&[("ends early", "exit 0")]);
        fs::copy(std::env::current_exe().unwrap(), p.dir.join("other-binary")).unwrap();
        p.run(mode, &IN_ORDER).is(0, &[]);
        let said = p.read("inner.txt");
        assert!(said.starts_with("code Some(101)\n"), "{mode}: {said}");
        assert!(
            said.contains(&format!("{PREFIX}{inner}\n")),
            "{mode}: {said}"
        );
        assert_eq!(p.left_in_tmp(), Vec::<String>::new());
        // Two processes each, and no more; `main`'s own runs twice with it.
        let inner_starts = if mode == "before" { 4 } else { 2 };
        assert_eq!(p.read("starts.log").lines().count(), 2);
        assert_eq!(p.read("inner/starts.log").lines().count(), inner_starts);
    }
}

/// A copy that never recognises itself does not start copies without end.
fn copies_without_end() {
    // README, "Named refusals": where each copy started another, `copy-stopped`
    // lines follow, one from each process that waits for its copy.
    let followed_by = |ran: &Ran, waiting: usize| {
        let line = stopped("ended with code 101", " with code 101");
        assert_eq!(ran.said()[1..], vec![line; waiting], "{}", ran.stderr);
    };
    let p = Project::new(&THREE);
    let ran = p.run("new-name", &[]);
    assert_eq!(ran.code, Some(101));
    assert!(
        ran.said()[0].contains("could not start the run: 8 supervised runs are nested already"),
        "{:?}",
        ran.said()
    );
    followed_by(&ran, 8);
    assert_eq!(p.read("starts.log").lines().count(), 9);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());

    // README, "Known limits": the first `copy-start-failed` line names the
    // cause. It is the first refusal, and not always the first line: with a
    // time scale set, each level prints the header before it.
    let mut cmd = p.command("new-name", &[]);
    let ran = Ran::of(cmd.env("ABDD_TIME_SCALE", "2").output().unwrap());
    let said = ran.said();
    let first = said.iter().find(|line| line.starts_with("error["));
    assert_eq!(ran.code, Some(101));
    assert!(said[0].starts_with("patience x2 "), "{said:?}");
    assert!(
        first.is_some_and(|line| line.starts_with("error[copy-start-failed]: ")
            && line.contains("could not start the run: 8 supervised runs are nested already")),
        "{said:?}"
    );

    // The same when `main` removes the variable, and the depth with it.
    let p = Project::new(&THREE);
    let ran = p.run("clear-env", &[]);
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert!(
        ran.said()[0]
            .contains("could not start the run: 32 runs of this binary with these arguments"),
        "{:?}",
        ran.said().first()
    );
    // Both causes of that many waiting runs, and what to do for each.
    for words in [
        "Either the code before the run removes the variable GCT_SUPERVISED_RUN, so that each \
         copy starts another: stop removing it.",
        "Or that many runs of this binary were started at once: start fewer at once.",
    ] {
        assert!(ran.said()[0].contains(words), "{:?}", ran.said().first());
    }
    followed_by(&ran, 32);
    assert_eq!(p.read("starts.log").lines().count(), 33);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

/// While the copy has not taken the run's file, the supervisor keeps the
/// file's time fresh: that is how a waiting run is told from a leftover.
fn a_waiting_run_keeps_its_file_fresh() {
    let p = Project::new(&THREE);
    let child = p
        .command("slow-main", &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(3500));
    let names = p.left_in_tmp();
    assert_eq!(names.len(), 1, "{names:?}");
    let changed = fs::metadata(p.tmp().join(&names[0])).unwrap().modified();
    let age = changed.unwrap().elapsed().unwrap_or_default();
    p.write("go-on", "");
    Ran::of(child.wait_with_output().unwrap()).is(0, &[]);
    assert!(age < Duration::from_millis(2500), "{age:?}");
}

/// A check of the runner's own that failed is not a green run, whatever then
/// ends the process with 0 (D17, D134).
fn a_failed_check_then_an_exit_with_0() {
    // For a file whose check had not run: a refusal on record is all that is known.
    let ended = stopped("ended with code 0", "");
    // A step that no definition binds: the binding guard fails, and the
    // scenario itself is ignored.
    let unbound = format!(
        "{}\n  Scenario: unbound\n    Given nobody wrote this step\n",
        feature_text("The counter", &[("one", "later 0")])
    );
    // A feature file that does not parse: none of its scenarios is counted.
    let broken = "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n";
    let binding = "counter :: step definitions are complete and unambiguous";
    let failures = [
        ("counter", unbound.as_str(), binding),
        ("Aa", broken, "Aa :: parses"),
    ];
    for (name, text, check) in failures {
        for mode in ["plain", "manifest"] {
            let p = Project::new(&[("one", "later 0")]).with_a_long_last_check();
            p.write(&format!("features/{name}.feature"), text);
            let ran = until_the_exit_came_first(&p, mode, Some(OLDER));
            ran.is(101, &[&after_check(check)]);
            assert!(ran.stdout.contains("... FAILED"), "{}", ran.stdout);
            assert_eq!(p.read(MANIFEST), OLDER);
        }
    }
    // A file that does not parse, whose check had not run yet: the file is on
    // record, so the run was red already, with a manifest asked for or not.
    let p = Project::new(&[("one", "later 0")]).with_a_long_last_check();
    p.write("features/zz.feature", broken);
    // Come later, that check has run and failed, as in the cases above.
    let zz = "zz :: parses";
    until_the_exit_came_before(&p, "plain", zz).is(101, &[&ended]);
    until_the_exit_came_before(&p, "manifest", zz).is(101, &[&ended]);
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// A folder with no feature file is on record: its check failed, not yet run or
/// left out, an exit with 0 is never followed by a green run (D17, D134,
/// D176). The line names the check where it has failed, and is
/// that of a run that was red already where it has not.
#[cfg(target_os = "linux")]
fn a_folder_fault_then_an_exit_with_0() {
    // Room for the trial's own lines, not for the report of the failure.
    const AFTER_THE_CHECK: usize = 90;
    let p = Project::new(&THREE);
    fs::remove_file(p.dir.join("features/counter.feature")).unwrap();
    let ended = stopped("ended with code 0", "");
    for mode in ["plain", "manifest"] {
        let ran = blocked_at(&p, p.command(mode, &[]), AFTER_THE_CHECK);
        assert!(ran.stdout.contains("... FAILED"), "{}", ran.stdout);
        // The check has run and failed: the line names it. Below, none has.
        ran.is(101, &[&after_check("the feature directory is empty")]);
    }
    blocked_at_once(&p, p.command("manifest", &[])).is(101, &[&ended]);
    blocked_at_once(&p, p.command("plain", &[])).is(101, &[&ended]);
    blocked_at_once(&p, p.command("plain", &["--list"])).is(101, &[&ended]);
    blocked_at_once(&p, p.command("manifest", &["--list"])).is(101, &[&ended]);
    // Neither is a full run: no manifest is owed, whatever was asked for.
    blocked_at_once(&p, p.command("manifest", &["--bench"])).is(101, &[&ended]);
    blocked_at_once(&p, p.command("manifest", &["--skip", "nothing"])).is(101, &[&ended]);

    // The same for a `--list` run with a file that does not parse.
    let p = Project::new(&[]);
    p.write(
        "features/zz.feature",
        "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n",
    );
    p.write(MANIFEST, OLDER);
    blocked_at_once(&p, p.command("manifest", &["--list"]))
        .is(101, &[&stopped("ended with code 0", "")]);
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// A refused feature file, then an exit with 0: on record, so never green.
fn a_refused_file_then_an_exit_with_0() {
    let p = Project::new(&[("one", "later 0")]).with_a_long_last_check();
    p.write("features/Aa.feature", "Feature: A\u{200B}\n");
    until_the_exit_came_first(&p, "plain", None).is(101, &[&after_check("Aa :: parses")]);
}

/// A panic outside the steps, here a World's `default`, fails its scenario as
/// it did with no supervisor, and counts as a failure for an exit after it.
fn a_panic_outside_the_steps() {
    let p = Project::new(&[("one", "nothing")]);
    let ran = p.run("bad-world", &IN_ORDER);
    ran.is(101, &[]);
    assert!(
        ran.stdout
            .contains("test result: FAILED. 2 passed; 1 failed"),
        "{}",
        ran.stdout
    );
    let p = Project::new(&[("one", "nothing"), ("two", "later 0")]).with_a_long_last_check();
    let line = early_short("after the scenario \"The counter :: one\" had failed");
    until_the_exit_came_first(&p, "bad-world", None).is(101, &[&line]);
}

/// A run that `main` starts before its own, which differs from it only in its
/// arguments (their number, or their words alone), only in its binary, or only
/// in the name of one variable, does not
/// take the run's file. Windows takes two names that differ in letter case only
/// for one, so no process can be told apart by them there.
fn a_run_started_first_is_not_the_copy() {
    let mut modes = vec!["args-first", "words-first", "other-first", "name-first"];
    if cfg!(unix) {
        modes.extend(["case-first", "case-instead"]);
    }
    for mode in modes {
        let p = Project::new(&THREE);
        fs::copy(std::env::current_exe().unwrap(), p.dir.join("other-binary")).unwrap();
        // As many words as the run started first is given, and other ones.
        let args: &[&str] = if mode == "words-first" {
            &["--test-threads", "2"]
        } else {
            &[]
        };
        p.run(mode, args).is(0, &[]);
        let said = p.read("inner.txt");
        assert!(said.starts_with("code Some(0)\n"), "{mode}: {said}");
        assert_eq!(p.left_in_tmp(), Vec::<String>::new());
    }
}

/// A variable that the test binary is given twice reaches the copy once, and
/// the copy knows itself all the same. std's own `Command` gives no variable
/// twice. bash does: it passes on a variable whose name it cannot use, and
/// then the function it exports under that name.
#[cfg(target_os = "linux")]
fn a_variable_given_twice() {
    let p = Project::new(&THREE);
    let by_bash = |program: &[&str]| {
        let given = "twice() { :; }; export -f twice; exec \"$@\"";
        let mut cmd = p.command_of("bash".as_ref(), "manifest", &["-c", given, "bash"]);
        cmd.args(program).env("BASH_FUNC_twice%%", "no function");
        Ran::of(cmd.output().expect("run bash"))
    };
    // Counted and not shown: the evidence of a red case prints this output.
    let count = ["grep", "-zc", "^BASH_FUNC_twice%%=", "/proc/self/environ"];
    assert_eq!(by_bash(&count).stdout, "2\n", "bash gave it once");
    p.write(MANIFEST, OLDER);
    let exe = std::env::current_exe().unwrap();
    by_bash(&[exe.to_str().expect("a path in UTF-8")]).is(0, &[]);
    let passed = [("one", "passed"), ("three", "passed"), ("two", "passed")];
    assert_eq!(p.read(MANIFEST), rows(&passed));
    assert_eq!(p.read("starts.log"), "start\nstart\n", "one copy");
}

/// The variable set by hand: a depth no run writes, and a path that is no
/// file.
fn the_variable_set_by_hand() {
    let p = Project::new(&THREE);
    for (value, why) in [
        ("4294967295:/nope".to_string(), "nested already"),
        (format!("1:{}", p.dir.display()), "cannot be taken"),
    ] {
        let mut cmd = p.command("plain", &[]);
        let ran = Ran::of(cmd.env("GCT_SUPERVISED_RUN", &value).output().expect("run"));
        assert_eq!(ran.code, Some(101), "{value}: {}", ran.stderr);
        assert!(
            ran.said().len() == 1 && ran.said()[0].contains(why),
            "{value}: {:?}",
            ran.said()
        );
        assert_eq!(ran.stdout, "", "no trial ran");
    }
    // A pipe would be read for ever: refused before it is opened.
    #[cfg(target_os = "linux")]
    {
        let pipe = p.tmp().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("run mkfifo").success());
        let mut cmd = p.command_of(std::path::Path::new("timeout"), "plain", &[]);
        cmd.arg("30").arg(std::env::current_exe().unwrap());
        cmd.env("GCT_SUPERVISED_RUN", format!("1:{}", pipe.display()));
        let ran = Ran::of(cmd.output().expect("run"));
        assert_eq!(ran.code, Some(101), "{}", ran.stderr);
        assert!(
            ran.said()[0].contains("cannot be taken"),
            "{:?}",
            ran.said()
        );
    }
}

/// Started with SIGCHLD ignored, the system does not say how the copy ended:
/// the run is red, and the line does not claim that nothing ran.
#[cfg(target_os = "linux")]
fn a_wait_that_fails() {
    let p = Project::new(&THREE);
    let mut cmd = p.command_of(std::path::Path::new("env"), "manifest", &[]);
    cmd.arg("--ignore-signal=CHLD")
        .arg(std::env::current_exe().unwrap());
    p.write(MANIFEST, OLDER);
    let ran = Ran::of(cmd.output().expect("run env"));
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert!(ran.stdout.contains("test result: ok."), "{}", ran.stdout);
    ran.is(101, &["error[copy-end-unknown]: the supervised copy ran, but the system does not say how it ended: No child processes (os error 10). The run is red and places no manifest. On Unix, do not start the test binary with the signal SIGCHLD ignored, and let no code in main wait for a process it did not start."]);
    assert_eq!(p.read(MANIFEST), OLDER);
    assert!(p.dir.join(format!("{MANIFEST}.pending")).exists());
}

/// Standard error cannot be written where the line of an end that is not known
/// is to be said: it does not unwind out of `run()`, so a `main` that catches
/// what leaves it cannot turn the run green.
#[cfg(target_os = "linux")]
fn an_end_unknown_that_cannot_be_said_leaves_the_run_red() {
    let p = Project::new(&THREE);
    let mut cmd = p.command_of(std::path::Path::new("env"), "swallow", &[]);
    cmd.arg("--ignore-signal=CHLD")
        .arg(std::env::current_exe().unwrap());
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    cmd.stderr(full);
    let ran = Ran::of(cmd.output().expect("run env"));
    assert!(ran.stdout.contains("test result: ok."), "{}", ran.stdout);
    assert_eq!(ran.code, Some(101), "{}", ran.stdout);
}

/// A run's file a killed supervisor left misleads no later run.
fn a_file_left_by_an_earlier_run() {
    let p = Project::new(&[("closed", "exit 0")]);
    let left = p
        .tmp()
        .join("gherkin-cargo-test-features-0f8fad5b-d9cb-469f-a165-70867728950e.run");
    let text = "gherkin-cargo-test run 1 0f8fad5b-d9cb-469f-a165-70867728950e x\nplan 2\nstart 1 The counter :: saved\n";
    fs::write(&left, text).unwrap();
    let line = early("while the scenario \"The counter :: closed\" was running");
    p.run("plain", &[]).is(101, &[&line]);
    // Also when the variable of that run is still set.
    let mut cmd = p.command("plain", &[]);
    cmd.env("GCT_SUPERVISED_RUN", format!("1:{}", left.display()));
    Ran::of(cmd.output().unwrap()).is(101, &[&line]);
    assert_eq!(fs::read_to_string(&left).unwrap(), text, "not touched");
}

/// Two processes open one run's file, and the other removes its name first:
/// this one is no copy, and supervises itself. The file is made long, so that
/// the name can be removed while this process still reads it; a try in which
/// this process came first is seen and shows nothing.
#[cfg(target_os = "linux")]
fn a_run_file_another_process_takes_first() {
    const LONG: u64 = 256 * 1024 * 1024;
    // The first line of a run of this binary, with no argument.
    let p = Project::new(&THREE);
    let first = p
        .command("slow-main", &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    while p.left_in_tmp().is_empty() || p.read("starts.log").lines().count() < 2 {
        assert!(began.elapsed() < Duration::from_secs(60), "never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    let head = fs::read(p.tmp().join(&p.left_in_tmp()[0])).unwrap();
    p.write("go-on", "");
    Ran::of(first.wait_with_output().unwrap()).is(0, &[]);
    assert!(head.ends_with(b"\n"), "the first line, whole");

    let file = fs::canonicalize(p.tmp()).unwrap().join("shared.run");
    for _ in 0..20 {
        fs::write(&file, &head).unwrap();
        let long = fs::OpenOptions::new().write(true).open(&file).unwrap();
        long.set_len(LONG).unwrap();
        drop(long);
        fs::remove_file(p.dir.join("starts.log")).unwrap();
        let mut child = p
            .command("plain", &[])
            .env("GCT_SUPERVISED_RUN", format!("1:{}", file.display()))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Until it holds the file open.
        let held = std::path::PathBuf::from(format!("/proc/{}/fd", child.id()));
        let opened = loop {
            let open = fs::read_dir(&held).is_ok_and(|fds| {
                fds.flatten()
                    .any(|fd| fs::read_link(fd.path()).is_ok_and(|to| to == file))
            });
            if open || child.try_wait().unwrap().is_some() {
                break open;
            }
        };
        let removed = fs::remove_file(&file).is_ok();
        let ran = Ran::of(child.wait_with_output().unwrap());
        if !(opened && removed) {
            continue;
        }
        ran.is(0, &[]);
        assert_eq!(p.read("starts.log"), "start\nstart\n", "a copy of its own");
        assert_eq!(p.left_in_tmp(), Vec::<String>::new());
        return;
    }
    panic!("in 20 tries the file was never taken while the process read it");
}

/// What a run leaves in the project's folders (D132).
fn what_a_run_leaves() {
    for (scenarios, code, status) in [
        (THREE, 0, "passed"),
        ([("one", "fail"), THREE[1], THREE[2]], 101, "failed"),
    ] {
        let p = Project::new(&scenarios);
        p.write(MANIFEST, OLDER);
        let mut want = p.files();
        p.run("manifest", &[]).is(code, &[]);
        let manifest = rows(&[("one", status), ("three", "passed"), ("two", "passed")]);
        for (name, text) in &mut want {
            if name == MANIFEST {
                text.clone_from(&manifest);
            }
        }
        assert_eq!(p.files(), want);
        assert_eq!(p.left_in_tmp(), Vec::<String>::new());
    }
}

fn a_pending_name_that_is_not_the_runners() {
    let p = Project::new(&THREE);
    p.write(PENDING, "my own notes");
    p.write(MANIFEST, OLDER);
    let before = p.files();
    let ran = p.run("manifest", &[]);
    assert_eq!(ran.code, Some(101));
    assert!(ran.stdout.contains(FOREIGN), "{}", ran.stdout);
    assert!(
        ran.stdout.contains("0 passed; 1 failed"),
        "no scenario runs: {}",
        ran.stdout
    );
    assert_eq!(p.files(), before);
    // A selection does not hide it, and `--list` says it too.
    for args in [&["one"][..], &["--list"]] {
        p.run("manifest", args).is(101, &[FOREIGN]);
    }
    // The unsupervised seam writes nothing and so does not look.
    p.run("seam", &[])
        .is(0, &[&unsupervised("__unsupervised_run_with")]);
    assert_eq!(p.files(), before);

    // A file that takes the name while the run goes on.
    let p = Project::new(&[("one", "foreign")]);
    p.write(MANIFEST, OLDER);
    p.run("manifest", &[]).is(101, &[FOREIGN]);
    assert_eq!(
        (p.read(PENDING), p.read(MANIFEST)),
        ("my own notes".into(), OLDER.into())
    );
}

fn a_manifest_that_cannot_be_placed() {
    // Its place is a folder that is not empty: written, and not moved in.
    let p = Project::new(&THREE);
    fs::create_dir(p.dir.join(MANIFEST)).unwrap();
    p.write(&format!("{MANIFEST}/inside"), "x");
    let ran = p.run("manifest", &[]);
    assert_eq!(ran.code, Some(101));
    let said = ran.said();
    let start = format!("{MANIFEST}: error[manifest-placing-failed]: the manifest could not be placed when the process ended: ");
    let end = ". The run is red. Make the manifest's path one this process can write, a file in a folder that exists, and run again.";
    assert!(
        said.len() == 1 && said[0].starts_with(&start) && said[0].ends_with(end),
        "{said:?}"
    );
    assert!(
        ran.stdout.contains("test result: ok."),
        "every trial passed"
    );
    // The record stays.
    assert_eq!(pending_run_id(&p).len(), 36);
}

/// The system's reason can hold a line feed, here from a folder's name: the
/// runner's line stays one line, cut at the end of the reason's first.
#[cfg(unix)]
fn a_placing_fault_of_several_lines() {
    let p = Project::new(&THREE);
    std::os::unix::fs::symlink("no\nsuch/m.ndjson", p.dir.join(MANIFEST)).unwrap();
    let ran = p.run("manifest", &[]);
    assert_eq!(ran.code, Some(101));
    let line = format!(
        "{PREFIX}{MANIFEST}: error[manifest-placing-failed]: the manifest could not be placed when the process ended: cannot read the folder {}/features/no. The run is red. Make the manifest's path one this process can write, a file in a folder that exists, and run again.\n",
        fs::canonicalize(&p.dir).unwrap().display()
    );
    assert_eq!(ran.stderr, line, "the whole of standard error");
}

/// `copy-report-failed` as the copy says it under a limit on a file's size.
#[cfg(target_os = "linux")]
const NO_REPORT: &str = "error[copy-report-failed]: the supervised copy cannot write its report to the run's file in the system's temporary folder: File too large (os error 27). The run is red: what is not reported cannot be judged. Make sure that this process can write there (a full disk or a limit on file size prevents it), and run again.";

/// The copy's last report cannot be written (the system's limit on a file's
/// size stands for a full disk): every trial passed, and the run is red.
#[cfg(target_os = "linux")]
fn a_last_report_that_cannot_be_written() {
    let p = Project::new(&[("one", "nothing")]);
    // Past the limit a write fails, as the signal that would end the process
    // is ignored.
    let run = |limit: usize| {
        let mut cmd = p.command_of(std::path::Path::new("env"), "plain", &[]);
        cmd.args(["--ignore-signal=XFSZ", "prlimit"])
            .arg(format!("--fsize={limit}"))
            .arg(std::env::current_exe().unwrap())
            .args(IN_ORDER);
        let _ = fs::remove_file(p.dir.join("starts.log"));
        Ran::of(cmd.output().expect("run env"))
    };
    // The smallest limit under which the run is green: all its reports fit.
    let (mut red, mut green) = (0, 4096);
    run(green).is(0, &[]);
    while green - red > 1 {
        let limit = (red + green) / 2;
        match run(limit).code {
            Some(0) => green = limit,
            _ => red = limit,
        }
    }
    // One byte less: the last report alone is cut short.
    let ran = run(red);
    assert!(
        ran.stdout.contains("test result: ok."),
        "every trial passed and was reported: {}",
        ran.stdout
    );
    ran.is(
        101,
        &[NO_REPORT, &stopped("ended with code 101", " with code 101")],
    );
}

/// The same fault in the two other places it is seen, a scenario's report and
/// the report that carries the manifest: the copy says the line once and ends
/// there, and no pending file of this run is left.
#[cfg(target_os = "linux")]
fn a_scenario_or_manifest_report_that_cannot_be_written() {
    let p = Project::new(&THREE);
    let run = |mode: &str, limit: usize| {
        let mut cmd = p.command_of(std::path::Path::new("env"), mode, &[]);
        cmd.args(["--ignore-signal=XFSZ", "prlimit"])
            .arg(format!("--fsize={limit}"))
            .arg(std::env::current_exe().unwrap())
            .args(IN_ORDER);
        let _ = fs::remove_file(p.dir.join("starts.log"));
        Ran::of(cmd.output().expect("run env"))
    };
    let smallest_green = |mode: &str| {
        let (mut red, mut green) = (0, 8192);
        run(mode, green).is(0, &[]);
        while green - red > 1 {
            let limit = (red + green) / 2;
            match run(mode, limit).code {
                Some(0) => green = limit,
                _ => red = limit,
            }
        }
        green
    };
    // The first limit, going down, under which a trial's own report fails.
    let in_a_test = (0..smallest_green("plain"))
        .rev()
        .map(|limit| run("plain", limit))
        .find(|ran| !ran.stdout.contains("test result: "))
        .expect("a limit that ends the run at a trial");
    assert!(
        in_a_test.stdout.contains("test The counter ::"),
        "{}",
        in_a_test.stdout
    );
    in_a_test.is(
        101,
        &[NO_REPORT, &stopped("ended with code 101", " with code 101")],
    );
    // Room for every report but the last byte of the manifest's: the last
    // report, `finished 0` and its line feed, is 11 bytes.
    p.write(MANIFEST, OLDER);
    let limit = smallest_green("manifest") - 12;
    p.write(MANIFEST, OLDER);
    // A probe of the search whose last report was cut left its pending file.
    // Which probe came last depends on the length of the project's path.
    let _ = fs::remove_file(p.dir.join(PENDING));
    let before = p.files();
    let ran = run("manifest", limit);
    assert!(ran.stdout.contains("test result: ok."), "{}", ran.stdout);
    ran.is(
        101,
        &[NO_REPORT, &stopped("ended with code 101", " with code 101")],
    );
    assert_eq!(p.files(), before, "the older manifest, and no pending file");
}

/// Unit E, E4: a report that cannot be written ends the copy red at once, also
/// where nothing would have said so later. A refusal whose report is lost,
/// then an exit with 0 after the last scenario; and a first report under a
/// panic hook that prints nothing.
#[cfg(target_os = "linux")]
fn a_report_that_is_lost_ends_the_copy_at_once() {
    let ignored = |p: &Project, mode: &str| {
        let mut cmd = p.command_of(std::path::Path::new("env"), mode, &[]);
        cmd.arg("--ignore-signal=XFSZ")
            .arg(std::env::current_exe().unwrap())
            .args(IN_ORDER);
        p.unread(&mut cmd)
    };
    let lines = [NO_REPORT, &stopped("ended with code 101", " with code 101")];
    let p = Project::new(&[("first", "unreported-refusal"), ("saved", "stall 0")]);
    let ran = ignored(&p, "plain");
    ran.is(101, &lines);
    assert!(
        !ran.stdout.contains("The counter :: saved ..."),
        "{}",
        ran.stdout
    );
    let p = Project::new(&THREE);
    let ran = ignored(&p, "no-first-report quiet-hook");
    ran.is(101, &lines);
    assert!(!ran.stdout.contains("test The counter"), "{}", ran.stdout);
}

/// A thread that is held for good does not keep the copy from its end: one
/// that holds the lock of standard error, so that the line cannot be said, and
/// one that a destructor of the copy's exit waits for. The copy is aborted
/// after a bound.
#[cfg(target_os = "linux")]
fn a_lost_report_ends_the_copy_also_where_a_thread_is_held() {
    let aborted = stopped("was stopped by signal 6", "");
    for (action, lines) in [
        ("locked-refusal", vec![aborted.as_str()]),
        ("joined-refusal", vec![NO_REPORT, aborted.as_str()]),
    ] {
        let p = Project::new(&[("first", action)]);
        let mut cmd = p.command_of(std::path::Path::new("env"), "plain", &[]);
        cmd.arg("--ignore-signal=XFSZ")
            .arg(std::env::current_exe().unwrap())
            .args(IN_ORDER);
        let ran = within_a_minute(&mut cmd);
        let mut said = ran.stderr.lines().collect::<Vec<_>>();
        said.retain(|l| l.starts_with(PREFIX));
        let lines: Vec<_> = lines.iter().map(|l| format!("{PREFIX}{l}")).collect();
        assert_eq!(
            (ran.code, said),
            (Some(101), lines.iter().map(String::as_str).collect()),
            "{action}: {}{}",
            ran.stdout,
            ran.stderr
        );
    }
}

/// A report that fails while the process is already ending with its own code
/// (a destructor of the main thread stands for a project's `exit`): the run is
/// red all the same, and its older manifest stays.
#[cfg(target_os = "linux")]
fn a_report_lost_while_the_copy_is_ending_leaves_the_run_red() {
    let green = stopped("ended with code 0", "");
    let red = stopped("ended with code 101", " with code 101");
    for (step, mode, end) in [
        ("nothing", "late-report", &green),
        ("nothing", "late-report manifest", &green),
        ("fail", "late-report manifest", &red),
    ] {
        let p = Project::new(&[("one", step)]);
        p.write(MANIFEST, OLDER);
        let mut cmd = p.command_of(std::path::Path::new("env"), mode, &[]);
        cmd.arg("--ignore-signal=XFSZ")
            .arg(std::env::current_exe().unwrap())
            .args(IN_ORDER);
        Ran::of(cmd.output().expect("run env")).is(101, &[NO_REPORT, end]);
        assert_eq!(p.read(MANIFEST), OLDER, "{step} {mode}");
    }
}

/// The line of a `@todo` scenario quotes the first line of its failure, and no
/// later one.
fn a_todo_line_quotes_the_first_line_of_the_failure() {
    let p = Project::new(&[("one", "nothing")]);
    p.write(
        "features/owed.feature",
        "Feature: Owed\n\n  @todo\n  Scenario: owed\n    Given it does \"fail-lines\"\n",
    );
    let ran = p.run("plain", &[]);
    ran.is(0, &[]);
    let line = "@todo \"Owed :: owed\" fails as declared — gating nothing until it passes: step `Given it does \"fail-lines\"` (feature line 5) failed: it fails";
    let quoted: Vec<&str> = ran
        .stderr
        .lines()
        .skip_while(|l| !l.contains("fails as declared"))
        .collect();
    assert_eq!(quoted.first(), Some(&line), "{}", ran.stderr);
    // The panic hook prints the whole failure before the line: not after it.
    assert!(
        !quoted.iter().any(|l| l.contains("the second line")),
        "{}",
        ran.stderr
    );
}

/// The line of a `@todo` scenario that fails as declared is printed inside its
/// trial and written as every other line of the runner is: a standard error
/// that cannot be written loses it, and the scenario counts as it did. The
/// code a run ends with does not depend on whether the line can be written.
#[cfg(target_os = "linux")]
fn a_todo_line_that_cannot_be_written_changes_nothing() {
    let p = Project::new(&[("one", "nothing")]);
    p.write(
        "features/owed.feature",
        "Feature: Owed\n\n  @todo\n  Scenario: owed\n    Given it does \"fail\"\n",
    );
    let written = p.run("manifest", &[]);
    written.is(0, &[]);
    let line = "@todo \"Owed :: owed\" fails as declared — gating nothing until it passes: ";
    let failure = "step `Given it does \"fail\"` (feature line 5) failed: it fails";
    let lines: Vec<&str> = written
        .stderr
        .split_inclusive('\n')
        .filter(|l| l.contains("fails as declared"))
        .collect();
    assert_eq!(lines, [format!("{line}{failure}\n")], "{}", written.stderr);
    let manifest = p.read(MANIFEST);
    assert!(
        manifest.contains(r#""title":"owed","status":"todo""#),
        "{manifest}"
    );
    p.write(MANIFEST, OLDER);
    let mut cmd = p.command("manifest", &[]);
    cmd.stderr(full_device());
    let ran = Ran::of(cmd.output().expect("start a run"));
    assert_eq!(ran.code, Some(0), "{}", ran.stdout);
    assert_eq!(p.read(MANIFEST), manifest);
}

/// The copy cannot write the manifest whole (the same limit on a file's size):
/// the run is red, the older manifest stays, and the part that was written is
/// not left beside it. Long file names make the manifest larger than the limit
/// and the reports smaller.
#[cfg(target_os = "linux")]
fn a_manifest_that_cannot_be_written_whole() {
    let p = Project::new(&[("one", "nothing")]);
    p.write(MANIFEST, OLDER);
    let long = format!("features/{}.feature", "n".repeat(200));
    let titles: Vec<String> = (0..120).map(|n| format!("s{n}")).collect();
    let scenarios: Vec<_> = titles.iter().map(|t| (t.as_str(), "nothing")).collect();
    p.write(&long, &feature_text("Long", &scenarios));
    let before = p.files();
    let mut cmd = p.command_of(std::path::Path::new("env"), "manifest", &[]);
    cmd.args(["--ignore-signal=XFSZ", "prlimit", "--fsize=16384"])
        .arg(std::env::current_exe().unwrap());
    let ran = Ran::of(cmd.output().expect("run env"));
    assert!(ran.stdout.contains("test result: ok."), "{}", ran.stdout);
    let said = ran.said();
    assert_eq!((ran.code, said.len()), (Some(101), 1), "{said:?}");
    assert!(
        said[0].starts_with(&format!("{MANIFEST}: error[manifest-placing-failed]: "))
            && said[0].contains(": cannot write ")
            && said[0].contains("File too large (os error 27)"),
        "{said:?}"
    );
    assert_eq!(p.files(), before, "the older manifest, and no other file");
}

/// Runs of one manifest at once: each is green, and the manifest is whole.
fn runs_at_once() {
    let p = Project::new(&THREE);
    let runs: Vec<Child> = (0..6)
        .map(|_| {
            p.command("manifest", &[])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for run in runs {
        Ran::of(run.wait_with_output().unwrap()).is(0, &[]);
    }
    assert_eq!(
        p.read(MANIFEST),
        rows(&[("one", "passed"), ("three", "passed"), ("two", "passed")])
    );
    assert!(!p.dir.join(PENDING).exists());
}

fn the_copy_has_the_standard_input() {
    let p = Project::new(&[("one", "stdin hello there")]);
    let mut child = p
        .command("plain", &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"hello there")
        .unwrap();
    Ran::of(child.wait_with_output().unwrap()).is(0, &[]);
}

/// A project whose `sub` and `sub/sub` hold the same feature file and an older
/// manifest each: where a `main` that moves by `sub` is meant to be, and where
/// its copy gets to by moving again.
fn a_project_with_two_folders_down() -> Project {
    let p = Project::new(&THREE);
    let text = p.read("features/counter.feature");
    for folder in ["sub/features", "sub/sub/features"] {
        fs::create_dir_all(p.dir.join(folder)).unwrap();
        p.write(&format!("{folder}/counter.feature"), &text);
        p.write(&format!("{folder}/run-manifest.ndjson"), OLDER);
    }
    p.write(MANIFEST, OLDER);
    p
}

const CAUSE_OF_A_MOVE: &str = " could not start the run: it reached run() in the working folder ";

/// The run is refused for the working folder its copy reached `run()` in: one
/// line, no scenario, nothing written. Gives the folder the line names.
fn moved_again(p: &Project, ran: &Ran) -> String {
    moved_again_of(p, ran, &own_name())
}

/// The name of this test binary's file, as the line names it.
fn own_name() -> String {
    let exe = std::env::current_exe().expect("own path");
    exe.file_name().unwrap().to_string_lossy().into_owned()
}

/// `moved_again` for a run of the binary of this name.
#[track_caller]
fn moved_again_of(p: &Project, ran: &Ran, name: &str) -> String {
    let start = format!("error[copy-start-failed]: the supervised copy of {name}{CAUSE_OF_A_MOVE}");
    let end = ", not the folder the first process was in. The code before run() runs in both processes, and the second one starts in the folder the first one had reached. Let main take every path it uses, and the folder it changes to, from env!(\"CARGO_MANIFEST_DIR\") or from another fixed path, and none from the working folder. This run ran no scenario; the runner never runs without supervision. Fix the cause named and run again.";
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert_eq!(ran.stdout, "", "no scenario's name, no trial");
    assert_eq!(ran.stderr.lines().count(), 1, "{}", ran.stderr);
    let said = ran.said();
    assert!(
        said.len() == 1 && said[0].starts_with(&start) && said[0].ends_with(end),
        "{said:?}"
    );
    let folder = &said[0][start.len()..];
    // The first process logged its start here. That the copy, which started
    // in the folder `main` had moved to, got as far as `run()` shows in the
    // line, which names the folder it then moved to.
    assert_eq!(p.read("starts.log"), "start\n");
    for (name, text) in p.files() {
        assert!(!name.ends_with(".pending"), "{name}");
        assert!(!name.ends_with(DEFINER_TRACE), "a definer ran: {name}");
        if name.ends_with(".ndjson") {
            assert_eq!(text, OLDER, "{name}");
        }
    }
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
    folder.strip_suffix(end).expect("the folder").to_string()
}

/// The same folder by another spelling is the same folder.
fn same_folder(shown: &str, want: &std::path::Path) {
    assert_eq!(
        fs::canonicalize(shown).expect("a folder"),
        fs::canonicalize(want).expect("a folder")
    );
}

/// A move that does not depend on the working folder is made twice to the same
/// end, and the run is as it was.
fn a_move_by_an_absolute_path() {
    let p = Project::new(&THREE).with_inner(&[("there", "nothing")]);
    let mut cmd = p.command("manifest moves-absolute", &[]);
    cmd.env("GCT_MOVE_TO", p.dir.join("inner"));
    let ran = Ran::of(cmd.output().unwrap());
    ran.is(0, &[]);
    assert!(ran.stdout.contains("Inner :: there"), "{}", ran.stdout);
    // The trace a refused run may not leave is one that a run does leave.
    assert_eq!(p.read("inner/definer.log"), "");
    assert_eq!(
        p.read("inner/features/run-manifest.ndjson"),
        "{\"run-manifest\":1}\n{\"file\":\"inner.feature\",\"title\":\"there\",\"status\":\"passed\"}\n"
    );
}

/// A move that depends on the working folder, by a relative path or by one
/// joined to it, is made again by the copy, and the folder so reached holds the
/// same feature files: refused.
fn a_move_that_depends_on_the_working_folder() {
    for mode in ["manifest moves-relative", "manifest moves-joined"] {
        let p = a_project_with_two_folders_down();
        let shown = moved_again(&p, &p.run(mode, &[]));
        same_folder(&shown, &p.dir.join("sub/sub"));
    }
}

/// README, "A supervised run": where the second change finds no folder, it
/// fails in `main` itself, and the run ends as for any copy that ended early.
/// A `main` that ignores the error stays in one folder, and the run goes on.
fn a_move_that_cannot_be_made_twice() {
    let p = Project::new(&THREE);
    fs::create_dir_all(p.dir.join("sub/features")).unwrap();
    p.write(
        "sub/features/counter.feature",
        &p.read("features/counter.feature"),
    );
    let ran = p.run("manifest moves-relative", &[]);
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert_eq!(ran.stdout, "", "no trial ran");
    assert!(ran.stderr.contains("change the folder"), "{}", ran.stderr);
    let said = ran.said();
    assert!(
        said.len() == 1
            && said[0].starts_with(
                "error[copy-stopped]: the supervised copy ended with code 101 before it finished."
            ),
        "{}",
        ran.stderr
    );

    let ran = p.run("manifest moves-ignored", &[]);
    ran.is(0, &[]);
    assert!(
        p.read("sub/features/run-manifest.ndjson").contains("three"),
        "{}",
        ran.stdout
    );
    assert!(!p.dir.join(MANIFEST).exists(), "the run was in `sub`");
}

/// A folder's name with a line feed does not break the line in two.
#[cfg(unix)]
fn a_move_into_a_folder_with_a_line_feed_in_its_name() {
    let p = Project::new(&THREE);
    let text = p.read("features/counter.feature");
    for folder in ["a\nb/features", "a\nb/a\nb/features"] {
        fs::create_dir_all(p.dir.join(folder)).unwrap();
        p.write(&format!("{folder}/counter.feature"), &text);
    }
    let shown = moved_again(&p, &p.run("manifest moves-newline", &[]));
    assert!(shown.ends_with("/a\\nb/a\\nb"), "{shown}");
}

/// Nor does a line feed in the name of the binary's file, which the same line
/// names, without the folders that lead to it.
#[cfg(unix)]
fn a_move_by_a_binary_with_a_line_feed_in_its_name() {
    let p = a_project_with_two_folders_down();
    let folder = p.dir.with_file_name("bin\nfolder");
    fs::create_dir(&folder).unwrap();
    let exe = folder.join("a\nbinary");
    fs::copy(std::env::current_exe().unwrap(), &exe).expect("copy the binary");
    let ran = run_fresh(&mut p.command_of(&exe, "manifest moves-relative", &[]));
    moved_again_of(&p, &ran, "a\\nbinary");
}

/// The declared cost: a folder that each process makes afresh is another one in
/// the copy.
fn a_move_to_a_fresh_folder_in_each_process() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    let shown = moved_again(&p, &p.run("manifest moves-fresh", &[]));
    assert!(shown.contains("fresh-"), "{shown}");
    // The fresh folders stand beside the project's, where `moved_again` does
    // not look. Each holds what its `main` put there and nothing of a run.
    let mut fresh = 0;
    for entry in fs::read_dir(p.dir.parent().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("fresh-") {
            continue;
        }
        fresh += 1;
        let under = |dir: &std::path::Path| {
            let mut names: Vec<_> = fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                // The copy's `main` logs its start where it starts: in the
                // first process's folder.
                .filter(|n| n != "starts.log")
                .collect();
            names.sort();
            names
        };
        assert_eq!(under(&path), ["features"], "{name}");
        assert_eq!(under(&path.join("features")), ["counter.feature"], "{name}");
    }
    assert_eq!(fresh, 2, "one for each process");
}

/// The refusal comes before anything a selection does.
fn a_move_is_refused_under_every_selection() {
    for args in [
        &["--list"][..],
        &["one"],
        &["--exact", "The counter :: one"],
    ] {
        let p = a_project_with_two_folders_down();
        moved_again(&p, &p.run("manifest moves-relative", args));
    }
}

/// A working folder the copy cannot read is refused too.
#[cfg(target_os = "linux")]
fn a_working_folder_that_cannot_be_read() {
    let p = Project::new(&THREE);
    let text = p.read("features/counter.feature");
    fs::create_dir_all(p.dir.join("sub/sub")).unwrap();
    fs::create_dir(p.dir.join("sub/features")).unwrap();
    p.write("sub/features/counter.feature", &text);
    let ran = p.run("moves-relative moves-gone", &[]);
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert_eq!(ran.stdout, "", "no trial ran");
    let said = ran.said();
    assert!(
        said.len() == 1
            && said[0].starts_with("error[copy-start-failed]: ")
            && said[0].contains(" could not start the run: the working folder cannot be read: "),
        "{}",
        ran.stderr
    );
}

// --- The two processes run the same thing (unit P) --------------------------------

/// The variable that says which folder the `main` of `differ_mode` runs.
const FOLDER_VAR: &str = "GCT_FOLDER";

/// The definer of `differ_mode`, which leaves a trace in the package.
fn traced(reg: &mut StepRegistry<()>) {
    let package = PathBuf::from(std::env::var_os("GCT_PACKAGE").expect("the package"));
    fs::write(package.join(DEFINER_TRACE), "").expect("leave a trace");
    steps(reg);
}

/// A `main` whose two processes can come to `run()` with different things, one
/// way for each mode that begins `differ-`. Every definer leaves a trace.
fn differ_mode() {
    let Ok(mode) = std::env::var(CHILD_VAR) else {
        return;
    };
    let Some(way) = mode.strip_prefix("differ-") else {
        return;
    };
    let here = std::env::current_dir().expect("the working folder");
    let copy = std::env::var_os("GCT_SUPERVISED_RUN").is_some();
    let var = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    // Two paths that depend on nothing `main` does.
    let fixed = || var("GCT_PACKAGE").join("features");
    let manifest = || var("GCT_PACKAGE").join(MANIFEST);
    let away = || std::env::set_current_dir(var("GCT_PACKAGE").join("other")).expect("move");
    // A folder of this process's own, with a feature file of this text.
    let fresh = |text: String| {
        let folder = var("GCT_PACKAGE").with_file_name(format!("fresh-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a fresh folder");
        fs::write(folder.join("counter.feature"), text).expect("write the feature");
        folder
    };
    let bound = |dir: PathBuf| Features::new(dir).feature("counter", traced);
    let features = match way {
        // The folder taken from the working folder, then an absolute move.
        "abs" => {
            let dir = here.join("features");
            away();
            bound(dir).manifest(MANIFEST)
        }
        // The same by a relative move that the copy cannot make again.
        "relignore" => {
            let dir = here.join("features");
            let _ = std::env::set_current_dir("sub");
            bound(dir).manifest(MANIFEST)
        }
        // Only the manifest's path, or both paths with the same bytes in both
        // folders.
        "manonly" => {
            let manifest = here.join(MANIFEST);
            away();
            bound(fixed()).manifest(manifest)
        }
        "samefiles" => {
            let (dir, manifest) = (here.join("features"), here.join(MANIFEST));
            away();
            bound(dir).manifest(manifest)
        }
        // Names chosen by a file of the working folder.
        "wipscenarios" | "need" | "feature" => {
            let chosen = here.join("chosen").exists();
            away();
            let features = bound(fixed()).manifest(manifest());
            match way {
                "wipscenarios" => {
                    features.wip_scenarios("counter", [if chosen { "one" } else { "two" }])
                }
                "need" => {
                    let why = if chosen {
                        "One reason stands here."
                    } else {
                        "Another reason stands here."
                    };
                    features.need("absent", why, || true)
                }
                _ if chosen => features.feature("second", traced),
                _ => features,
            }
        }
        // The same text under another file name.
        "rename" => {
            if copy {
                let file = fixed().join("counter.feature");
                fs::rename(file, fixed().join("renamed.feature")).expect("rename");
            }
            bound(fixed()).manifest(manifest())
        }
        "wip" | "every" => {
            let chosen = here.join("chosen").exists();
            away();
            let mut features = bound(fixed()).manifest(manifest());
            if way == "every" {
                features = features.need("absent", "no host has it", || false);
            }
            match (way, chosen) {
                ("wip", true) => features.wip("counter"),
                ("every", true) => features.every_need_met(),
                _ => features,
            }
        }
        // All three at once.
        "all" => {
            let (dir, given) = (here.join("features"), here.join(MANIFEST));
            let chosen = here.join("chosen").exists();
            away();
            let features = bound(dir).manifest(given);
            if chosen {
                features.wip("counter")
            } else {
                features
            }
        }
        // A text that is not the same from one start to the next, and one that
        // is, each in a folder of this process's own.
        "freshtime" => bound(fresh(format!(
            "Feature: The counter\n  # {}\n  Scenario: one\n    Given it does \"nothing\"\n",
            std::process::id()
        ))),
        "freshsame" => bound(fresh(
            "Feature: The counter\n  Scenario: fresh\n    Given it does \"nothing\"\n".into(),
        )),
        "freshman" => {
            let folder = var("GCT_PACKAGE").with_file_name(format!("man-{}", std::process::id()));
            fs::create_dir_all(&folder).expect("a fresh folder");
            bound(fixed()).manifest(folder.join("run-manifest.ndjson"))
        }
        // A file saved between the two readings: the copy's `main` stands for
        // the editor.
        "race" => {
            if copy {
                let file = fixed().join("counter.feature");
                let text = fs::read_to_string(&file).expect("read");
                fs::write(file, text + "# saved\n").expect("save");
            }
            bound(fixed()).manifest(manifest())
        }
        // A file that can be read in the first process only.
        "unreadable" => {
            let extra = fixed().join("extra.feature");
            if copy {
                fs::remove_file(&extra).expect("remove");
                fs::create_dir(&extra).expect("a folder of its name");
            }
            bound(fixed()).manifest(manifest())
        }
        // The manifest's path, the same as written, leads elsewhere in the
        // copy: the folder that holds it is a link, or the file is.
        #[cfg(unix)]
        "linkfolder" | "linkfile" | "linknew" | "linkdangling" => {
            let package = var("GCT_PACKAGE");
            let (link, to) = match way {
                "linkfile" => (
                    package.join("link.ndjson"),
                    package.join("other/features/run-manifest.ndjson"),
                ),
                // A link that leads nowhere, beside the package.
                "linkdangling" => (
                    package.with_file_name("dangling"),
                    package.with_file_name("gone-in-the-copy"),
                ),
                _ => (package.join("link"), package.join("other/features")),
            };
            if copy {
                fs::remove_file(&link).expect("remove the link");
                std::os::unix::fs::symlink(to, &link).expect("link again");
            }
            let manifest = match way {
                "linkfile" => link,
                // In a folder that is not there when the processes compare.
                "linknew" => link.join("new/run-manifest.ndjson"),
                _ => link.join("run-manifest.ndjson"),
            };
            bound(fixed()).manifest(manifest)
        }
        // A link that leads nowhere through another link, which the copy
        // turns elsewhere; in "linkup" its target climbs out of that other one.
        #[cfg(unix)]
        "linkchain" | "linkup" => {
            let package = var("GCT_PACKAGE");
            if copy {
                let link = package.join("dirlink");
                fs::remove_file(&link).expect("remove the link");
                std::os::unix::fs::symlink(package.join("sub/features"), link).expect("link again");
            }
            bound(fixed()).manifest(package.join("dangling/run-manifest.ndjson"))
        }
        // One place by two spellings, in a folder that a definer makes.
        #[cfg(unix)]
        "samenew" => {
            let package = var("GCT_PACKAGE");
            let folder = if copy {
                "link/new"
            } else {
                "other/features/new"
            };
            let made = package.join("other/features/new");
            Features::new(fixed())
                .feature("counter", move |reg: &mut StepRegistry<()>| {
                    fs::create_dir_all(&made).expect("make the folder");
                    traced(reg)
                })
                .manifest(package.join(folder).join("run-manifest.ndjson"))
        }
        // One place by a link that leads nowhere and climbs out of another
        // one, and by its own spelling; a definer makes the folder.
        #[cfg(unix)]
        "sameup" => {
            let package = var("GCT_PACKAGE");
            let manifest = if copy { "other/new" } else { "dangling" };
            let made = package.join("other/new");
            Features::new(fixed())
                .feature("counter", move |reg: &mut StepRegistry<()>| {
                    fs::create_dir_all(&made).expect("make the folder");
                    traced(reg)
                })
                .manifest(package.join(manifest).join("run-manifest.ndjson"))
        }
        // The manifest itself is a link whose target climbs out of a link:
        // the writer takes that `..` from the target's text, so turning the
        // inner link elsewhere in the copy moves nothing.
        #[cfg(unix)]
        "upfile" => {
            let package = var("GCT_PACKAGE");
            if copy {
                let link = package.join("dirlink");
                fs::remove_file(&link).expect("remove the link");
                std::os::unix::fs::symlink(package.join("sub/features"), link).expect("link again");
            }
            bound(fixed()).manifest(package.join("link.ndjson"))
        }
        // The same names, given in another order by each process.
        "order" => {
            let mut names = ["counter", "second"];
            let mut titles = ["held", "also held"];
            if copy {
                names.reverse();
                titles.reverse();
            }
            names.iter().fold(
                Features::new(fixed()).wip_scenarios("counter", titles),
                |f, name| f.feature(name, traced),
            )
        }
        // Decision 13: in the second process only, `main` starts its own test
        // binary over another folder, and then ends or goes on.
        "d13-ends" | "d13-goes-on" => {
            let folder = var(FOLDER_VAR);
            // The second process only: its variable names the depth.
            let second = std::env::var("GCT_SUPERVISED_RUN").is_ok_and(|v| v.starts_with("1:"));
            if second && folder.as_os_str() == "features" {
                let out = Command::new(std::env::current_exe().expect("own path"))
                    .args(std::env::args_os().skip(1))
                    .env(FOLDER_VAR, "smoke")
                    .output()
                    .expect("start the inner run");
                keep_inner(&out);
                if way == "d13-ends" {
                    std::process::exit(0);
                }
            }
            bound(folder).manifest(MANIFEST)
        }
        // The same in every process: each copy hands its run's file to what it
        // starts. With a variable under a new name, the started run is its own.
        "self-every" | "self-cured" => {
            let folder = var(FOLDER_VAR);
            if folder.as_os_str() == "features" {
                let mut inner = Command::new(std::env::current_exe().expect("own path"));
                inner.args(std::env::args_os().skip(1));
                inner.env(FOLDER_VAR, "smoke");
                if way == "self-cured" {
                    inner.env("SUITE_STARTED", "1");
                }
                // Its lines stand in the output of this run, in their order.
                inner.status().expect("start the inner run");
            }
            bound(folder).manifest(MANIFEST)
        }
        _ => panic!("no way {way}"),
    };
    features.run()
}

/// The package of the cases below: `features` holds a broken scenario and an
/// older manifest, `other/features` and `sub/features` a passing one.
fn a_project_with_other_folders() -> Project {
    let p = Project::new(&[("one", "fail")]);
    p.write(MANIFEST, OLDER);
    for folder in ["other/features", "sub/features"] {
        fs::create_dir_all(p.dir.join(folder)).unwrap();
        p.write(
            &format!("{folder}/counter.feature"),
            &feature_text("Other", &[("in the other folder", "nothing")]),
        );
        p.write(&format!("{folder}/run-manifest.ndjson"), OLDER);
    }
    p
}

fn differing(p: &Project, way: &str, args: &[&str]) -> Command {
    let mut cmd = p.command(&format!("differ-{way}"), args);
    cmd.env("GCT_PACKAGE", &p.dir);
    cmd
}

const FILES: &str = "the feature files (their names or their text)";
const PLACE: &str = "the manifest's place";
const NAMES: &str =
    "the names given to .feature, .wip, .wip_scenarios or .need, or .every_need_met";

/// The run is refused because its two processes differ in `parts`: one line,
/// no definer, no scenario, nothing written.
#[track_caller]
fn not_the_same(p: &Project, ran: &Ran, parts: &[&str]) {
    let line = format!(
        "error[copy-start-failed]: the supervised copy of {} could not start the run: it was about to run something else than the first process. Not the same: {}. The code before run() runs in both processes. Let main take every path it uses from env!(\"CARGO_MANIFEST_DIR\") or from another fixed path, and none from the working folder, and write no feature file whose text changes from one start to the next. If a feature file was saved while the run started, run again. This run ran no scenario; the runner never runs without supervision. Fix the cause named and run again.",
        own_name(),
        parts.join("; ")
    );
    assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
    assert_eq!(ran.stdout, "", "no scenario's name, no trial");
    assert_eq!(ran.stderr.lines().count(), 1, "{}", ran.stderr);
    let said = ran.said();
    assert_eq!(said, [line.as_str()]);
    for (name, text) in p.files() {
        assert!(!name.ends_with(".pending"), "{name}");
        assert!(!name.ends_with(DEFINER_TRACE), "a definer ran: {name}");
        if name.ends_with(".ndjson") {
            assert_eq!(text, OLDER, "{name}");
        }
    }
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

/// Decision 2 of 2026-12-29: each way a `main` can bring the second process to
/// something else than the first one meant, one row of the judgement each.
fn a_run_whose_two_processes_differ() {
    // The way, the files of the package's own it needs, the parts named.
    let table: [(&str, &[&str], &[&str]); 15] = [
        ("abs", &[], &[FILES]),
        ("relignore", &[], &[FILES]),
        ("manonly", &[], &[PLACE]),
        ("samefiles", &[], &[PLACE]),
        ("wip", &["chosen"], &[NAMES]),
        ("every", &["other/chosen"], &[NAMES]),
        ("wipscenarios", &["other/chosen"], &[NAMES]),
        ("need", &["other/chosen"], &[NAMES]),
        ("feature", &["other/chosen"], &[NAMES]),
        ("rename", &[], &[FILES]),
        ("freshtime", &[], &[FILES]),
        ("freshman", &[], &[PLACE]),
        ("race", &[], &[FILES]),
        ("unreadable", &["features/extra.feature"], &[FILES]),
        ("all", &["other/chosen"], &[FILES, PLACE, NAMES]),
    ];
    for (way, extra, parts) in table {
        let p = a_project_with_other_folders();
        for file in extra {
            p.write(file, "Feature: Extra\n");
        }
        if way == "samefiles" {
            p.write(
                "other/features/counter.feature",
                &p.read("features/counter.feature"),
            );
        }
        let ran = Ran::of(differing(&p, way, &[]).output().unwrap());
        eprintln!("case: {way}");
        not_the_same(&p, &ran, parts);
    }
}

/// The manifest's REAL place is compared: a link on the way to it, or at it,
/// that leads elsewhere in the copy.
#[cfg(unix)]
fn a_manifest_place_that_moves_behind_a_link() {
    for (way, link, to) in [
        ("linkfolder", "link", "features"),
        ("linkfile", "link.ndjson", MANIFEST),
        ("linknew", "link", "features"),
        ("linkdangling", "../dangling", "../gone-at-first"),
    ] {
        let p = a_project_with_other_folders();
        std::os::unix::fs::symlink(p.dir.join(to), p.dir.join(link)).unwrap();
        let ran = Ran::of(differing(&p, way, &[]).output().unwrap());
        eprintln!("case: {way}");
        not_the_same(&p, &ran, &[PLACE]);
    }
    for (way, via) in [("linkchain", "dirlink/new"), ("linkup", "dirlink/../new")] {
        let p = a_project_with_other_folders();
        std::os::unix::fs::symlink(p.dir.join("other/features"), p.dir.join("dirlink")).unwrap();
        std::os::unix::fs::symlink(via, p.dir.join("dangling")).unwrap();
        let ran = Ran::of(differing(&p, way, &[]).output().unwrap());
        eprintln!("case: {way}");
        // A link that leads nowhere cannot be read as a file of the project.
        fs::remove_file(p.dir.join("dangling")).unwrap();
        not_the_same(&p, &ran, &[PLACE]);
    }
    let p = Project::new(&[("one", "nothing")]);
    fs::create_dir_all(p.dir.join("other/features")).unwrap();
    std::os::unix::fs::symlink(p.dir.join("other/features"), p.dir.join("link")).unwrap();
    let ran = Ran::of(differing(&p, "samenew", &[]).output().unwrap());
    ran.is(0, &[]);
    // A row names its file from the manifest's folder.
    assert_eq!(
        p.read("other/features/new/run-manifest.ndjson"),
        rows(&[("one", "passed")]).replace("counter.feature", "../../features/counter.feature")
    );
}

/// A pipe with a feature file's name holds no first process: it reaches the
/// refusals of the start, as it did before it read any feature file.
#[cfg(unix)]
fn a_pipe_for_a_feature_file_holds_no_first_process() {
    let p = Project::new(&[("one", "nothing")]);
    let pipe = p.dir.join("features/pipe.feature");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo").success());
    fs::create_dir(p.dir.join("tmp")).unwrap();
    let mut cmd = p.command("plain", &[]);
    cmd.env("TMPDIR", p.dir.join("tmp"));
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start a run");
    let began = Instant::now();
    while child.try_wait().expect("ask for the run").is_none() {
        if began.elapsed() > Duration::from_secs(20) {
            child.kill().expect("end the run");
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let ran = Ran::of(child.wait_with_output().expect("read the run"));
    // Gone before anything reads the project's files, which a pipe would hold.
    fs::remove_file(&pipe).unwrap();
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert!(
        ran.stderr.contains("copy-start-failed") && ran.stderr.contains("is inside the project"),
        "{}",
        ran.stderr
    );
}

/// The place compared is the place the manifest would go: a `..` in a link's
/// target is taken as the system takes it in a folder of the path, and as the
/// writer takes it at the manifest.
#[cfg(unix)]
fn a_manifest_place_is_compared_where_it_would_go() {
    for (way, link, to, placed) in [
        (
            "sameup",
            "dangling",
            "dirlink/../new",
            "other/new/run-manifest.ndjson",
        ),
        (
            "upfile",
            "link.ndjson",
            "dirlink/../placed.ndjson",
            "placed.ndjson",
        ),
    ] {
        let p = Project::new(&[("one", "nothing")]);
        for folder in ["other/features", "sub/features"] {
            fs::create_dir_all(p.dir.join(folder)).unwrap();
        }
        std::os::unix::fs::symlink(p.dir.join("other/features"), p.dir.join("dirlink")).unwrap();
        std::os::unix::fs::symlink(to, p.dir.join(link)).unwrap();
        let ran = Ran::of(differing(&p, way, &[]).output().unwrap());
        eprintln!("case: {way}");
        ran.is(0, &[]);
        assert!(p.read(placed).contains("\"one\""), "{}", p.read(placed));
    }
}

/// What is not a difference: a folder of its own in each process with the same
/// text, and the same names given in another order.
fn two_processes_that_differ_in_nothing_that_is_run() {
    let p = a_project_with_other_folders();
    let ran = Ran::of(differing(&p, "freshsame", &[]).output().unwrap());
    ran.is(0, &[]);
    assert!(
        ran.stdout.contains("The counter :: fresh"),
        "{}",
        ran.stdout
    );

    let p = Project::new(&[("one", "nothing")]);
    p.write(
        "features/second.feature",
        &feature_text("Second", &[("two", "nothing")]),
    );
    // The two `wip` titles match no scenario; the check that says so is one
    // that the name filter leaves out.
    let ran = Ran::of(differing(&p, "order", &["two"]).output().unwrap());
    ran.is(0, &[]);
    assert!(ran.stdout.contains("Second :: two"), "{}", ran.stdout);

    // A file that neither process can read is not a difference: the run says
    // what is wrong with it, as before.
    let p = Project::new(&[("one", "nothing")]);
    fs::create_dir(p.dir.join("features/folder.feature")).unwrap();
    let ran = p.run("plain", &[]);
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert!(ran.stdout.contains("The counter :: one"), "{}", ran.stdout);
    assert!(!ran.stderr.contains("copy-start-failed"), "{}", ran.stderr);
}

/// A selection changes nothing in what is compared; nor does cargo-nextest's
/// one process for each trial (imitated).
fn a_difference_is_refused_under_every_selection() {
    for args in [
        &["--list"][..],
        &["one"],
        &["--skip", "one"],
        &["--exact", "The counter :: one"],
        &["--ignored"],
    ] {
        let p = a_project_with_other_folders();
        let ran = Ran::of(differing(&p, "abs", args).output().unwrap());
        not_the_same(&p, &ran, &[FILES]);
    }
    let p = a_project_with_other_folders();
    let mut cmd = differing(&p, "abs", &["--exact", "The counter :: one", "--nocapture"]);
    let ran = Ran::of(cmd.env("NEXTEST", "1").output().unwrap());
    not_the_same(&p, &ran, &[FILES]);
}

/// Decision 13, declared: a `main` that, in the second process only, starts its
/// own test binary. Over other feature files the started run is refused, and
/// the run is red whether `main` then ends or goes on. Over the same files its
/// report is taken for the run's own, and the run is green.
fn a_main_that_starts_itself_in_the_second_process_only() {
    for (way, same, code) in [
        ("d13-ends", false, 101),
        ("d13-goes-on", false, 101),
        ("d13-ends", true, 0),
    ] {
        let p = a_project_with_other_folders();
        p.write(
            "features/counter.feature",
            &feature_text("The counter", &[("one", "nothing")]),
        );
        fs::create_dir(p.dir.join("smoke")).unwrap();
        let text = if same {
            p.read("features/counter.feature")
        } else {
            feature_text("Smoke", &[("small", "nothing")])
        };
        p.write("smoke/counter.feature", &text);
        let mut cmd = differing(&p, way, &[]);
        let ran = Ran::of(cmd.env(FOLDER_VAR, "features").output().unwrap());
        assert_eq!(ran.code, Some(code), "{way} {same}: {}", ran.stderr);
        let inner = p.read("inner.txt");
        assert_eq!(
            inner.contains("Not the same: the feature files"),
            !same,
            "{inner}"
        );
        if same {
            // Green, and the manifest placed is the started process's.
            let placed = p.read(MANIFEST);
            assert!(placed.contains("../smoke/counter.feature"), "{placed}");
        } else {
            let said = ran.said();
            assert!(
                said.len() == 1 && said[0].starts_with("error[copy-stopped]: "),
                "{}",
                ran.stderr
            );
            // Where `main` goes on, the second process finds no run file and
            // supervises a third, which places the manifest on a red run.
            assert_eq!(
                p.read(MANIFEST) == OLDER,
                way == "d13-ends",
                "{}",
                p.read(MANIFEST)
            );
        }
    }
}

/// The README's limit for a `main` that starts its own binary in EVERY
/// process: red after 8 supervised runs, the first refusal is the started
/// process's; with a variable under a new name on that start, green.
fn a_main_that_starts_itself_in_every_process() {
    for (way, code) in [("self-every", 101), ("self-cured", 0)] {
        let p = Project::new(&[("one", "nothing")]);
        fs::create_dir(p.dir.join("smoke")).unwrap();
        p.write(
            "smoke/counter.feature",
            &feature_text("Smoke", &[("small", "nothing")]),
        );
        let mut cmd = differing(&p, way, &[]);
        let ran = Ran::of(cmd.env(FOLDER_VAR, "features").output().unwrap());
        assert_eq!(ran.code, Some(code), "{way}: {}", ran.stderr);
        let refusals: Vec<&str> = ran
            .stderr
            .lines()
            .filter(|l| l.contains("error[copy-start-failed]"))
            .collect();
        if code == 0 {
            assert_eq!(refusals, Vec::<&str>::new(), "{way}");
        } else {
            assert!(
                refusals[0].contains("Not the same: the feature files"),
                "{refusals:?}"
            );
            let last = refusals.last().unwrap();
            assert!(last.contains("runs are nested already"), "{refusals:?}");
        }
    }
}

/// The output without the time a run took.
fn untimed(text: &str) -> String {
    text.lines()
        .map(|l| l.split("; finished in ").next().unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Under every selection the supervised run prints and ends as the same
/// trials do with no supervisor (`__unsupervised_run_with`), and places a manifest only in a
/// full run.
fn selections() {
    let p = Project::new(&THREE);
    p.write(
        "features/parked.feature",
        "Feature: Parked\n\n  @skip\n  Scenario: held\n    Given it does \"nothing\"\n",
    );
    let full = format!(
        "{}{{\"file\":\"parked.feature\",\"title\":\"held\",\"status\":\"skipped\"}}\n",
        rows(&[("one", "passed"), ("three", "passed"), ("two", "passed")])
    );
    // The arguments, the exit code, and whether the run places a manifest.
    let table: [(&[&str], i32, bool); 12] = [
        (&[], 0, true),
        (&["one"], 0, false),
        (&["no such scenario"], 101, false),
        (&["--skip", "one"], 0, false),
        (&["--skip", "Parked"], 0, false),
        (&["--exact", "The counter :: one"], 0, false),
        (&["--exact", "[skip] Parked :: held"], 101, false),
        (&["--list"], 0, false),
        (&["--list", "one"], 0, false),
        (&["--ignored"], 0, false),
        (&["--include-ignored"], 0, true),
        (&["--format", "terse"], 0, true),
    ];
    for (args, code, places) in table {
        p.write(MANIFEST, OLDER);
        let args: Vec<&str> = IN_ORDER.iter().chain(args).copied().collect();
        let plain = p.run("seam", &args).without_the_seams_line();
        assert_eq!(p.read(MANIFEST), OLDER, "{args:?}: the seam places nothing");
        assert!(
            !p.dir.join(PENDING).exists(),
            "{args:?}: nor a pending file"
        );
        let ran = p.run("manifest", &args);
        assert_eq!(
            (ran.code, untimed(&ran.stdout), &ran.stderr),
            (plain.code, untimed(&plain.stdout), &plain.stderr),
            "{args:?}"
        );
        assert_eq!(ran.code, Some(code), "{args:?}: {}", ran.stderr);
        let want = if places { full.as_str() } else { OLDER };
        assert_eq!(p.read(MANIFEST), want, "{args:?}");
        assert!(!p.dir.join(PENDING).exists(), "{args:?}");
    }
    // Refused by the supervisor: no copy starts.
    fs::remove_file(p.dir.join("starts.log")).unwrap();
    for (args, code) in [
        (&["one", "two"][..], 2),
        (&["--no-such-flag"], 2),
        (&["--help"], 0),
    ] {
        assert_eq!(p.run("manifest", args).code, Some(code), "{args:?}");
    }
    assert_eq!(p.read("starts.log").lines().count(), 3);
}

/// cargo-nextest starts one process for each trial: `--exact <name>
/// --nocapture`, with its variable set (simulated: it is not installed here).
/// Each is a supervised run of its own.
fn one_process_for_each_trial() {
    let p = Project::new(&[("one", "nothing"), ("saved", "exit 0")]);
    let one = |name: &str| {
        let mut cmd = p.command("plain", &["--exact", name, "--nocapture"]);
        Ran::of(cmd.env("NEXTEST", "1").output().unwrap())
    };
    one("The counter :: one").is(0, &[]);
    one("counter :: step definitions are complete and unambiguous").is(0, &[]);
    let line = early("while the scenario \"The counter :: saved\" was running");
    one("The counter :: saved").is(101, &[&line]);
}

// --- What a red, partial or empty run leaves on disk (unit M) ---------------------

/// The sentence of a manifest withheld from a red run that no row explains.
const WITHHELD: &str = "the manifest features/run-manifest.ndjson was withheld: the run is red and no row of it reads failed. A manifest already in that place is not this run's.";

/// The lines of a run that speak of a withheld manifest.
fn withheld_lines(ran: &Ran) -> Vec<&str> {
    let mut lines = ran.said();
    lines.retain(|l| l.contains("was withheld"));
    lines
}

/// The notice does not unwind where standard error cannot be written: a
/// `main` that catches what leaves `run()` would end this red run green.
#[cfg(target_os = "linux")]
fn a_notice_that_cannot_be_written_leaves_the_run_red() {
    let p = Project::new(&[("one", "nothing")]);
    p.write(MANIFEST, OLDER);
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    let mut cmd = p.command("manifest-unused-swallow", &[]);
    cmd.stderr(full);
    let ran = Ran::of(cmd.output().expect("start a run"));
    assert_eq!(ran.code, Some(101), "{}", ran.stdout);
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// Unit E, E1: the code a run ends with does not depend on whether its
/// standard error can be written. One row for each road of `run()` that says a
/// line, each run four times: with the standard error read and with it on a
/// full device, under a `main` that catches what leaves `run()` and ends
/// green, and under a plain one.
#[cfg(target_os = "linux")]
fn no_line_that_cannot_be_written_changes_the_code() {
    let full = || {
        fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("open /dev/full")
    };
    let green = || Project::new(&[("one", "nothing")]);
    let red = || Project::new(&[("one", "fail")]);
    let tagged = |first: &str| {
        let p = Project::new(&[("one", first)]);
        p.write(
            "features/tagged.feature",
            "Feature: Tagged\n\n  @needs:absent\n  Scenario: tagged\n    Given it does \"nothing\"\n",
        );
        p
    };
    let folder_at_the_manifest = || {
        let p = green();
        fs::create_dir(p.dir.join(MANIFEST)).unwrap();
        p.write(&format!("{MANIFEST}/inside"), "x");
        p
    };
    // Its place is a link into a folder that does not exist: not written.
    let link_to_nowhere = || {
        let p = green();
        std::os::unix::fs::symlink("no-such/m.ndjson", p.dir.join(MANIFEST)).unwrap();
        p
    };
    let refused_file = || {
        let p = green();
        p.write("features/Aa.feature", "Feature: A\u{200B}\n");
        p
    };
    type Env = fn(&Project) -> Vec<(&'static str, String)>;
    type Row = (
        &'static str,
        Project,
        &'static str,
        &'static [&'static str],
        Env,
        i32,
    );
    let none: Env = |_| Vec::new();
    let in_project: Env = |p| {
        fs::create_dir_all(p.dir.join("tmp")).unwrap();
        vec![("TMPDIR", p.dir.join("tmp").display().to_string())]
    };
    // The road, the project, the mode, the arguments, the variables and the
    // code.
    #[rustfmt::skip]
    let rows: Vec<Row> = vec![
        ("a second filter", green(), "plain", &["a", "b"], none, 2),
        ("a settings error", green(), "plain", &[],
            |_| vec![("ABDD_TIME_SCALE", "none".into())], 2),
        ("the header of a green run", green(), "plain", &[],
            |_| vec![("ABDD_TIME_SCALE", "2".into())], 0),
        ("the header of a red run", red(), "plain", &[],
            |_| vec![("ABDD_TIME_SCALE", "2".into())], 101),
        ("the note of an unmet scenario", tagged("nothing"), "need manifest", &[], none, 0),
        ("the note of an empty listing", green(), "plain", &["--list", "no such"], none, 0),
        ("the filter guard", green(), "plain", &["no such"], none, 101),
        ("a refusal a step caught", Project::new(&[("one", "refusal")]), "plain", &[], none, 101),
        ("a refused file left out", refused_file(), "plain", &["counter"], none, 101),
        ("a manifest that cannot be placed", folder_at_the_manifest(), "manifest", &[], none, 101),
        ("a manifest that cannot be written", link_to_nowhere(), "manifest", &[], none, 101),
        ("a temporary folder in the project", green(), "plain", &[], in_project, 101),
        ("a run's file that cannot be taken", green(), "no-run-file", &[], none, 101),
        ("an early exit", Project::new(&[("one", "exit 0")]), "plain", &[], none, 101),
    ];
    let mut wrong = Vec::new();
    for (road, p, mode, args, env, code) in rows {
        for caught in ["", " swallow"] {
            for written in [true, false] {
                let mut cmd = p.command(&format!("{mode}{caught}"), args);
                for (name, value) in env(&p) {
                    cmd.env(name, value);
                }
                cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
                if !written {
                    cmd.stderr(full());
                }
                let ran = Ran::of(cmd.output().expect("start a run"));
                if ran.code != Some(code) {
                    wrong.push(format!(
                        "{road}{caught}, written {written}: {:?}, not {code}\n{}",
                        ran.code, ran.stderr
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// M1 and M4: a red run places its manifest only if a row of it reads
/// `failed`; one that withholds it for that says so, once.
fn a_red_run_places_its_manifest_only_with_a_failed_row() {
    let one = [("one", "nothing")];
    let good = "\n  Scenario: good\n    Given it does \"nothing\"\n";
    let text = |rest: &str| format!("Feature: The counter\n{good}{rest}");
    let scenario = |title: &str, tag: &str, step: &str| {
        text(&format!(
            "\n  {tag}\n  Scenario: {title}\n    Given {step}\n"
        ))
    };
    let does = |action: &str| format!("it does \"{action}\"");
    let parked: &[&str] = &["--include-ignored"];
    let plain: &[&str] = &[];
    // The kind, the mode, the arguments, the counter's feature file, and the
    // rows of the manifest where one is placed.
    type Rows<'a> = Option<&'a [(&'a str, &'a str)]>;
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], String, i32, Rows<'a>);
    let table: [Case; 11] = [
        (
            "@only",
            "",
            plain,
            scenario("solo", "@only", &does("nothing")),
            101,
            None,
        ),
        (
            "a duplicate title",
            "",
            plain,
            scenario("good", "", &does("nothing")),
            101,
            None,
        ),
        (
            "a definer with no file",
            "orphan",
            plain,
            text(""),
            101,
            None,
        ),
        ("an unused definition", "unused", plain, text(""), 101, None),
        (
            "a sentence with no step code",
            "",
            plain,
            scenario("new", "", "nobody wrote this"),
            101,
            None,
        ),
        (
            "a failed scenario",
            "",
            plain,
            scenario("bad", "", &does("fail")),
            101,
            Some(&[("bad", "failed"), ("good", "passed")]),
        ),
        (
            "a failed scenario and an unused definition",
            "unused",
            plain,
            scenario("bad", "", &does("fail")),
            101,
            Some(&[("bad", "failed"), ("good", "passed")]),
        ),
        (
            "an unmet scenario",
            "need",
            parked,
            scenario("unmet", "@needs:absent", &does("nothing")),
            101,
            None,
        ),
        (
            "a @skip scenario that fails",
            "",
            parked,
            scenario("parked", "@skip", &does("fail")),
            101,
            None,
        ),
        (
            "a held scenario with no step code",
            "wip",
            parked,
            scenario("held", "", "nobody wrote this"),
            101,
            None,
        ),
        (
            "all pass",
            "",
            parked,
            scenario("parked", "@skip", &does("nothing")),
            0,
            Some(&[("good", "passed"), ("parked", "skipped")]),
        ),
    ];
    for (kind, mode, args, feature, code, placed) in table {
        let p = Project::new(&one);
        p.write("features/counter.feature", &feature);
        p.write(MANIFEST, OLDER);
        let ran = p.run(&format!("manifest {mode}"), args);
        assert_eq!(ran.code, Some(code), "{kind}: {}{}", ran.stdout, ran.stderr);
        let want = placed.map_or_else(|| OLDER.to_string(), rows);
        assert_eq!(
            p.read(MANIFEST),
            want,
            "{kind}: {}{}",
            ran.stdout,
            ran.stderr
        );
        assert!(!p.dir.join(PENDING).exists(), "{kind}");
        let said: &[&str] = if placed.is_none() { &[WITHHELD] } else { &[] };
        assert_eq!(withheld_lines(&ran), said, "{kind}");
        assert_eq!(
            ran.stderr.matches("was withheld").count(),
            said.len(),
            "{kind}: on standard error"
        );
        if placed.is_some() {
            continue;
        }
        // A run that is not a full run says nothing of its manifest, and nor
        // does one whose manifest a named refusal withholds.
        let selected: Vec<&str> = args.iter().chain(&["--skip", "zzz"]).copied().collect();
        let ran = p.run(&format!("manifest {mode}"), &selected);
        assert_eq!(
            (ran.code, withheld_lines(&ran)),
            (Some(101), vec![]),
            "{kind}: --skip"
        );
        assert_eq!(p.read(MANIFEST), OLDER, "{kind}: --skip");
        p.write(
            "features/zz.feature",
            &feature_text("Caught", &[("caught", "refusal")]),
        );
        let ran = p.run(&format!("manifest {mode}"), args);
        assert_eq!(
            (ran.code, withheld_lines(&ran)),
            (Some(101), vec![]),
            "{kind}: refusal"
        );
        assert_eq!(p.read(MANIFEST), OLDER, "{kind}: refusal");
    }
    // Red with no `failed` row, but the writer is off: every scenario is
    // unmet (D165), or a file does not parse. No line of the manifest.
    let unmet = scenario("unmet", "@needs:absent", &does("nothing")).replace(good, "");
    let broken = "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n";
    for (kind, mode, args, file, text) in [
        (
            "every scenario unmet",
            "need",
            parked,
            "counter",
            unmet.as_str(),
        ),
        ("a broken file", "", plain, "broken", broken),
    ] {
        let p = Project::new(&one);
        p.write(&format!("features/{file}.feature"), text);
        p.write(MANIFEST, OLDER);
        let ran = p.run(&format!("manifest {mode}"), args);
        assert_eq!(
            (ran.code, withheld_lines(&ran)),
            (Some(101), vec![]),
            "{kind}: {}{}",
            ran.stdout,
            ran.stderr
        );
        assert_eq!(p.read(MANIFEST), OLDER, "{kind}");
    }
    // Nothing on record and no red: nothing is said.
    let p = Project::new(&one);
    let ran = p.run("manifest", &[]);
    assert_eq!((ran.code, withheld_lines(&ran)), (Some(0), vec![]));
}

/// M2: a full run has no name filter, no `--skip`, `--ignored`, `--list` or
/// `--bench`; no other run places a manifest, over a folder with scenarios and
/// over one with none that can run.
fn only_a_full_run_places_a_manifest() {
    let parked_file =
        "Feature: Parked\n\n  @skip\n  Scenario: held\n    Given it does \"nothing\"\n";
    let mixed = Project::new(&[("one", "nothing")]);
    mixed.write("features/parked.feature", parked_file);
    let parked = Project::new(&[]);
    fs::remove_file(parked.dir.join("features/counter.feature")).unwrap();
    parked.write("features/parked.feature", parked_file);
    let held = "{\"file\":\"parked.feature\",\"title\":\"held\",\"status\":\"skipped\"}\n";
    let both = format!("{}{held}", rows(&[("one", "passed")]));
    let alone = format!("{}{held}", rows(&[]));
    // The arguments; then the exit code over the folder with a scenario and
    // over the one without, and whether the run places the manifest.
    let table: [(&[&str], i32, i32, bool); 13] = [
        (&[], 0, 0, true),
        (&["--include-ignored"], 0, 0, true),
        (&["--format", "terse"], 0, 0, true),
        (&["--test"], 0, 0, true),
        (&["--list"], 0, 0, false),
        (&["--bench"], 0, 0, false),
        (&["--ignored"], 0, 0, false),
        (&["--skip", "zzz"], 0, 101, false),
        (&["--skip", ""], 101, 101, false),
        (&["--skip", "Parked"], 0, 101, false),
        (&["::"], 0, 101, false),
        (&["no such scenario"], 101, 101, false),
        (&["--exact", "The counter :: one"], 0, 101, false),
    ];
    for (args, code, parked_code, places) in table {
        for (p, code, full) in [(&mixed, code, &both), (&parked, parked_code, &alone)] {
            p.write(MANIFEST, OLDER);
            let ran = p.run("manifest", args);
            assert_eq!(
                ran.code,
                Some(code),
                "{args:?}: {}{}",
                ran.stdout,
                ran.stderr
            );
            let want = if places { full.as_str() } else { OLDER };
            assert_eq!(p.read(MANIFEST), want, "{args:?}: {}", ran.stderr);
            assert!(!p.dir.join(PENDING).exists(), "{args:?}");
            assert_eq!(withheld_lines(&ran), Vec::<&str>::new(), "{args:?}");
        }
    }
    // cargo-nextest: each process has `--exact`, so none is a full run; it
    // places nothing and says nothing of a withheld manifest.
    mixed.write(MANIFEST, OLDER);
    for name in [
        "The counter :: one",
        "run manifest: requires a single-process full run",
    ] {
        let mut cmd = mixed.command("manifest", &["--exact", name, "--nocapture"]);
        let ran = Ran::of(cmd.env("NEXTEST", "1").output().unwrap());
        assert_eq!(withheld_lines(&ran), Vec::<&str>::new(), "{name}");
        assert_eq!(mixed.read(MANIFEST), OLDER, "{name}");
    }
    // The one definition is `unused-need`'s too: judged in a full run only.
    let p = Project::new(&[("one", "nothing")]);
    for (args, code, times) in [
        (&[][..], 101, 1),
        (&["--include-ignored"], 101, 1),
        (&["--bench"], 0, 0),
        (&["--list"], 0, 0),
        (&["--ignored"], 0, 0),
        (&["--skip", "zzz"], 0, 0),
    ] {
        let ran = p.run("need", args);
        let said = ran.stdout.matches("error[unused-need]").count();
        assert_eq!(
            (ran.code, said.min(1)),
            (Some(code), times),
            "{args:?}: {}",
            ran.stdout
        );
    }
}

/// M3: a run that had no scenario to run and that something ended with code 0
/// before the runner said so is red.
#[cfg(target_os = "linux")]
fn an_exit_with_0_in_a_run_with_nothing_to_run_is_red() {
    let p = Project::new(&[("one", "nothing")]);
    let ended = stopped("ended with code 0", "");
    for mode in ["plain", "manifest"] {
        p.write(MANIFEST, OLDER);
        for args in [&["--list"][..], &["--bench"], &["--ignored"], &["zzz"]] {
            let ran = blocked_at_once(&p, p.command(mode, args));
            assert_eq!(
                (ran.code, ran.said()),
                (Some(101), vec![ended.as_str()]),
                "{mode} {args:?}: {}",
                ran.stderr
            );
        }
        // The check of the runner's own ran and passed, and no scenario was
        // to run: the exit after it, before the runner said so, is red.
        let ran = blocked_at(&p, p.command(mode, &["step definitions"]), 100);
        let check = "counter :: step definitions are complete and unambiguous";
        assert!(
            ran.stdout.contains(check) && ran.stdout.contains("... ok"),
            "{mode}: {}",
            ran.stdout
        );
        ran.is(101, &[&ended]);
        // Where a check of the runner's own was due, that is said (unit X).
        let ran = blocked_at_once(&p, p.command(mode, &["definitions"]));
        ran.is(101, &[&early_short(BEFORE_EVERY_CHECK)]);
        assert_eq!(p.read(MANIFEST), OLDER);
    }
    // No scenario in the folder can run.
    let parked = Project::new(&[]);
    parked.write(
        "features/counter.feature",
        "Feature: The counter\n\n  @skip\n  Scenario: parked\n    Given it does \"nothing\"\n",
    );
    for args in [&["--list"][..], &["--bench"]] {
        blocked_at_once(&parked, parked.command("manifest", args)).is(101, &[&ended]);
    }
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());
}

/// The staged runs do not assume the size of a pipe: with one made small, as
/// Linux gives it to a user whose pipes hold many pages, the harness is held at
/// the same lines.
#[cfg(target_os = "linux")]
fn a_staged_run_fills_a_small_pipe_too() {
    let p = Project::new(&[("one", "nothing")]);
    let ended = stopped("ended with code 0", "");
    let small = |filter: &str| {
        let mut cmd = p.command("plain", &[filter]);
        cmd.env("GCT_SMALL_PIPE", "1");
        cmd
    };
    // The child says the size it filled from: without this line the pipe was
    // not made small, and the case would prove nothing.
    let shrunk = "the staged pipe holds 8192 bytes";
    let ran = blocked_at_once(&p, small("zzz"));
    assert!(ran.stderr.contains(shrunk), "{}", ran.stderr);
    ran.is(101, &[&ended]);
    let ran = blocked_at(&p, small("step definitions"), 100);
    assert!(ran.stderr.contains(shrunk), "{}", ran.stderr);
    let check = "counter :: step definitions are complete and unambiguous";
    assert!(
        ran.stdout.contains(check) && ran.stdout.contains("... ok"),
        "{}",
        ran.stdout
    );
    ran.is(101, &[&ended]);
}

/// M3: a run that ends by itself keeps its colour, whatever had nothing to
/// run in it: the supervised run ends and speaks as the same trials do with no
/// supervisor.
fn no_run_that_ends_by_itself_is_turned_red_for_having_nothing_to_run() {
    let parked =
        "Feature: The counter\n\n  @skip\n  Scenario: parked\n    Given it does \"nothing\"\n";
    let unmet = "Feature: The counter\n\n  @needs:absent\n  Scenario: unmet\n    Given it does \"nothing\"\n";
    let held = "Feature: The counter\n\n  Scenario: held\n    Given nobody wrote this\n";
    let broken = "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n";
    let one = feature_text("The counter", &[("one", "nothing")]);
    let none = "Feature: The counter\n";
    let folders: [(&str, &str, Option<&str>); 7] = [
        ("one scenario", "", Some(&one)),
        ("no scenario", "", Some(none)),
        ("parked", "", Some(parked)),
        ("unmet", "need", Some(unmet)),
        ("held", "wip", Some(held)),
        ("broken", "", Some(broken)),
        ("no feature file", "", None),
    ];
    let selections: [&[&str]; 9] = [
        &[],
        &["--include-ignored"],
        &["--ignored"],
        &["--list"],
        &["--bench"],
        &["zzz"],
        &["--skip", "zzz"],
        &["--skip", ""],
        &["definitions"],
    ];
    for (folder, mode, text) in folders {
        let p = Project::new(&[]);
        match text {
            Some(text) => p.write("features/counter.feature", text),
            None => fs::remove_file(p.dir.join("features/counter.feature")).unwrap(),
        }
        for args in selections {
            let args: Vec<&str> = IN_ORDER.iter().chain(args).copied().collect();
            let plain = p
                .run(&format!("seam {mode}"), &args)
                .without_the_seams_line();
            let ran = p.run(mode, &args);
            assert_eq!(
                (ran.code, ran.said()),
                (plain.code, plain.said()),
                "{folder} {args:?}: {}{}",
                ran.stdout,
                ran.stderr
            );
            // The same with a manifest asked for. The line of a withheld one
            // is the supervised run's alone.
            let asked = p.run(&format!("manifest {mode}"), &args);
            let mut said = asked.said();
            said.retain(|l| !l.contains("was withheld"));
            assert_eq!(
                (asked.code, said),
                (plain.code, plain.said()),
                "manifest, {folder} {args:?}: {}{}",
                asked.stdout,
                asked.stderr
            );
        }
    }
}

// --- The wait that has a limit -----------------------------------------------------

/// A process of the three cases below, never a test target of a project:
/// `stuck` does not end by itself; `stuck-held` also starts a process of its
/// own, `holder`, which keeps both pipes open after `stuck-held` is killed;
/// `left` starts the same holder, says its lines and ends by itself. Each gives
/// up by itself in the end, so that nothing is left for good.
// `stuck-held` and `left` end while their holder runs: they never wait for it.
#[allow(clippy::zombie_processes)]
fn stuck_mode() {
    let mode = std::env::var(CHILD_VAR).unwrap_or_default();
    // Longer than the helper's own limit: a helper without one does not return.
    let most = Duration::from_secs(120);
    let began = Instant::now();
    match mode.as_str() {
        "holder" => {
            fs::write("holder-ready", "").expect("say ready");
            while !std::path::Path::new("release").exists() && began.elapsed() < most {
                std::thread::sleep(Duration::from_millis(10));
            }
            fs::write("holder-gone", "").expect("say gone");
        }
        "stuck" | "stuck-held" | "left" => {
            if mode != "stuck" {
                std::process::Command::new(std::env::current_exe().expect("own path"))
                    .env(CHILD_VAR, "holder")
                    .spawn()
                    .expect("start the holder");
                wait_for(std::path::Path::new("holder-ready"));
            }
            println!("said on the standard output{}", ".".repeat(5000));
            eprintln!("said on the standard error");
            if mode == "left" {
                fs::write("ready", "").expect("say ready");
                exit(0)
            }
            let mut beats = 0u64;
            while !std::path::Path::new("end-stuck").exists() && began.elapsed() < most {
                beats += 1;
                fs::write("beat", beats.to_string()).expect("beat");
                if beats == 1 {
                    fs::write("ready", "").expect("say ready");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        _ => return,
    }
    exit(0)
}

/// Ends a `stuck` process that the helper left running, also when the case
/// fails on the way.
struct EndStuck<'a>(&'a Project);

impl Drop for EndStuck<'_> {
    fn drop(&mut self) {
        self.0.write("end-stuck", "");
    }
}

/// Run `mode` under a short limit: the helper panics in time, names the limit
/// and holds what had arrived, and keeps the evidence. With `ended`, the wait
/// for the helper begins after the child has ended by itself. The message of
/// the panic.
fn gives_up(p: &Project, mode: &str, ended: bool) -> String {
    let limit = Duration::from_secs(1);
    let _end = EndStuck(p);
    let mut cmd = p.command(mode, &[]);
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start");
    wait_for(&p.dir.join("ready"));
    if ended {
        // A few lines of output fit in a pipe: the child ends unread.
        child.wait().expect("the child's end");
    }
    eprintln!("the panic that follows is the one this case asks for");
    let began = Instant::now();
    let waited = catch_unwind(AssertUnwindSafe(|| child.wait_then_read_within(limit)));
    let took = began.elapsed();
    let message = *waited
        .expect_err("the helper returned as if the run had ended")
        .downcast::<String>()
        .expect("a message");
    // The limit and the bounded read after it, with room for a loaded machine.
    assert!(took >= limit && took < Duration::from_secs(25), "{took:?}");
    for part in [
        "the run did not end within 1s",
        "said on the standard output",
        "said on the standard error",
        "[5000 '.' of fill]",
    ] {
        assert!(message.contains(part), "no {part:?} in: {message}");
    }
    assert!(
        !message.contains(&".".repeat(100)),
        "the fill is there whole"
    );
    let kept = evidence::latest_errors().expect("the run on record");
    assert!(kept.contains("said on the standard error"), "{kept}");
    message
}

/// The same for a child that does not end by itself: it is also left dead.
fn gives_up_on(p: &Project, mode: &str) {
    let _end = EndStuck(p);
    gives_up(p, mode, false);
    let last = p.read("beat");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(p.read("beat"), last, "the child still runs");
}

fn the_helper_gives_up_on_a_run_that_does_not_end() {
    gives_up_on(&Project::new(&THREE), "stuck");
}

/// Run a case whose child starts a holder of its pipes, and end the holder.
fn with_a_holder(case: fn(&Project)) {
    let p = Project::new(&THREE);
    let held = catch_unwind(AssertUnwindSafe(|| case(&p)));
    // The holder is this case's to end, whatever the helper did.
    let still_holds = !p.dir.join("holder-gone").exists();
    p.write("release", "");
    wait_for(&p.dir.join("holder-gone"));
    if let Err(e) = held {
        std::panic::resume_unwind(e);
    }
    assert!(
        still_holds,
        "nothing held the pipes: the case proved nothing"
    );
}

fn the_helper_gives_up_on_a_pipe_that_another_process_holds() {
    with_a_holder(|p| gives_up_on(p, "stuck-held"));
}

/// As where the supervising process died before its copy.
fn the_helper_gives_up_on_a_pipe_held_after_the_child_has_ended() {
    with_a_holder(|p| {
        let message = gives_up(p, "left", true);
        let status = if cfg!(windows) {
            "exit code: 0"
        } else {
            "exit status: 0"
        };
        let part = format!("The child: {status}.");
        assert!(message.contains(&part), "no {part:?} in: {message}");
    });
}

// --- A second `run()` in one process ------------------------------------------

/// The line of `second-run`, word for word, with the place of the call or
/// without one.
fn second_run(place: Option<u32>) -> String {
    let message = "run() was called a second time in this process. One process gives one verdict, so the run is red. Call run() once, as the last act of main, and give each feature folder a test target of its own.";
    match place {
        Some(line) => {
            format!("{PREFIX}tests/supervised/project.rs:{line}: error[second-run]: {message}")
        }
        None => format!(
            "{PREFIX}error[second-run]: {message} The place of this call could not be found."
        ),
    }
}

/// A project whose folder `again`, which the second call asks for, holds a
/// scenario with this action. `place`: whether the file of the call can be
/// found from the project's folder.
fn asked(first: &[Sc], action: &str, place: bool) -> Project {
    let p = Project::new(first);
    fs::create_dir_all(p.dir.join("again")).expect("make the folder");
    p.write(
        "again/asked.feature",
        &feature_text("Asked for", &[("asked", action)]),
    );
    if place {
        fs::create_dir_all(p.dir.join("tests/supervised")).expect("make the folder");
        p.write("tests/supervised/project.rs", "");
    }
    p
}

/// The run is red with that line alone, said once and last, and nothing of
/// the folder asked for ran.
#[track_caller]
fn refused_once(ran: &Ran, line: &str) {
    assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
    let all = format!("{}{}", ran.stdout, ran.stderr);
    assert_eq!(all.matches("error[second-run]").count(), 1, "{all}");
    assert_eq!(ran.stderr.lines().last(), Some(line), "{all}");
    assert_eq!(all.matches("error[").count(), 1, "no other line: {all}");
    assert!(!all.contains("Asked for"), "the second run ran: {all}");
}

/// The selections a second call is made under.
const SELECTIONS: [&[&str]; 6] = [
    &[],
    &["--list"],
    &["no such scenario"],
    &["--skip", "one"],
    &["--exact", "The counter :: one"],
    &["--ignored"],
];

fn a_second_run_from_the_code_that_builds_the_trials() {
    for place in [true, false] {
        let p = asked(&THREE, "fail", place);
        p.write("features/zz-late.feature", &feature_text("Late", &THREE));
        let line = second_run(place.then_some(AGAIN_LINE));
        for mode in ["again-load", "definer again-caught", "again-check"] {
            // A need's check runs only where a scenario carries its tag.
            if mode == "again-check" {
                p.write(
                    "features/tagged.feature",
                    "Feature: Tagged\n\n  @needs:thing\n  Scenario: tagged\n    Given it does \"nothing\"\n",
                );
            }
            for args in SELECTIONS {
                let ran = p.run(mode, args);
                refused_once(&ran, &line);
                assert_eq!(ran.stdout, "", "no trial ran: {mode} {args:?}");
            }
            // As cargo-nextest starts a process for a trial.
            let mut cmd = p.command(mode, &["--exact", "The counter :: one"]);
            cmd.env("NEXTEST", "1");
            refused_once(&Ran::of(cmd.output().expect("start a run")), &line);
        }
        assert_eq!(p.left_in_tmp(), Vec::<String>::new());
    }
}

/// A step that calls `run()` prints `second-run`, not `early-exit`; it takes
/// a selection that runs the step.
fn a_second_run_from_a_step() {
    let p = asked(&[("one", "again")], "fail", true);
    let line = second_run(Some(AGAIN_LINE));
    refused_once(&p.run("plain", &[]), &line);
    refused_once(&p.run("plain", &["--exact", "The counter :: one"]), &line);
    let mut cmd = p.command("plain", &["--exact", "The counter :: one"]);
    cmd.env("NEXTEST", "1");
    refused_once(&Ran::of(cmd.output().expect("start a run")), &line);
    // Under `--list` no step runs, and no second call is made.
    p.run("plain", &["--list"]).is(0, &[]);
}

/// A thread of `main` that calls `run()` while the first run has not ended:
/// red at each delay, with one line.
fn a_second_run_from_a_thread() {
    for after in ["0", "20", "200", "600"] {
        // Both folders take long: the thread's call can come first, and the
        // process must still be there when `main` comes to its own.
        let p = asked(&[("one", "doze 30000")], "doze 30000", true);
        let began = Instant::now();
        let mut cmd = p.command("again-thread", &[]);
        cmd.env("GCT_AGAIN_AFTER", after);
        let ran = Ran::of(cmd.output().expect("start a run"));
        // At a short delay the thread can be the first to call, and then
        // `main`'s call is the second one: either way one line and no green.
        assert_eq!(ran.code, Some(101), "{after}: {}{}", ran.stdout, ran.stderr);
        assert_eq!(
            ran.stderr.matches("error[second-run]").count(),
            1,
            "{after}: {}",
            ran.stderr
        );
        assert!(began.elapsed() < Duration::from_secs(20), "{after}");
    }
}

/// A second call that only the first process makes: it keeps the line, waits
/// for its copy, and says it at the end.
fn a_second_run_in_the_first_process_only() {
    let p = asked(&[("one", "doze 1500")], "fail", true);
    let mut cmd = p.command("again-first-process", &[]);
    cmd.env("GCT_AGAIN_AFTER", "300");
    let ran = Ran::of(cmd.output().expect("start a run"));
    refused_once(&ran, &second_run(Some(AGAIN_LINE)));
    assert!(
        ran.stdout.contains("test result: ok. "),
        "the copy was left behind: {}",
        ran.stdout
    );
}

/// An argument that is not valid UTF-8: `std::env::args()` panics on it, in the
/// first process, which runs none of the user's code.
#[cfg(unix)]
fn not_utf8() -> &'static std::ffi::OsStr {
    std::os::unix::ffi::OsStrExt::from_bytes(b"not\xffutf8")
}

#[cfg(target_os = "linux")]
fn full_device() -> fs::File {
    fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full")
}

/// The run of a command, with a limit: a process that waits for something that
/// cannot come would never end.
#[cfg(unix)]
fn within_a_minute(cmd: &mut evidence::Command) -> Ran {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().expect("start a run");
    let out = child.wait_then_read_within(Duration::from_secs(60));
    Ran::of(out.expect("read the run"))
}

/// An unwinding in the first process ends the process there: a `main` that
/// catches it and returns cannot turn the run green (no scenario has run).
#[cfg(unix)]
fn an_unwinding_in_the_first_process_ends_it() {
    let p = Project::new(&THREE);
    for mode in ["swallow", "plain"] {
        let _ = fs::remove_file(p.dir.join("starts.log"));
        let mut cmd = p.command(mode, &[]);
        cmd.arg(not_utf8());
        let ran = within_a_minute(&mut cmd);
        assert_eq!(ran.code, Some(101), "{mode}: {}{}", ran.stdout, ran.stderr);
        // The panic's own message, as the hook prints it, and no line of the
        // runner.
        assert!(ran.stderr.contains("panicked at"), "{mode}: {}", ran.stderr);
        assert!(!ran.stderr.contains("error["), "{mode}: {}", ran.stderr);
        // No copy was started and no scenario.
        assert_eq!(ran.stdout, "", "{mode}");
        assert_eq!(p.read("starts.log"), "start\n", "{mode}");
        #[cfg(target_os = "linux")]
        {
            let mut cmd = p.command(mode, &[]);
            cmd.arg(not_utf8()).stderr(full_device());
            let ran = Ran::of(cmd.output().expect("start a run"));
            assert_eq!(ran.code, Some(101), "{mode}, full: {}", ran.stdout);
        }
    }
    // Under a project hook that prints nothing, nothing at all is said (README,
    // "Known limits").
    let _ = fs::remove_file(p.dir.join("starts.log"));
    let mut cmd = p.command("quiet-hook swallow", &[]);
    cmd.arg(not_utf8());
    let ran = within_a_minute(&mut cmd);
    assert_eq!((ran.code, ran.stderr.as_str()), (Some(101), ""));
    // With an argument that is text, the same `main` runs as before.
    let _ = fs::remove_file(p.dir.join("starts.log"));
    p.run("swallow", &[]).is(0, &[]);
    assert_eq!(p.read("starts.log"), "start\nstart\n");
    let red = Project::new(&[("one", "fail")]);
    red.run("swallow", &[]).is(101, &[]);
}

/// A first call that unwinds in the first process ends the process: the `main`
/// that caught it and would call `run()` again is never reached.
#[cfg(unix)]
fn a_first_call_that_unwinds_in_the_first_process_makes_no_second() {
    let p = asked(&THREE, "fail", true);
    let mut cmd = p.command("again-caught", &[]);
    cmd.arg(not_utf8());
    let ran = within_a_minute(&mut cmd);
    assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
    assert!(ran.stderr.contains("panicked at"), "{}", ran.stderr);
    assert!(!ran.stderr.contains("error["), "{}", ran.stderr);
    assert_eq!(ran.stdout, "");
    assert_eq!(p.read("starts.log"), "start\n");
}

/// A second call that waits already when the first call unwinds: its line is
/// said before the process ends.
#[cfg(unix)]
fn a_second_run_that_waits_while_the_first_call_unwinds() {
    let p = asked(&THREE, "fail", true);
    let line = second_run(Some(AGAIN_LINE));
    // The second call is made by a thread that the first call's panic hook
    // starts and then gives half a second. A loaded machine can let the first
    // call unwind before the second is on record: that try shows no line, and
    // the next is made. Each try ends red with the line at most once.
    for attempt in 1.. {
        let mut cmd = p.command("again-while-unwinding", &[]);
        cmd.arg(not_utf8());
        let ran = within_a_minute(&mut cmd);
        assert_eq!(ran.code, Some(101), "{}", ran.stderr);
        let said = ran.stderr.matches("error[second-run]").count();
        if said == 1 {
            assert_eq!(ran.stderr.lines().last(), Some(&*line), "{}", ran.stderr);
            break;
        }
        assert_eq!(said, 0, "{}", ran.stderr);
        assert!(attempt < 5, "the line was never said: {}", ran.stderr);
    }
    // The waiting call holds the lock of standard error for good: the line
    // cannot be said, and the process ends all the same. A try in which the
    // first call did not have to wait for the lock is taken again.
    for attempt in 1.. {
        let mut cmd = p.command("again-while-unwinding locked", &[]);
        cmd.arg(not_utf8());
        let started = std::time::Instant::now();
        let ran = within_a_minute(&mut cmd);
        assert_eq!(ran.code, Some(101), "{}", ran.stderr);
        if started.elapsed() >= Duration::from_secs(4) {
            assert!(!ran.stderr.contains("error[second-run]"), "{}", ran.stderr);
            break;
        }
        assert!(attempt < 5, "the lock was never held: {}", ran.stderr);
    }
}

/// Standard error cannot be written where the second call is to be said: the
/// line does not unwind out of `run()`, so a `main` that catches what leaves
/// it cannot turn the run green.
#[cfg(target_os = "linux")]
fn a_second_run_that_cannot_be_said_leaves_the_run_red() {
    let p = asked(&[("one", "again")], "fail", true);
    // Said by the supervising process.
    let mut cmd = p.command("swallow", &[]);
    cmd.stderr(full_device());
    let ran = Ran::of(cmd.output().expect("start a run"));
    assert_eq!(ran.code, Some(101), "from a step: {}", ran.stdout);
    // A first call that unwinds: the process ends there, and the `main` that
    // would catch it and call again is not reached. Then the line of a call
    // that waits, said as the first call unwinds. Each with a limit: a call
    // that waits for what cannot come would never end.
    for mode in ["again-caught swallow", "again-while-unwinding"] {
        // The shell makes the argument of `not_utf8`: `timeout` refuses it.
        let with_argument = r#"exec "$0" "$(printf 'not\377utf8')""#;
        let limit = ["60", "sh", "-c", with_argument];
        let mut cmd = p.command_of(std::path::Path::new("timeout"), mode, &limit);
        cmd.arg(std::env::current_exe().unwrap());
        cmd.stderr(full_device());
        let ran = Ran::of(cmd.output().expect("run timeout"));
        assert_eq!(ran.code, Some(101), "{mode}: {}", ran.stdout);
    }
}

/// The copy cannot report its second call (the system's limit on a file's size
/// stands for a full disk): it says the line and why, and ends red.
#[cfg(target_os = "linux")]
fn a_second_run_that_cannot_be_reported() {
    let p = asked(&[("one", "again")], "fail", true);
    let line = second_run(Some(AGAIN_LINE));
    let run = |limit: usize| {
        let mut cmd = p.command_of(std::path::Path::new("env"), "plain", &[]);
        cmd.args(["--ignore-signal=XFSZ", "prlimit"])
            .arg(format!("--fsize={limit}"))
            .arg(std::env::current_exe().unwrap())
            .args(IN_ORDER);
        let _ = fs::remove_file(p.dir.join("starts.log"));
        Ran::of(cmd.output().expect("run env"))
    };
    // The smallest limit under which the copy's report of the call fits.
    let cannot = "error[copy-report-failed]";
    let (mut cut, mut whole) = (0, 4096);
    refused_once(&run(whole), &line);
    while whole - cut > 1 {
        let limit = (cut + whole) / 2;
        let ran = run(limit);
        if ran.stderr.contains("error[second-run]") && !ran.stderr.contains(cannot) {
            whole = limit;
        } else {
            cut = limit;
        }
    }
    // One byte less: that report alone is cut short.
    let ran = run(cut);
    let why = format!("{PREFIX}{NO_REPORT}");
    assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
    let lines: Vec<&str> = ran.stderr.lines().collect();
    assert!(
        lines.windows(2).any(|w| w == [&*line, &*why]),
        "{}",
        ran.stderr
    );
    assert!(
        lines
            .last()
            .is_some_and(|l| l.contains("error[copy-stopped]") && l.contains("with code 101")),
        "{}",
        ran.stderr
    );
}

/// A second run beside a manifest places none: the older one stays, and the
/// pending file of the run that the copy finished is left.
fn a_second_run_beside_a_manifest() {
    let p = asked(&[("one", "doze 1500")], "fail", true);
    p.write(MANIFEST, OLDER);
    let mut cmd = p.command("again-first-process manifest", &[]);
    cmd.env("GCT_AGAIN_AFTER", "300");
    let ran = Ran::of(cmd.output().expect("start a run"));
    refused_once(&ran, &second_run(Some(AGAIN_LINE)));
    assert_eq!(p.read(MANIFEST), OLDER);
    let pending = p.read(&format!("{MANIFEST}.pending"));
    assert!(pending.contains("\"status\":\"passed\""), "{pending}");
}

fn one_run_is_not_refused() {
    // On a thread that is joined.
    let p = asked(&THREE, "nothing", true);
    p.run("on-a-thread", &[]).is(0, &[]);
    // After the unsupervised seam has run in the same process. The line
    // appears twice: `main` runs in both processes.
    let line = unsupervised("__unsupervised_run_with");
    p.run("seam-then-run", &[]).is(0, &[&line, &line]);
}

// --- A fault of the folder or of a file, under every selection -----------------

/// The arguments of one column, and whether the failing trial runs under them:
/// of a file (`<file> :: parses`) and of the folder.
const FAULT_SELECTIONS: [(&[&str], bool, bool); 12] = [
    (&[], true, true),
    (&["one"], false, false),
    (&["no such scenario"], false, false),
    (&["--skip", "parses"], false, true),
    // Each fault of the folder has a title that begins "the feature".
    (&["--skip", "the feature"], true, false),
    (&["--exact", "The counter :: one"], false, false),
    (&["--ignored"], false, false),
    (&["--include-ignored"], true, true),
    (&["--bench"], false, false),
    (&["--bench", "one"], false, false),
    (&["--list"], false, false),
    (&["--list", "--ignored"], false, false),
];

/// One row: each selection and cargo-nextest's one process for a trial is red,
/// says the fault once (on stdout where its trial runs, else on stderr) and
/// leaves the older manifest.
fn red_under_every_selection(p: &Project, fault: &str, of_a_file: bool) {
    p.write(BESIDE, OLDER);
    let mut wrong = Vec::new();
    let nextest: (&[&str], bool, bool) = (&["--exact", "The counter :: one"], false, false);
    for (column, (args, file, folder)) in FAULT_SELECTIONS.iter().chain([&nextest]).enumerate() {
        let mut cmd = p.command("account-beside", args);
        if column == FAULT_SELECTIONS.len() {
            cmd.env("NEXTEST", "1");
        }
        let ran = Ran::of(cmd.output().expect("start a run"));
        let shown = if of_a_file { *file } else { *folder };
        let got = (
            ran.code,
            ran.stdout.matches(fault).count(),
            ran.stderr.matches(fault).count(),
            p.read(BESIDE) == OLDER,
        );
        let want = (Some(101), usize::from(shown), usize::from(!shown), true);
        if got != want {
            wrong.push(format!(
                "column {column} {args:?}: (code, stdout, stderr, older kept) {got:?}, \
                 expected {want:?}\n{}{}",
                ran.stdout, ran.stderr
            ));
        }
    }
    assert!(wrong.is_empty(), "{fault}:\n{}", wrong.join("\n"));
}

fn a_file_that_does_not_parse_is_red_under_every_selection() {
    let p = Project::new(&THREE);
    p.write("features/broken.feature", "no feature here\n");
    red_under_every_selection(&p, "broken.feature", true);
    // The selected scenarios of the other files still run.
    let ran = p.run("plain", &["one"]);
    assert_eq!(ran.code, Some(101));
    assert!(
        ran.stdout.contains("test The counter :: one"),
        "{}",
        ran.stdout
    );
    // The fault keeps its words and gets no name (D79).
    let said = ran.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with(
            &Path::new("features")
                .join("broken.feature")
                .display()
                .to_string()
        ) && !said[0].contains("error["),
        "{said:?}"
    );
}

fn a_file_that_cannot_be_read_is_red_under_every_selection() {
    let p = Project::new(&THREE);
    // A folder under a feature file's name, which no user can read as a file.
    fs::create_dir(p.dir.join("features/broken.feature")).unwrap();
    // The path as the system joins it.
    let path = Path::new("features").join("broken.feature");
    red_under_every_selection(&p, &format!("cannot read {}", path.display()), true);
}

fn a_missing_folder_is_red_under_every_selection() {
    let p = Project::new(&THREE);
    fs::remove_dir_all(p.dir.join("features")).unwrap();
    red_under_every_selection(&p, "does not exist", false);
}

fn an_empty_folder_is_red_under_every_selection() {
    let p = Project::new(&THREE);
    fs::remove_file(p.dir.join("features/counter.feature")).unwrap();
    red_under_every_selection(&p, "no .feature files were found", false);
}

fn a_file_for_a_folder_is_red_under_every_selection() {
    let p = Project::new(&THREE);
    fs::remove_dir_all(p.dir.join("features")).unwrap();
    p.write("features", "");
    red_under_every_selection(&p, "is not a directory \u{2014} nothing", false);
}

#[cfg(unix)]
fn a_folder_that_cannot_be_read_is_red_under_every_selection() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new(&THREE);
    let folder = p.dir.join("features");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    // Given back also where the case fails, so the project can be removed.
    struct GiveBack(std::path::PathBuf);
    impl Drop for GiveBack {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }
    let _back = GiveBack(folder.clone());
    // A user who reads it all the same (root) cannot set this stage.
    if fs::read_dir(&folder).is_err() {
        red_under_every_selection(&p, "cannot read feature dir", false);
    } else {
        println!("not looked at: this user reads a folder that has no permission");
    }
}

fn main() {
    stuck_mode();
    differ_mode();
    child_mode();
    evidence::on_panic();
    let only = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut cases: Vec<(&str, fn())> = vec![
        ("a run that ends by itself", a_run_that_ends_by_itself),
        (
            "a file that cannot be read is red under every selection",
            a_file_that_cannot_be_read_is_red_under_every_selection,
        ),
        (
            "a file that does not parse is red under every selection",
            a_file_that_does_not_parse_is_red_under_every_selection,
        ),
        (
            "a missing folder is red under every selection",
            a_missing_folder_is_red_under_every_selection,
        ),
        (
            "an empty folder is red under every selection",
            an_empty_folder_is_red_under_every_selection,
        ),
        (
            "a file for a folder is red under every selection",
            a_file_for_a_folder_is_red_under_every_selection,
        ),
        ("a definer that panics", a_definer_that_panics),
        (
            "a refused file then a definer that panics",
            a_refused_file_then_a_definer_that_panics,
        ),
        (
            "an exit with 0 while scenarios run",
            an_exit_with_0_while_scenarios_run,
        ),
        (
            "an exit with 0 after the last scenario",
            an_exit_with_0_after_the_last_scenario,
        ),
        (
            "an exit with 0 between scenarios",
            an_exit_with_0_between_scenarios,
        ),
        (
            "an exit with 0 before the copy knew its trials",
            an_exit_with_0_before_the_copy_knew_its_trials,
        ),
        (
            "an exit with 0 before the runner's checks ran",
            an_exit_with_0_before_the_runners_checks_ran,
        ),
        (
            "an exit that beats the copy's own",
            an_exit_that_beats_the_copys_own,
        ),
        (
            "an exit with another code keeps it",
            an_exit_with_another_code_keeps_it,
        ),
        ("a copy that cannot start", a_copy_that_cannot_start),
        (
            "a temporary folder given as a relative path",
            a_temporary_folder_given_as_a_relative_path,
        ),
        ("a run started inside a run", a_run_started_inside_a_run),
        ("copies without end", copies_without_end),
        (
            "a waiting run keeps its file fresh",
            a_waiting_run_keeps_its_file_fresh,
        ),
        (
            "a failed check then an exit with 0",
            a_failed_check_then_an_exit_with_0,
        ),
        (
            "a refused file then an exit with 0",
            a_refused_file_then_an_exit_with_0,
        ),
        ("a panic outside the steps", a_panic_outside_the_steps),
        (
            "a run started first is not the copy",
            a_run_started_first_is_not_the_copy,
        ),
        ("the variable set by hand", the_variable_set_by_hand),
        (
            "a file left by an earlier run",
            a_file_left_by_an_earlier_run,
        ),
        ("what a run leaves", what_a_run_leaves),
        (
            "a pending name that is not the runner's",
            a_pending_name_that_is_not_the_runners,
        ),
        (
            "a manifest that cannot be placed",
            a_manifest_that_cannot_be_placed,
        ),
        ("runs at once", runs_at_once),
        (
            "the copy has the standard input",
            the_copy_has_the_standard_input,
        ),
        ("selections", selections),
        (
            "a red run places its manifest only with a failed row",
            a_red_run_places_its_manifest_only_with_a_failed_row,
        ),
        (
            "only a full run places a manifest",
            only_a_full_run_places_a_manifest,
        ),
        (
            "no run that ends by itself is turned red for having nothing to run",
            no_run_that_ends_by_itself_is_turned_red_for_having_nothing_to_run,
        ),
        ("a move by an absolute path", a_move_by_an_absolute_path),
        (
            "a run whose two processes differ",
            a_run_whose_two_processes_differ,
        ),
        (
            "two processes that differ in nothing that is run",
            two_processes_that_differ_in_nothing_that_is_run,
        ),
        (
            "a difference is refused under every selection",
            a_difference_is_refused_under_every_selection,
        ),
        (
            "a main that starts itself in the second process only",
            a_main_that_starts_itself_in_the_second_process_only,
        ),
        (
            "a main that starts itself in every process",
            a_main_that_starts_itself_in_every_process,
        ),
        (
            "a move that depends on the working folder",
            a_move_that_depends_on_the_working_folder,
        ),
        (
            "a move that cannot be made twice",
            a_move_that_cannot_be_made_twice,
        ),
        (
            "a move to a fresh folder in each process",
            a_move_to_a_fresh_folder_in_each_process,
        ),
        (
            "a move is refused under every selection",
            a_move_is_refused_under_every_selection,
        ),
        ("one process for each trial", one_process_for_each_trial),
        (
            "a second run from the code that builds the trials",
            a_second_run_from_the_code_that_builds_the_trials,
        ),
        ("a second run from a step", a_second_run_from_a_step),
        ("a second run from a thread", a_second_run_from_a_thread),
        (
            "a second run in the first process only",
            a_second_run_in_the_first_process_only,
        ),
        (
            "a second run beside a manifest",
            a_second_run_beside_a_manifest,
        ),
        ("one run is not refused", one_run_is_not_refused),
        (
            "the helper gives up on a run that does not end",
            the_helper_gives_up_on_a_run_that_does_not_end,
        ),
        (
            "the helper gives up on a pipe that another process holds",
            the_helper_gives_up_on_a_pipe_that_another_process_holds,
        ),
        (
            "the helper gives up on a pipe held after the child has ended",
            the_helper_gives_up_on_a_pipe_held_after_the_child_has_ended,
        ),
        (
            "a todo line quotes the first line of the failure",
            a_todo_line_quotes_the_first_line_of_the_failure,
        ),
    ];
    #[cfg(target_os = "linux")]
    cases.push((
        "an exit with 0 in a run with nothing to run is red",
        an_exit_with_0_in_a_run_with_nothing_to_run_is_red,
    ));
    #[cfg(target_os = "linux")]
    cases.push((
        "a staged run fills a small pipe too",
        a_staged_run_fills_a_small_pipe_too,
    ));
    // Signals and these links are Unix's; on Windows a stopped copy is for the
    // CI round.
    #[cfg(unix)]
    cases.extend([
        (
            "a folder that cannot be read is red under every selection",
            a_folder_that_cannot_be_read_is_red_under_every_selection as fn(),
        ),
        (
            "a move into a folder with a line feed in its name",
            a_move_into_a_folder_with_a_line_feed_in_its_name,
        ),
        (
            "a move by a binary with a line feed in its name",
            a_move_by_a_binary_with_a_line_feed_in_its_name,
        ),
        (
            "a manifest place that moves behind a link",
            a_manifest_place_that_moves_behind_a_link,
        ),
        (
            "a manifest place is compared where it would go",
            a_manifest_place_is_compared_where_it_would_go,
        ),
        (
            "a pipe for a feature file holds no first process",
            a_pipe_for_a_feature_file_holds_no_first_process,
        ),
        ("a copy stopped by a signal", a_copy_stopped_by_a_signal),
        (
            "an interrupt of both processes",
            an_interrupt_of_both_processes,
        ),
        ("a killed supervisor", a_killed_supervisor),
        (
            "a copy that cannot take the run's file",
            a_copy_that_cannot_take_the_runs_file,
        ),
        (
            "a temporary folder that is a link",
            a_temporary_folder_that_is_a_link,
        ),
        (
            "a first call that unwinds in the first process makes no second",
            a_first_call_that_unwinds_in_the_first_process_makes_no_second,
        ),
        (
            "an unwinding in the first process ends it",
            an_unwinding_in_the_first_process_ends_it,
        ),
        (
            "a second run that waits while the first call unwinds",
            a_second_run_that_waits_while_the_first_call_unwinds,
        ),
        (
            "a placing fault of several lines",
            a_placing_fault_of_several_lines,
        ),
    ]);
    #[cfg(target_os = "linux")]
    cases.extend([
        ("a wait that fails", a_wait_that_fails as fn()),
        (
            "a second run that cannot be said",
            a_second_run_that_cannot_be_said_leaves_the_run_red,
        ),
        (
            "a second run that cannot be reported",
            a_second_run_that_cannot_be_reported,
        ),
        (
            "an end unknown that cannot be said",
            an_end_unknown_that_cannot_be_said_leaves_the_run_red,
        ),
        ("a variable given twice", a_variable_given_twice),
        (
            "a working folder that cannot be read",
            a_working_folder_that_cannot_be_read,
        ),
        (
            "a notice that cannot be written leaves the run red",
            a_notice_that_cannot_be_written_leaves_the_run_red,
        ),
        (
            "no line that cannot be written changes the code",
            no_line_that_cannot_be_written_changes_the_code,
        ),
        (
            "a copy that ends with another code than it said",
            a_copy_that_ends_with_another_code_than_it_said,
        ),
        (
            "a last report that cannot be written",
            a_last_report_that_cannot_be_written,
        ),
        (
            "a scenario's or the manifest's report that cannot be written",
            a_scenario_or_manifest_report_that_cannot_be_written,
        ),
        (
            "a report that is lost ends the copy at once",
            a_report_that_is_lost_ends_the_copy_at_once,
        ),
        (
            "a lost report ends the copy also where a thread is held",
            a_lost_report_ends_the_copy_also_where_a_thread_is_held,
        ),
        (
            "a report lost while the copy is ending leaves the run red",
            a_report_lost_while_the_copy_is_ending_leaves_the_run_red,
        ),
        (
            "a todo line that cannot be written changes nothing",
            a_todo_line_that_cannot_be_written_changes_nothing,
        ),
        (
            "a manifest that cannot be written whole",
            a_manifest_that_cannot_be_written_whole,
        ),
        (
            "a run file another process takes first",
            a_run_file_another_process_takes_first,
        ),
        (
            "a folder fault then an exit with 0",
            a_folder_fault_then_an_exit_with_0,
        ),
    ]);
    let mut ran = 0;
    let mut failed = 0;
    for (name, case) in cases {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        ran += 1;
        evidence::begin();
        match catch_unwind(case) {
            Ok(()) => println!("supervised-copy: {name} ok"),
            Err(_) => {
                failed += 1;
                println!("supervised-copy: {name} FAILED");
            }
        }
    }
    if ran == 0 || failed > 0 {
        println!("supervised-copy: {failed} of {ran} cases failed");
        exit(101);
    }
    println!("supervised-copy: all {ran} cases ok");
}
