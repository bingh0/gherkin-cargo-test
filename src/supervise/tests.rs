use super::*;

/// A report from the lines a copy writes.
fn report(lines: &str) -> Report {
    read_report(format!("{FILE_HEAD} id digest\n{lines}").as_bytes())
}

const EARLY: &str = "error[early-exit]: the process ended early, with code 0, ";
const EARLY_END: &str = ". The run is red. Remove the exit call, or let the step throw.";
const STOPPED: &str = "error[copy-stopped]: the supervised copy ";
const FIND: &str = " A step may have ended the process, or something outside stopped it, such as a job's time limit: find which in the output above.";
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
        // Code 0 after a failure, none running: the one that failed last.
        ("after a failure", "plan 3\nstart 1 F :: a\nstart 2 F :: b\nfailed 2\nfailed 1\n".into(), code(0), 101,
            format!("{EARLY}after the scenario \"F :: a\" had failed{EARLY_END}"), false),
        ("after a failure, all ended, manifest owed", owing_failed.clone(), code(0), 101,
            format!("{EARLY}after the scenario \"F :: a\" had failed{EARLY_END}"), false),
        ("the exit beat a red end", format!("{owing_failed}{written}finished 101\n"), code(0), 101,
            format!("{EARLY}after the scenario \"F :: a\" had failed{EARLY_END}"), false),
        // Every scenario ended and passed (D103, D134).
        ("clean, then code 0", two.into(), code(0), 0, String::new(), false),
        ("clean, then code 0, manifest owed", owing.clone(), code(0), 101, UNPLACED.into(), false),
        ("clean, then code 0, manifest pending", format!("{owing}{written}"), code(0), 101, UNPLACED.into(), false),
        // Not settled by the contract: not over, nothing running, none failed.
        ("some had not run", "plan 3\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, stopped_0.clone(), false),
        ("some had not run, manifest owed", "plan 3 features/m.ndjson\nstart 1 F :: a\npassed 1\n".into(), code(0), 101, stopped_0.clone(), false),
        ("before the plan", String::new(), code(0), 101, stopped_0.clone(), false),
        ("a refusal on record", format!("{two}refused\n"), code(0), 101, stopped_0.clone(), false),
        ("the exit beat a red end with no failed scenario", format!("{two}finished 101\n"), code(0), 101, stopped_0, false),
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
            failed_last: None,
            refused: false,
            failed_check: false,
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
    let failed = format!("{two}failed-check\n");
    let verdict = judge(&report(&failed), code(0));
    assert_eq!(
        (verdict.code, verdict.line.unwrap(), verdict.place),
        (
            101,
            format!("{STOPPED}ended with code 0 before it finished. The run is red.{FIND}"),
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

/// Two calls of the runner in one process (a `main` that caught the first
/// call's panic): their plans add up.
#[test]
fn the_plans_of_two_calls_add_up() {
    let read = report("plan 2\nplan 3\n");
    assert_eq!(read.to_run, Some(5));
}

/// A report that cannot be written is an error, never passed over.
#[test]
fn a_report_that_cannot_be_written_is_an_error() {
    let path = std::env::temp_dir().join(format!("gct-report-{}", placing::new_run_id()));
    fs::write(&path, "").unwrap();
    let copy = Copy {
        file: File::open(&path).unwrap(),
        run_id: placing::new_run_id(),
        folder: String::new(),
        next: AtomicU64::new(1),
    };
    let start = copy.start("F :: a");
    let _ = fs::remove_file(&path);
    for told in [start.map(drop), copy.ended(1, true), copy.finished(0)] {
        let why = told.unwrap_err();
        assert!(why.contains("cannot report to its supervisor"), "{why}");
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

/// The first line is for this process only when it names it and holds the
/// folder's word; a line without that word (another build's) is for none.
#[test]
fn the_first_line_holds_the_folder_of_the_first_process() {
    let exe = std::env::current_exe().unwrap();
    let me = identity(&exe);
    let read = |words: &str| read_head(format!("{FILE_HEAD} {words}\nplan 1\n").as_bytes());
    let want = Some(("id".to_string(), "folder".to_string()));
    assert_eq!(read(&format!("id {me} kin folder")), want);
    assert_eq!(read(&format!("id {me} kin")), None);
    assert_eq!(read("id other kin folder"), None);
}

/// The run's file holds the folder as a digest: nothing of the machine in
/// clear, and one word whatever the folder's name holds.
#[test]
fn the_folder_is_held_as_one_word_that_does_not_show_it() {
    let word = folder_digest(Path::new("/a folder/with a space"));
    assert_eq!(word.len(), 64, "{word}");
    assert!(word.bytes().all(|b| b.is_ascii_hexdigit()), "{word}");
}

/// The writer of the first line uses that digest.
#[test]
fn the_runs_file_ends_its_first_line_with_the_folders_digest() {
    let (_file, path, _) = make_the_file(&std::env::current_exe().unwrap()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let word = folder_digest(&working_folder().unwrap());
    assert!(text.ends_with(&format!(" {word}\n")), "{text}");
}
