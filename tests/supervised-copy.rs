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
use std::panic::catch_unwind;
use std::process::{exit, Stdio};
use std::time::Duration;

#[path = "evidence/evidence.rs"]
mod evidence;
#[path = "supervised/project.rs"]
mod project;

use evidence::Child;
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
    let line = early("after the scenario \"The counter :: saved\" had failed");
    until_the_exit_came_first(&p, "manifest", Some(OLDER)).is(101, &[&line]);
    assert_eq!(p.read(MANIFEST), OLDER);

    // Every scenario passed and no manifest asked for: green, no line (D103),
    // although the exit left out a check trial of the runner's own (map
    // question 18, the narrowest reading).
    let p = Project::new(&[("shown", "nothing"), ("saved", "later 0")]).with_a_long_last_check();
    until_the_exit_came_first(&p, "plain", Some(OLDER)).is(0, &[]);
    // The same with a manifest asked for: red, that line alone (D134).
    until_the_exit_came_first(&p, "manifest", Some(OLDER)).is(101, &[UNPLACED]);
    assert_eq!(p.read(MANIFEST), OLDER);
    assert_eq!(p.left_in_tmp(), Vec::<String>::new());

    // The same with a refusal on record that a step caught: never green.
    let p = Project::new(&[("shown", "refusal"), ("saved", "later 0")]).with_a_long_last_check();
    until_the_exit_came_first(&p, "plain", Some(OLDER))
        .is(101, &[&stopped("ended with code 0", "")]);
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
        .is(101, &[&stopped("ended with code 0", "")]);
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// The experiment behind working assumption 3: the copy has written its
/// pending file, and another thread's exit beats its own. Every try is judged,
/// whichever exit won; the case fails if the thread never won.
fn an_exit_that_beats_the_copys_own() {
    let after = early("after the scenario \"The counter :: saved\" had failed");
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
    let after = early("after the scenario \"The counter :: saved\" had failed");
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
    let end = " No scenario ran; the runner never runs without supervision. Fix the cause named and run again.";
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
            " could not start: Permission denied (os error 13).",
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
        ran.said()[0].contains("could not start: 8 supervised runs are nested already"),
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
            && line.contains("could not start: 8 supervised runs are nested already")),
        "{said:?}"
    );

    // The same when `main` removes the variable, and the depth with it.
    let p = Project::new(&THREE);
    let ran = p.run("clear-env", &[]);
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert!(
        ran.said()[0].contains("could not start: 32 runs of this binary with these arguments"),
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
    let ended = stopped("ended with code 0", "");
    // A step that no definition binds: the binding guard fails, and the
    // scenario itself is ignored.
    let unbound = format!(
        "{}\n  Scenario: unbound\n    Given nobody wrote this step\n",
        feature_text("The counter", &[("one", "later 0")])
    );
    // A feature file that does not parse: none of its scenarios is counted.
    let broken = "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n";
    for (name, text) in [("counter", unbound.as_str()), ("Aa", broken)] {
        for mode in ["plain", "manifest"] {
            let p = Project::new(&[("one", "later 0")]).with_a_long_last_check();
            p.write(&format!("features/{name}.feature"), text);
            let ran = until_the_exit_came_first(&p, mode, Some(OLDER));
            ran.is(101, &[&ended]);
            assert!(ran.stdout.contains("... FAILED"), "{}", ran.stdout);
            assert_eq!(p.read(MANIFEST), OLDER);
        }
    }
    // A file that does not parse, whose check had not run yet: a run that
    // asked for no manifest stays green (map question 18); one that did is
    // red all the same, as it places none (D134).
    let p = Project::new(&[("one", "later 0")]).with_a_long_last_check();
    p.write("features/zz.feature", broken);
    // Come later, that check has run and failed, as in the cases above.
    let zz = "zz :: parses";
    until_the_exit_came_before(&p, "plain", zz).is(0, &[]);
    until_the_exit_came_before(&p, "manifest", zz).is(101, &[UNPLACED]);
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// The check of a folder with no feature file is a check of the runner's own
/// too: failed, or not yet run where a manifest was asked for, it is not
/// followed by a green run (D17, D134). A `--list` run is no full run, so an
/// early end of it says nothing about its manifest.
#[cfg(target_os = "linux")]
fn a_folder_fault_then_an_exit_with_0() {
    // Room for the trial's own lines, not for the report of the failure.
    const AFTER_THE_CHECK: usize = 65536 - 90;
    // No room at all: the harness blocks before it runs a trial.
    const BEFORE_THE_CHECK: usize = 65536;
    let p = Project::new(&THREE);
    fs::remove_file(p.dir.join("features/counter.feature")).unwrap();
    for mode in ["plain", "manifest"] {
        let ran = blocked_at(&p, mode, &[], AFTER_THE_CHECK);
        assert!(ran.stdout.contains("... FAILED"), "{}", ran.stdout);
        ran.is(101, &[&stopped("ended with code 0", "")]);
    }
    let ran = blocked_at(&p, "manifest", &[], BEFORE_THE_CHECK);
    assert!(!ran.stdout.contains("FAILED"), "{}", ran.stdout);
    ran.is(101, &[UNPLACED]);
    // No manifest asked for: an exit that leaves a check out (map question 18).
    blocked_at(&p, "plain", &[], BEFORE_THE_CHECK).is(0, &[]);
    blocked_at(&p, "manifest", &["--list"], BEFORE_THE_CHECK).is(0, &[]);

    // The same for a `--list` run with a file that does not parse.
    let p = Project::new(&[]);
    p.write(
        "features/zz.feature",
        "Feature: A\n  Scenario: broken\n    Given x\n    \"\"\"\n",
    );
    p.write(MANIFEST, OLDER);
    blocked_at(&p, "manifest", &["--list"], BEFORE_THE_CHECK).is(0, &[]);
    assert_eq!(p.read(MANIFEST), OLDER);
}

/// A refused feature file, then an exit with 0: on record, so never green.
fn a_refused_file_then_an_exit_with_0() {
    let p = Project::new(&[("one", "later 0")]).with_a_long_last_check();
    p.write("features/Aa.feature", "Feature: A\u{200B}\n");
    until_the_exit_came_first(&p, "plain", None).is(101, &[&stopped("ended with code 0", "")]);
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
    let line = early("after the scenario \"The counter :: one\" had failed");
    until_the_exit_came_first(&p, "bad-world", None).is(101, &[&line]);
}

/// A run that `main` starts before its own, which differs from it only in its
/// arguments, only in its binary, or only in the name of one variable, does not
/// take the run's file. Windows takes two names that differ in letter case only
/// for one, so no process can be told apart by them there.
fn a_run_started_first_is_not_the_copy() {
    let mut modes = vec!["args-first", "other-first", "name-first"];
    if cfg!(unix) {
        modes.extend(["case-first", "case-instead"]);
    }
    for mode in modes {
        let p = Project::new(&THREE);
        fs::copy(std::env::current_exe().unwrap(), p.dir.join("other-binary")).unwrap();
        p.run(mode, &[]).is(0, &[]);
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
    ran.is(101, &["the supervised copy ran, but the system does not say how it ended: No child processes (os error 10). The run is red and places no manifest. Start the test binary without ignoring SIGCHLD."]);
    assert_eq!(p.read(MANIFEST), OLDER);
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
    // `run_with` writes nothing and so does not look.
    p.run("seam manifest", &[]).is(0, &[]);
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
        &[
            "the runner cannot report to its supervisor, so this run cannot be judged: File too large (os error 27)",
            &stopped("ended with code 101", " with code 101"),
        ],
    );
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

/// The run is refused for the working folder its copy reached `run()` in: one
/// line, no scenario, nothing written. Gives the folder the line names.
fn moved_again(p: &Project, ran: &Ran) -> String {
    let start = "error[copy-start-failed]: the supervised copy of ";
    let cause = " could not start: it reached run() in the working folder ";
    let end = ", not the folder the first process was in. The code before run() runs in both processes: change the working folder to one that does not depend on the working folder, or change it in a definer or a step. No scenario ran; the runner never runs without supervision. Fix the cause named and run again.";
    assert_eq!(ran.code, Some(101), "{}", ran.stderr);
    assert_eq!(ran.stdout, "", "no scenario's name, no trial");
    assert_eq!(ran.stderr.lines().count(), 1, "{}", ran.stderr);
    let said = ran.said();
    assert!(
        said.len() == 1 && said[0].starts_with(start) && said[0].ends_with(end),
        "{said:?}"
    );
    let folder = said[0].split_once(cause).expect("the cause").1;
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

/// Nor does a line feed in the path of the binary, which the same line names.
#[cfg(unix)]
fn a_move_by_a_binary_in_a_folder_with_a_line_feed_in_its_name() {
    let p = a_project_with_two_folders_down();
    let folder = p.dir.with_file_name("bin\nfolder");
    fs::create_dir(&folder).unwrap();
    let exe = folder.join("binary");
    fs::copy(std::env::current_exe().unwrap(), &exe).expect("copy the binary");
    let ran = run_fresh(&mut p.command_of(&exe, "manifest moves-relative", &[]));
    moved_again(&p, &ran);
    assert!(ran.stderr.contains("bin\\nfolder/binary"), "{}", ran.stderr);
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
            && said[0].contains(" could not start: the working folder cannot be read: "),
        "{}",
        ran.stderr
    );
}

/// The output without the time a run took.
fn untimed(text: &str) -> String {
    text.lines()
        .map(|l| l.split("; finished in ").next().unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Under every selection the supervised run prints and ends as the same
/// trials do with no supervisor (`run_with`), and places a manifest only when
/// every scenario ran.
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
        (&["--skip", "Parked"], 0, true),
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
        let plain = p.run("seam manifest", &args);
        assert_eq!(
            p.read(MANIFEST),
            OLDER,
            "{args:?}: `run_with` places nothing"
        );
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

fn main() {
    child_mode();
    evidence::on_panic();
    let only = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut cases: Vec<(&str, fn())> = vec![
        ("a run that ends by itself", a_run_that_ends_by_itself),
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
        ("a move by an absolute path", a_move_by_an_absolute_path),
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
    ];
    // Signals and these links are Unix's; on Windows a stopped copy is for the
    // CI round.
    #[cfg(unix)]
    cases.extend([
        (
            "a move into a folder with a line feed in its name",
            a_move_into_a_folder_with_a_line_feed_in_its_name as fn(),
        ),
        (
            "a move by a binary in a folder with a line feed in its name",
            a_move_by_a_binary_in_a_folder_with_a_line_feed_in_its_name,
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
            "a placing fault of several lines",
            a_placing_fault_of_several_lines,
        ),
    ]);
    #[cfg(target_os = "linux")]
    cases.extend([
        ("a wait that fails", a_wait_that_fails as fn()),
        ("a variable given twice", a_variable_given_twice),
        (
            "a working folder that cannot be read",
            a_working_folder_that_cannot_be_read,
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
