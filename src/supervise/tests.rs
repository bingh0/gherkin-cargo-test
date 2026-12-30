use super::*;

/// A report from the lines a copy writes.
fn report(lines: &str) -> Report {
    read_report(format!("{FILE_HEAD} id digest\n{lines}").as_bytes())
}

const EARLY: &str = "error[early-exit]: the process ended early, with code 0, ";
/// How the forms with a scenario running end.
const EARLY_END: &str = ". The run is red. Remove the exit call, or let the step fail.";
/// How every other form ends: no step is running there.
const EARLY_END_UNRUN: &str = ". The run is red. Remove the exit call.";
const STOPPED: &str = "error[copy-stopped]: the supervised copy ";
const FIND: &str = " Code of the test program may have ended the process (main, a definer, the check of a need, or a step), or something outside stopped it, such as a job's time limit. Find which: the output above may show it.";
const UNPLACED: &str = "error[unplaced-manifest]: the run ended before its manifest features/m.ndjson was placed. Where a manifest was asked for and none is placed, the run cannot be green. Let the process end by itself after the last scenario.";

/// The judgement, row by row: what the copy reported, how it ended, and the
/// code, the line and the placing the supervisor answers with.
#[test]
fn the_verdict_of_every_way_a_copy_can_end() {
    let two = "plan 2\nstart 1 F :: a\npassed 1\nstart 2 F :: b\npassed 2\n";
    let one_failed = "plan 2\nstart 1 F :: a\nstart 2 F :: b\nfailed 1\npassed 2\n";
    let owing = two.replace("plan 2", "plan 2 features/m.ndjson");
    let owing_failed = one_failed.replace("plan 2", "plan 2 features/m.ndjson");
    let written = "manifest 2 3\n/mrow\n";
    let code = Ended::Code;
    let stopped_0 = format!("{STOPPED}ended with code 0 before it finished. The run is red.{FIND}");
    // Two checks were due and one has ended.
    let checked = format!("{two}checks 2\ncheck-ended\n");
    let before_scenarios = format!("{EARLY}before every scenario had run{EARLY_END_UNRUN}");
    let before_checks = format!("{EARLY}before every check of the runner had run{EARLY_END_UNRUN}");
    let after =
        |name: &str| format!("{EARLY}after the scenario \"{name}\" had failed{EARLY_END_UNRUN}");
    let after_check = |name: &str| {
        format!("{EARLY}after the runner's own check \"{name}\" had failed{EARLY_END_UNRUN}")
    };
    let rows: Vec<(&str, String, Ended, i32, String, bool)> = vec![
        // The copy ended as it said it would (D17).
        ("finished green", format!("{two}finished 0\n"), code(0), 0, String::new(), false),
        ("finished red", format!("{one_failed}finished 101\n"), code(101), 101, String::new(), false),
        ("finished, manifest written", format!("{owing}{written}finished 0\n"), code(0), 0, String::new(), true),
        ("finished red, manifest written", format!("{owing_failed}{written}finished 101\n"), code(101), 101, String::new(), true),
        ("finished green, manifest owed and not written", format!("{owing}finished 0\n"), code(0), 101, UNPLACED.into(), false),
        ("a refusal after the copy read its record", format!("{owing}{written}refused\nfinished 0\n"), code(0), 101, String::new(), false),
        ("a refusal, a red end, a manifest written before it", format!("{owing}{written}refused\nfinished 101\n"), code(101), 101, String::new(), false),
        ("a scenario's end was not reported", format!("plan 1 features/m.ndjson\nstart 1 F :: a\n{written}finished 101\n"), code(101), 101, String::new(), false),
        ("no scenario in the run", "plan 0\nfinished 0\n".into(), code(0), 0, String::new(), false),
        // Code 0 while something ran (D18).
        ("one running", "plan 2\nstart 1 F :: a\npassed 1\nstart 2 F :: b\n".into(), code(0), 101,
            format!("{EARLY}while the scenario \"F :: b\" was running{EARLY_END}"), false),
        ("one running, one failed before", "plan 2\nstart 1 F :: a\nfailed 1\nstart 2 F :: b\n".into(), code(0), 101,
            format!("{EARLY}while the scenario \"F :: b\" was running{EARLY_END}"), false),
        ("three running, one ended", "plan 9\nstart 2 F :: b\nstart 1 F :: a\nstart 3 G :: c\nstart 4 G :: d\npassed 1\n".into(), code(0), 101,
            format!("{EARLY}while these scenarios were running: \"F :: b\"; \"G :: c\"; \"G :: d\"{EARLY_END}"), false),
        ("running, and it said it was finished", "plan 1\nstart 1 F :: a\nfinished 0\n".into(), code(0), 101,
            format!("{EARLY}while the scenario \"F :: a\" was running{EARLY_END}"), false),
        // Code 0 after a failure, none running: the one that failed first.
        ("after two failures", "plan 3\nstart 1 F :: a\nstart 2 F :: b\nfailed 2\nfailed 1\n".into(), code(0), 101,
            after("F :: b"), false),
        ("after a failure, all ended, manifest owed", owing_failed.clone(), code(0), 101,
            after("F :: a"), false),
        ("the exit beat a red end", format!("{owing_failed}{written}finished 101\n"), code(0), 101,
            after("F :: a"), false),
        // Every scenario ended and passed (D103, D134). A report without a
        // `checks` line names no check that was due.
        ("clean, then code 0", two.into(), code(0), 0, String::new(), false),
        ("clean, then code 0, manifest owed", owing.clone(), code(0), 101, UNPLACED.into(), false),
        ("clean, then code 0, manifest pending", format!("{owing}{written}"), code(0), 101, UNPLACED.into(), false),
        // D176: every check that was due has ended too.
        ("clean, every check due ended", format!("{checked}check-ended\n"), code(0), 0, String::new(), false),
        ("clean, no check was due", format!("{two}checks 0\n"), code(0), 0, String::new(), false),
        ("clean, a check due had not run", checked.clone(), code(0), 101, before_checks.clone(), false),
        ("clean, no check due had run", format!("{two}checks 1\n"), code(0), 101, before_checks.clone(), false),
        ("no scenario to run, a check due had not run", "plan 0\nchecks 1\n".into(), code(0), 101, before_checks.clone(), false),
        // No scenario was to run and the copy did not say it had finished:
        // red (the owner, 2026-12-29).
        ("no scenario to run, its one check ended", "plan 0\nchecks 1\ncheck-ended\n".into(), code(0), 101, stopped_0.clone(), false),
        ("nothing to run at all", "plan 0\nchecks 0\n".into(), code(0), 101, stopped_0.clone(), false),
        ("nothing to run at all, two runs of it", "plan 0\nplan 0\n".into(), code(0), 101, stopped_0.clone(), false),
        ("nothing to run at all, manifest withheld", "plan 0\nwithheld features/m.ndjson\n".into(), code(0), 101, UNPLACED.into(), false),
        // A folder whose every scenario is parked, in a full run: its manifest
        // is owed, and placed or missed as any other.
        ("nothing to run at all, manifest owed", "plan 0 features/m.ndjson\n".into(), code(0), 101, UNPLACED.into(), false),
        ("nothing to run at all, manifest written", format!("plan 0 features/m.ndjson\n{written}finished 0\n"), code(0), 0, String::new(), true),
        ("nothing to run at all, and it said so", "plan 0\nchecks 0\nfinished 0\n".into(), code(0), 0, String::new(), false),
        // The border, over one report: with a check still due the run was cut
        // before every check (`early-exit`), with a manifest owed or withheld
        // too; with every check ended only the placing was left.
        ("a check due had not run, manifest owed", checked.replace("plan 2", "plan 2 features/m.ndjson"), code(0), 101, before_checks.clone(), false),
        ("every check ended, manifest owed", format!("{}check-ended\n", checked.replace("plan 2", "plan 2 features/m.ndjson")), code(0), 101, UNPLACED.into(), false),
        ("a check due had not run, manifest withheld", format!("{checked}withheld features/m.ndjson\n"), code(0), 101, before_checks.clone(), false),
        ("every check ended, manifest withheld", format!("{checked}check-ended\nwithheld features/m.ndjson\n"), code(0), 101, UNPLACED.into(), false),
        // The copy that ends as it said it would has run every check.
        ("finished green, its checks ended", format!("{checked}check-ended\nfinished 0\n"), code(0), 0, String::new(), false),
        // Between two scenarios: nothing running, none failed, some not run.
        ("some had not run", "plan 3\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, before_scenarios.clone(), false),
        ("some had not run, manifest owed", "plan 3 features/m.ndjson\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, before_scenarios.clone(), false),
        ("some had not run, manifest withheld", "plan 3\nwithheld features/m.ndjson\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, before_scenarios.clone(), false),
        ("none had run", "plan 3\n".into(), code(0), 101, before_scenarios.clone(), false),
        // What a scenario did is said before what was not run.
        ("a scenario running, a check due had not run", "plan 1\nchecks 1\nstart 1 F :: a\n".into(), code(0), 101,
            format!("{EARLY}while the scenario \"F :: a\" was running{EARLY_END}"), false),
        ("a scenario had failed, a check due had not run", "plan 1\nchecks 1\nstart 1 F :: a\nfailed 1\n".into(), code(0), 101,
            after("F :: a"), false),
        ("some had not run, nor a check", "plan 3\nchecks 2\ncheck-ended\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, before_scenarios, false),
        // Not over, and the words of `early-exit` are not vouched for: the
        // copy never said how many scenarios it was to run, or something
        // else made the run red already.
        ("before the plan", String::new(), code(0), 101, stopped_0.clone(), false),
        ("a refusal on record", format!("{two}refused\n"), code(0), 101, stopped_0.clone(), false),
        ("some had not run, a refusal on record", "plan 3\nstart 1 F :: a\npassed 1\nrefused\n".into(), code(0), 101, stopped_0.clone(), false),
        // A line with no name (no copy of this version writes one): no form of
        // `early-exit` can be said of it.
        ("a failed check with no name", "plan 3\nfailed-check\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, stopped_0.clone(), false),
        ("some had not run, the exit beat a red end", "plan 3\nstart 1 F :: a\npassed 1\nfinished 101\n".into(), code(0), 101, stopped_0.clone(), false),
        ("a check due had not run, a refusal on record", format!("{checked}refused\n"), code(0), 101, stopped_0.clone(), false),
        ("the exit beat a red end with no failed scenario", format!("{two}finished 101\n"), code(0), 101, stopped_0, false),
        // Code 0 after a check of the runner's own failed, none running, no
        // scenario failed: the first check reported is named.
        ("some had not run, a failed check", "plan 3\nfailed-check F :: parses\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, after_check("F :: parses"), false),
        ("a check due had not run, another had failed", format!("{checked}failed-check F :: parses\n"), code(0), 101, after_check("F :: parses"), false),
        ("two checks had failed", format!("{two}failed-check b  c\nfailed-check a\n"), code(0), 101, after_check("b  c"), false),
        ("a failed check, all else ended", format!("{two}failed-check a\n"), code(0), 101, after_check("a"), false),
        ("a failed check, a refusal on record", format!("{two}refused\nfailed-check refused: empty\n"), code(0), 101, after_check("refused: empty"), false),
        ("a failed check, manifest owed", format!("{owing}failed-check a\n"), code(0), 101, after_check("a"), false),
        ("a failed check, the exit beat the red end", format!("{two}failed-check a\nfinished 101\n"), code(0), 101, after_check("a"), false),
        ("a failed check, a scenario running", "plan 1\nfailed-check a\nstart 1 F :: a\n".into(), code(0), 101,
            format!("{EARLY}while the scenario \"F :: a\" was running{EARLY_END}"), false),
        ("a failed check, a scenario failed", "plan 1\nfailed-check a\nstart 1 F :: a\nfailed 1\n".into(), code(0), 101, after("F :: a"), false),
        // Another code is kept (D18).
        ("code 3 in a scenario", "plan 1\nstart 1 F :: a\n".into(), code(3), 3,
            format!("{STOPPED}ended with code 3 before it finished. The run is red with code 3.{FIND}"), false),
        ("code 3 beat a green end", format!("{owing}{written}finished 0\n"), code(3), 3,
            format!("{STOPPED}ended with code 3 before it finished. The run is red with code 3.{FIND}"), false),
        // A signal (D20), also after the copy said it was finished.
        ("signal 9", "plan 1\nstart 1 F :: a\n".into(), Ended::Signal(Some(9)), 101,
            format!("{STOPPED}was stopped by signal 9 before it finished. The run is red.{FIND}"), false),
        ("signal 15, manifest written", format!("{owing}{written}finished 0\n"), Ended::Signal(Some(15)), 101,
            format!("{STOPPED}was stopped by signal 15 before it finished. The run is red.{FIND}"), false),
        ("no code and no signal", String::new(), Ended::Signal(None), 101,
            format!("{STOPPED}was stopped by signal unknown before it finished. The run is red.{FIND}"), false),
    ];
    for (row, lines, ended, code, line, place) in rows {
        let want = Verdict {
            code,
            line: (!line.is_empty()).then_some(line),
            place,
        };
        assert_eq!(judge(&report(&lines), ended), want, "{row}");
    }
}

#[test]
fn the_runs_file_is_read_as_it_was_written() {
    let read = report(
        "plan 3 features/my m.ndjson\nstart 1 F :: a  b\nstart 2 F :: c\npassed 1\n\
         manifest 9 21\n/tmp/a\nb \n{\"x\":1}\nfinished 3\nyzfinished 101\nstart 3 torn",
    );
    assert_eq!(
        read,
        Report {
            to_run: Some(3),
            owed: Some("features/my m.ndjson".into()),
            withheld: None,
            scenarios: vec![
                (1, "F :: a  b".into(), State::Passed),
                (2, "F :: c".into(), State::Running),
            ],
            failed_first: None,
            refused: false,
            failed_check: None,
            second_run: None,
            checks: 0,
            checks_ended: 0,
            written: None,
            finished: None,
        },
        "sizes that do not fit are not guessed at"
    );
    // The path and the text may hold line feeds and the words of a report.
    let text = "{\"x\":1}\nfinished 3\nrefused\n";
    let path = "/tmp/a\nb";
    // In the bytes in which this system's paths cross: on Windows not its text.
    let crossing = path_bytes(Path::new(path));
    let sizes = format!("plan 0\nmanifest {} {}\n", crossing.len(), text.len());
    let mut lines = sizes.into_bytes();
    lines.extend(crossing);
    lines.extend(text.as_bytes());
    lines.extend(b"\nfinished 101\nfinished 0");
    let read = read_report(&lines);
    assert_eq!(
        read.written,
        Some(Written {
            real: PathBuf::from(path),
            text: text.into()
        })
    );
    assert!(!read.refused);
    // A last line with no line feed was cut short.
    assert_eq!(read.finished, Some(101));
}

/// The manifest's path crosses to the supervisor unharmed, whatever it holds.
/// These bytes hold a zero, a line feed and the words of a report, and are
/// Unicode neither on Unix nor on Windows, which takes them two by two: some of
/// those are lone surrogates. The path and the text each hold a letter of two
/// bytes: a length is a number of bytes, not of letters.
#[test]
fn any_path_crosses_to_the_supervisor_as_it_is() {
    let mut bytes: Vec<u8> = (0..=255).rev().collect();
    bytes.extend("\nrefused\nfinished 3\né".as_bytes());
    assert_eq!(bytes.len() % 2, 0, "Windows has no path of half a unit");
    let real = path_from(&bytes);
    assert_eq!(real.to_str(), None);
    let text = "{\"é\":1}\n";
    let mut lines = b"plan 0\n".to_vec();
    lines.extend(manifest_report(&real, text));
    lines.extend(b"finished 0\n");
    let read = read_report(&lines);
    let written = read.written.expect("the manifest");
    assert_eq!(path_bytes(&written.real), bytes);
    assert_eq!((written.real, &*written.text), (real, text));
    assert_eq!((read.refused, read.finished), (false, Some(0)));
}

#[test]
fn a_name_stays_on_one_line_as_the_siblings_does() {
    assert_eq!(one_line("a\r\nb\nc\rd"), "a\\nb\\nc\rd");
}

#[test]
fn the_temporary_folder_is_inside_a_project_only_when_a_project_holds_both() {
    let around = |cwd: &str, temp: &str, projects: &[&str]| {
        project_around(Path::new(cwd), Path::new(temp), &|dir: &Path| {
            projects.iter().any(|p| Path::new(p) == dir)
        })
    };
    // The usual case, and a fixture project inside the temporary folder.
    assert_eq!(around("/work/p", "/tmp", &["/work/p"]), None);
    assert_eq!(around("/tmp/x/p", "/tmp", &["/tmp/x/p"]), None);
    // Started by hand from a folder that is no project, `/` too.
    assert_eq!(around("/", "/tmp", &["/work/p"]), None);
    assert_eq!(
        around("/work/p", "/work/p/target/tmp", &["/work/p"]),
        Some(PathBuf::from("/work/p"))
    );
    // A workspace member's run, the folder elsewhere in the workspace.
    assert_eq!(
        around("/ws/member", "/ws/target/tmp", &["/ws", "/ws/member"]),
        Some(PathBuf::from("/ws"))
    );
    // Another project's folder is not this project's.
    assert_eq!(
        around("/work/p", "/work/q/tmp", &["/work/p", "/work/q"]),
        None
    );
}

#[test]
fn a_failed_check_and_a_withheld_manifest_are_judged() {
    let code = Ended::Code;
    let two = "plan 1\nstart 1 F :: a\npassed 1\n";
    let failed = format!("{two}failed-check F :: parses\n");
    let verdict = judge(&report(&failed), code(0));
    assert_eq!(
        (verdict.code, verdict.line.unwrap(), verdict.place),
        (
            101,
            format!(
                "{EARLY}after the runner's own check \"F :: parses\" had failed{EARLY_END_UNRUN}"
            ),
            false
        )
    );
    // The copy that comes to its own end is judged by its code.
    let ran = judge(&report(&format!("{failed}finished 101\n")), code(101));
    assert_eq!((ran.code, ran.line), (101, None));
    let withheld = judge(
        &report(&format!("{two}withheld features/m.ndjson\n")),
        code(0),
    );
    assert_eq!(
        (withheld.code, withheld.line, withheld.place),
        (101, Some(UNPLACED.to_string()), false)
    );
    // A withheld manifest does not turn a run that ends by itself red.
    let own = format!("{two}withheld features/m.ndjson\nfinished 0\n");
    assert_eq!(judge(&report(&own), code(0)).code, 0);
}

/// A second call of `run()` is the one line of the run, however the copy
/// went on to end and whatever else it reported.
#[test]
fn a_second_run_is_judged_before_everything_else() {
    let read = report(
        "plan 1\nrefused\nstart 1 F :: a\nsecond-run the line\nsecond-run a later one\nfinished 0\n",
    );
    for ended in [Ended::Code(0), Ended::Code(101), Ended::Signal(Some(9))] {
        assert_eq!(
            judge(&read, ended),
            Verdict {
                code: 101,
                line: Some("the line".to_string()),
                place: false
            }
        );
    }
}

/// A report that the first process cannot read is red under
/// `copy-report-failed`, whatever the copy did, and places nothing (the
/// owner, 2026-12-30). No broken disk is needed: the judgement takes what the
/// read gave.
#[test]
fn a_report_that_cannot_be_read_is_red_under_its_own_name() {
    let unread = || Err(std::io::Error::other("it is\ngone"));
    let line = "error[copy-report-failed]: the report of the supervised copy cannot be read: it is\\ngone. The run is red: what is not reported cannot be judged.";
    // The copy's own failure code is kept (D18); its 0 is not a success here.
    for (ended, code) in [(0, 101), (101, 101), (3, 3)] {
        let (report, verdict) = judge_read(unread(), None, Ended::Code(ended));
        let want = Verdict {
            code,
            line: Some(line.to_string()),
            place: false,
        };
        assert_eq!((verdict, report.written), (want, None), "code {ended}");
    }
    // A signal keeps its own line: it is true there and names the cause.
    let (_, verdict) = judge_read(unread(), None, Ended::Signal(Some(9)));
    assert_eq!(
        verdict.line,
        Some(format!(
            "{STOPPED}was stopped by signal 9 before it finished. The run is red.{FIND}"
        ))
    );
    assert_eq!(verdict.code, 101);
    // A second call of `run()` that this process saw needs no report, and
    // comes before everything else.
    let second = Some("the line".to_string());
    let (_, verdict) = judge_read(unread(), second.clone(), Ended::Code(0));
    assert_eq!(verdict.line, second);
    // A report that can be read is judged by what it says.
    let bytes = format!("{FILE_HEAD} id digest\nplan 0\nfinished 0\n").into_bytes();
    let (report, verdict) = judge_read(Ok(bytes), None, Ended::Code(0));
    assert_eq!(
        (report.to_run, verdict.code, verdict.line),
        (Some(0), 0, None)
    );
}

/// The two forms of `early-exit` about what had not run yet, whole: the text
/// the owner approved and the sibling prints.
#[test]
fn the_two_lines_of_an_exit_before_all_had_run() {
    assert_eq!(BEFORE_EVERY_SCENARIO, "before every scenario had run");
    assert_eq!(
        BEFORE_EVERY_CHECK,
        "before every check of the runner had run"
    );
    let line = judge(
        &report("plan 2\nstart 1 F :: a\npassed 1\n"),
        Ended::Code(0),
    )
    .line;
    assert_eq!(
        line.as_deref(),
        Some(
            "error[early-exit]: the process ended early, with code 0, before every scenario had \
             run. The run is red. Remove the exit call."
        )
    );
    let line = judge(
        &report("plan 1\nchecks 1\nstart 1 F :: a\npassed 1\n"),
        Ended::Code(0),
    )
    .line;
    assert_eq!(
        line.as_deref(),
        Some(
            "error[early-exit]: the process ended early, with code 0, before every check of the \
             runner had run. The run is red. Remove the exit call."
        )
    );
}

/// What a copy writes is what the supervisor reads: the plan with its checks
/// in one report, and a line for each check that ends.
#[test]
fn the_copy_reports_the_checks_that_are_due_and_each_that_ends() {
    let path = std::env::temp_dir().join(format!("gct-checks-{}", placing::new_run_id()));
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    let copy = Copy {
        file,
        run_id: placing::new_run_id(),
        folder: String::new(),
        what: Default::default(),
        next: AtomicU64::new(1),
    };
    copy.plan(2, 3, Some("features/m.ndjson"), None);
    copy.check_ended();
    copy.check_failed("a\nb :: parses");
    copy.check_ended();
    let written = fs::read_to_string(&path).unwrap();
    let _ = fs::remove_file(&path);
    assert_eq!(
        written,
        "plan 2 features/m.ndjson\nchecks 3\ncheck-ended\nfailed-check a\\nb :: parses\ncheck-ended\n"
    );
    let read = read_report(written.as_bytes());
    assert_eq!(
        (
            read.to_run,
            read.owed.as_deref(),
            read.checks,
            read.checks_ended,
            read.failed_check.as_deref()
        ),
        (
            Some(2),
            Some("features/m.ndjson"),
            3,
            2,
            Some("a\\nb :: parses")
        )
    );
}

/// The plan, its checks and a withheld manifest are ONE write, so that no end
/// of the process leaves a part unsaid: a report with no `checks` line names
/// no check that was due, and one with no `withheld` line is judged as if no
/// manifest was asked for. Either could be green. A socket of datagrams keeps
/// each write apart, as a file does not.
#[cfg(unix)]
#[test]
fn the_plan_and_its_checks_are_one_write() {
    use std::os::{fd::OwnedFd, unix::net::UnixDatagram};
    let (ours, reader) = UnixDatagram::pair().unwrap();
    let copy = Copy {
        file: File::from(OwnedFd::from(ours)),
        run_id: placing::new_run_id(),
        folder: String::new(),
        what: Default::default(),
        next: AtomicU64::new(1),
    };
    let one_write = |owed, withheld| {
        copy.plan(2, 3, owed, withheld);
        let mut first = [0; 200];
        let size = reader.recv(&mut first).unwrap();
        String::from_utf8_lossy(&first[..size]).into_owned()
    };
    let path = Some("features/m.ndjson");
    assert_eq!(
        one_write(path, None),
        "plan 2 features/m.ndjson\nchecks 3\n"
    );
    assert_eq!(
        one_write(None, path),
        "plan 2\nchecks 3\nwithheld features/m.ndjson\n"
    );
}

/// The variable that gives a child of the test below the report to lose.
const LOSE: &str = "GCT_TEST_LOSE_REPORT";

/// Make this report where the run's file cannot be written. Never returns
/// when the runner does what it should.
fn lose(which: &str) -> ! {
    let path = std::env::temp_dir().join(format!("gct-report-{}", placing::new_run_id()));
    fs::write(&path, "").unwrap();
    let file = File::open(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let copy: &'static Copy = Box::leak(Box::new(Copy {
        file,
        run_id: placing::new_run_id(),
        folder: String::new(),
        what: Default::default(),
        next: AtomicU64::new(1),
    }));
    let check = |body: fn() -> Result<(), libtest_mimic::Failed>| {
        let trial = crate::Watch::new(Some(copy)).check("checked", body).trial;
        let mut args = libtest_mimic::Arguments::from_iter(["check", "--test-threads", "1"]);
        args.quiet = true;
        let _ = libtest_mimic::run(&args, vec![trial]);
    };
    match which {
        "plan" => copy.plan(1, 0, None, None),
        "check_failed" => copy.check_failed("checked"),
        "check_ended" => copy.check_ended(),
        "start" => drop(copy.start("F :: a")),
        "ended" => copy.ended(1, true),
        "finished" => copy.finished(0),
        "a check that passes" => check(|| Ok(())),
        "a check that fails" => check(|| Err("it fails".into())),
        #[cfg(unix)]
        "a report from a destructor" => report_from_a_destructor(copy),
        other => panic!("which report is {other}?"),
    }
    exit(7)
}

/// What is still to be done at the loss leaves a destructor behind, which the
/// end of the process runs and which reports again.
#[cfg(unix)]
fn report_from_a_destructor(copy: &'static Copy) {
    struct Reports(&'static Copy);
    impl Drop for Reports {
        fn drop(&mut self) {
            self.0.check_ended();
            refusal::say_line(REPORTED);
        }
    }
    thread_local!(static REPORTS: std::cell::OnceCell<Reports> = const { std::cell::OnceCell::new() });
    copy.tell_or(b"refused\n", || {
        REPORTS.with(|reports| {
            reports.get_or_init(|| Reports(copy));
        });
    });
}

#[cfg(unix)]
const REPORTED: &str = "the destructor reported and went on";

/// The thread that found the loss reports again from a destructor that its own
/// end runs: it is not held, and the process ends with 101 as before.
#[cfg(unix)]
#[test]
fn a_report_from_a_destructor_of_the_ending_thread_returns() {
    if let Ok(which) = std::env::var(LOSE) {
        lose(&which);
    }
    let out = again(
        "a_report_from_a_destructor_of_the_ending_thread_returns",
        "a report from a destructor",
    );
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "{said}");
    assert!(said.contains(REPORTED), "{said}");
}

/// A report that cannot be written ends the process with 101, after the line,
/// which is said once. Each report in a process of its own: this test again.
#[test]
fn a_report_that_cannot_be_written_ends_the_process() {
    if let Ok(which) = std::env::var(LOSE) {
        lose(&which);
    }
    for which in [
        "plan",
        "check_failed",
        "check_ended",
        "start",
        "ended",
        "finished",
        "a check that passes",
        "a check that fails",
    ] {
        let out = again("a_report_that_cannot_be_written_ends_the_process", which);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(101), "{which}: {said}");
        let line = "gherkin-cargo-test: error[copy-report-failed]: ";
        assert_eq!(said.matches(line).count(), 1, "{which}: {said}");
    }
}

/// This test binary again, running the one test `name` with `LOSE` set.
fn again(name: &str, which: &str) -> std::process::Output {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("supervise::tests::{name}"),
            "--nocapture",
        ])
        .env(LOSE, which)
        .output()
        .unwrap()
}

/// After a report that could not be written, no thread writes to the run's
/// file again: a later line could be read as a part of the one that was cut. A
/// socket of datagrams refuses a report longer than it can send and takes the
/// shorter one that follows, as no file does on demand.
#[cfg(unix)]
#[test]
fn nothing_is_written_after_a_report_that_was_lost() {
    use std::os::{fd::OwnedFd, unix::net::UnixDatagram};
    const HELD: &str = "the other thread wrote nothing and is held";
    if std::env::var_os(LOSE).is_some() {
        let (ours, reader) = UnixDatagram::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        let copy: &'static Copy = Box::leak(Box::new(Copy {
            file: File::from(OwnedFd::from(ours)),
            run_id: placing::new_run_id(),
            folder: String::new(),
            what: Default::default(),
            next: AtomicU64::new(1),
        }));
        // More than any datagram of this system holds by default.
        copy.tell_or(&vec![b'n'; 4 << 20], || {
            let (started, starts) = std::sync::mpsc::channel();
            let other = std::thread::spawn(move || {
                started.send(()).unwrap();
                copy.check_ended()
            });
            starts.recv().unwrap();
            std::thread::sleep(Duration::from_millis(300));
            assert!(!other.is_finished(), "it went on");
            let told = reader.recv(&mut [0; 200]).map_err(|e| e.kind());
            assert_eq!(told, Err(ErrorKind::WouldBlock));
            refusal::say_line(HELD);
        });
        exit(7)
    }
    let out = again("nothing_is_written_after_a_report_that_was_lost", "another");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "{said}");
    assert!(said.contains(HELD), "{said}");
}

/// A report that was only half written is not read as whole: a manifest of
/// fewer bytes than its lengths say, and a last line with no line feed.
#[test]
fn a_report_that_was_cut_is_not_said() {
    // Fewer bytes than the lengths say, to the end of the file.
    let cut = report("manifest 2 30\n/mrow\nrefused\n");
    assert_eq!((cut.written, cut.refused), (None, false));
    // Cut, and later lines where the lengths end in the middle of one.
    let cut = report("manifest 2 9\n/mrowrefused\nfinished 0\n");
    assert_eq!(
        (cut.written, cut.refused, cut.finished),
        (None, false, None)
    );
    // Whole but for the line feed that closes it.
    assert_eq!(report("manifest 2 3\n/mrow").written, None);
    let before = "plan 1\nstart 1 F :: a\n";
    for last in [
        "refused",
        "passed 1",
        "failed 1",
        "check-ended",
        "finished 0",
        "manifest 2 3",
        "second-run the line",
    ] {
        assert_eq!(report(&format!("{before}{last}")), report(before), "{last}");
    }
}

/// The copy can empty its run's file, as it opens it, on each system: what it
/// does after a report it lost. It writes after what the file held.
#[test]
fn the_copy_can_empty_the_run_file_it_opened() {
    let path = std::env::temp_dir().join(format!("gct-empty-{}", placing::new_run_id()));
    fs::write(&path, "head\n").unwrap();
    let mut file = open_the_run_file(&path).unwrap();
    file.read_to_end(&mut Vec::new()).unwrap();
    file.write_all(b"report\n").unwrap();
    let written = fs::read_to_string(&path).unwrap();
    let emptied = file.set_len(0).map(|()| fs::read(&path).unwrap());
    drop(file);
    let _ = fs::remove_file(&path);
    assert_eq!(written, "head\nreport\n");
    assert_eq!(emptied.unwrap(), b"");
}

/// The reason the system gives stands on the line, whatever its own lines.
#[test]
fn a_reason_of_two_lines_leaves_the_red_on_one_line() {
    for line in [report_failed("one\ntwo"), end_unknown("one\r\ntwo")] {
        assert!(line.contains("one\\ntwo. The run is red"), "{line}");
        assert_eq!(line.lines().count(), 1, "{line}");
    }
}

/// Only a fresh file of the same binary and arguments counts as a run that
/// waits; a leftover of a killed supervisor ages out.
#[test]
fn only_a_fresh_file_of_the_same_kind_is_a_waiting_run() {
    let dir = std::env::temp_dir().join(format!("gct-waiting-{}", placing::new_run_id()));
    fs::create_dir(&dir).unwrap();
    let make = |name: &str, kin: &str| {
        let path = dir.join(name);
        fs::write(&path, format!("{FILE_HEAD} id who {kin} folder\nplan 1\n")).unwrap();
        path
    };
    make("gherkin-cargo-test-b-1.run", "kin");
    make("gherkin-cargo-test-b-2.run", "other");
    make("gherkin-cargo-test-c-3.run", "kin");
    make("gherkin-cargo-test-b-4.txt", "kin");
    let old = make("gherkin-cargo-test-b-5.run", "kin");
    fs::create_dir(dir.join("gherkin-cargo-test-b-6.run")).unwrap();
    let past = SystemTime::now() - FRESH - Duration::from_secs(5);
    let file = OpenOptions::new().write(true).open(&old).unwrap();
    file.set_modified(past).unwrap();
    // A time ahead of the clock (it stepped back) is no fresher than a time
    // as far behind it.
    let ahead = make("gherkin-cargo-test-b-7.run", "kin");
    let future = SystemTime::now() + FRESH + Duration::from_secs(3600);
    let file = OpenOptions::new().write(true).open(&ahead).unwrap();
    file.set_modified(future).unwrap();
    let counted = waiting(&dir, "b", "kin").unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(counted, 1);
}

/// A placing that put the manifest in its place and could not remove the
/// pending file does not say that the manifest was not placed.
#[test]
fn a_pending_file_left_behind_is_not_a_manifest_left_unplaced() {
    let fault = Fault::PendingLeft("cannot remove features/m.ndjson.pending: denied".to_string());
    let (name, place, message) = fault_line(Path::new("."), "features/m.ndjson", &fault);
    assert_eq!(
        refusal::frame_text(name, &place, &message),
        "features/m.ndjson: error[manifest-placing-failed]: the manifest was placed, and its \
         pending file could not be removed: cannot remove features/m.ndjson.pending: denied. The \
         run is red. Remove that file, make sure this process can remove files in its folder, and \
         run again."
    );
}

/// A check trial of the runner's own reports its end however it ends, and
/// its failure when it fails or panics: the supervisor counts the ends
/// against the checks that were due. The trial that carries a refusal is one
/// of them. What the harness prints of a failure stays the check's own text.
#[test]
fn a_check_trial_reports_its_end_and_its_failure() {
    let dir = std::env::temp_dir().join(format!("gct-check-trial-{}", placing::new_run_id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("run");
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    let copy: &'static Copy = Box::leak(Box::new(Copy {
        file,
        run_id: placing::new_run_id(),
        folder: String::new(),
        what: Default::default(),
        next: AtomicU64::new(1),
    }));
    let watch = crate::Watch::new(Some(copy));
    let run = |trial: libtest_mimic::Trial| {
        let before = fs::read_to_string(&path).unwrap().len();
        // The harness's own lines go to a file, not into this test's output.
        let mut args = libtest_mimic::Arguments::from_iter(["check", "--test-threads", "1"]);
        args.logfile = Some(dir.join("log").display().to_string());
        let conclusion = libtest_mimic::run(&args, vec![trial]);
        let written = fs::read_to_string(&path).unwrap();
        let printed = fs::read_to_string(dir.join("log")).unwrap();
        let reported = (conclusion.num_failed, written[before..].to_string());
        (reported, printed)
    };
    let (passed, _) = run(watch.check("passes", || Ok(())).trial);
    let (failed, failure) = run(watch.check("fails", || Err("it fails".into())).trial);
    let (panicked, panic) = run(watch
        .check("panics", || panic!("a check's own panic"))
        .trial);
    let text = "a refusal of this test's own";
    let (refused, refusal) = run(watch.refused("refused".into(), text.into()).trial);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(passed, (0, "check-ended\n".to_string()));
    let red = |name: &str| (1, format!("failed-check {name}\ncheck-ended\n"));
    assert_eq!(failed, red("fails"));
    assert_eq!(panicked, red("panics"));
    assert_eq!(refused, red("refused"));
    assert!(failure.contains("it fails"), "{failure}");
    assert!(panic.contains("a check's own panic"), "{panic}");
    assert!(refusal.contains(text), "{refusal}");
}

/// The first line is for this process only when it names it and holds the
/// folder's word and the three of what is run; a line that lacks one (another
/// build's) is for none.
#[test]
fn the_first_line_holds_the_folder_of_the_first_process() {
    let exe = std::env::current_exe().unwrap();
    let me = identity(&exe);
    let read = |words: &str| read_head(format!("{FILE_HEAD} {words}\nplan 1\n").as_bytes());
    let what = ["f", "p", "n"].map(str::to_string);
    let want = Some(("id".to_string(), "folder".to_string(), what));
    assert_eq!(read(&format!("id {me} kin folder f p n")), want);
    assert_eq!(read(&format!("id {me} kin folder f p")), None);
    assert_eq!(read(&format!("id {me} kin")), None);
    assert_eq!(read("id other kin folder f p n"), None);
}

/// The run's file holds the folder as a digest: nothing of the machine in
/// clear, and one word whatever the folder's name holds.
#[test]
fn the_folder_is_held_as_one_word_that_does_not_show_it() {
    let word = folder_digest(Path::new("/a folder/with a space"));
    assert_eq!(word.len(), 64, "{word}");
    assert!(word.bytes().all(|b| b.is_ascii_hexdigit()), "{word}");
}

/// The writer of the first line uses that digest, and then holds what this
/// process is about to run.
#[test]
fn the_runs_file_ends_its_first_line_with_the_folders_digest() {
    let what = ["f", "p", "n"].map(str::to_string);
    let (_file, path, _) = make_the_file(&std::env::current_exe().unwrap(), &what).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let word = folder_digest(&working_folder().unwrap());
    assert!(text.ends_with(&format!(" {word} f p n\n")), "{text}");
}

/// One line, also where the manifest's place holds a line feed.
#[test]
fn the_notice_of_a_withheld_manifest_is_one_line() {
    assert_eq!(
        withheld_line("features/m\nx.ndjson"),
        "gherkin-cargo-test: the manifest features/m\\nx.ndjson was withheld: the run is red and \
         no row of it reads failed. A manifest already in that place is not this run's."
    );
}

/// The README's example of an early end and the release notes' row of
/// `early-exit` hold the words the judge prints. The row holds its forms and
/// its endings inside `<...>`, which the notes' step of `features-0-13` reads
/// as "anything".
#[test]
fn the_public_text_of_early_exit_holds_the_words_of_the_judge() {
    // The message of the judgement, as its clause and its ending.
    let parts = |lines: &str| {
        let line = judge(&report(lines), Ended::Code(0)).line.expect("a line");
        let message = line.strip_prefix(EARLY).expect("an early exit");
        let (clause, ending) = message.split_once(". The run is red. ").expect("an ending");
        (clause.to_string(), ending.to_string())
    };
    let read = |path: &str| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
    };

    let example = judge(
        &report("plan 1\nstart 1 Counter :: increment once\n"),
        Ended::Code(0),
    );
    let example = format!("gherkin-cargo-test: {}", example.line.expect("a line"));
    assert!(read("README.md").contains(&example), "{example}");

    // In the order of the row, under the names that stand for any.
    let forms = [
        "plan 1\nstart 1 <test name>\n",
        "plan 2\nstart 1 <test name>\nstart 2 <test name>\n",
        "plan 1\nstart 1 <test name>\nfailed 1\n",
        "plan 0\nfailed-check <check name>\n",
        "plan 1\n",
        "plan 0\nchecks 1\n",
    ]
    .map(parts);
    let clauses = forms
        .each_ref()
        .map(|(clause, _)| clause.as_str())
        .join(" / ");
    let (running, other) = (&forms[0].1, &forms[2].1);
    for (at, (_, ending)) in forms.iter().enumerate() {
        assert_eq!(ending, if at < 2 { running } else { other });
    }
    let row = format!(
        "| `early-exit` | the process ended early, with code 0, `<{clauses}>`. The run is red. \
         `<{running} (the two forms with a scenario running) / {other} (every other form)>` |"
    );
    assert!(read("docs/release-notes-0.13.0.md").contains(&row), "{row}");
}

/// The digests hold the words of the arguments, not only their number: two
/// processes of this binary with as many arguments and other words differ.
#[test]
fn other_words_of_as_many_arguments_give_other_digests() {
    const SAY: &str = "GCT_SAY_DIGESTS";
    let exe = std::env::current_exe().unwrap();
    if std::env::var_os(SAY).is_some() {
        // On one test thread the harness writes this test's name first, on the
        // same line: the mark holds words that no test name can hold.
        println!("\nthe digests: {} {} end", kindred(&exe), identity(&exe));
        return;
    }
    let digests = |word: &str| {
        let out = Command::new(&exe)
            .args([
                "--exact",
                "supervise::tests::other_words_of_as_many_arguments_give_other_digests",
                "--nocapture",
                "--skip",
                word,
            ])
            .env(SAY, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let tail = said
            .split_once("the digests: ")
            .expect("the child's line")
            .1;
        let line = tail.split_once(" end").expect("the child's line").0;
        let (kin, me) = line.split_once(' ').expect("two digests");
        (kin.to_string(), me.to_string())
    };
    let (one, two) = (digests("aaa"), digests("bbb"));
    assert_ne!(one.0, two.0, "kindred");
    assert_ne!(one.1, two.1, "identity");
    assert_eq!(digests("aaa"), one, "the same words, the same digests");
}
