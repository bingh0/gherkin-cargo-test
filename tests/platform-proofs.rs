// What no other target asks Windows and macOS (0.13.0). The release was built
// on Linux, and the hand-overs of its units listed what nothing had shown on
// the two other systems. Each case here is one item of those lists as a real
// run, so that CI, which runs on all three, either proves the sentence or shows
// it wrong. The table of the items, with the sentence each case stands for, is
// scope/0.13/handover/unit-W.md.
//
// Nothing here had run on the two systems when it was written. In the first
// round of CI every case ran there: five were red on Windows, as expected from
// reading the runner, and none on macOS. A red case in CI is information, not
// an accident: its message ends with what it stands for and how to tell which
// of three it is, the system, the runner or this test. No expectation here is a
// guess about the system made safe: each is the README's promise or the code's
// own claim.
//
// Each case makes a project in a folder of its own, runs this binary again
// there as the project's test target (the fixture below, or the child mode of
// tests/supervised/project.rs), and reads the exit status, the output and the
// files. tests/evidence/evidence.rs shows every run of a case that fails.
//
// harness = false: main() prints one line per case and exits nonzero if an
// expectation does not hold. A name given as argument runs that case alone.
// On a system a case is not for, it is not asked, and the last line says how
// many were not. The few that no other target asks are for every system.

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::fmt::Debug;
use std::fs;
use std::io::Write;
use std::panic::catch_unwind;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::{exit, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use gherkin_cargo_test::{Features, StepRegistry};

#[path = "evidence/evidence.rs"]
mod evidence;
#[path = "supervised/project.rs"]
mod project;

use evidence::{Child, Command};
use project::*;

// --- The fixture: a project's test target whose paths the case gives ------------

/// This binary is the fixture when the variable is set; its value is the mode.
const FIXTURE_VAR: &str = "GCT_PLATFORM_PROOF";
/// The feature folder, written as the case gives it (default: `features`).
const FOLDER_VAR: &str = "GCT_PROOF_FOLDER";
/// The manifest's path, written as the case gives it (default: no manifest).
const MANIFEST_VAR: &str = "GCT_PROOF_MANIFEST";
/// A folder `main` moves to before `run()`; in the mode `resolved` it moves to
/// the resolved form of it.
const MAIN_MOVES_VAR: &str = "GCT_PROOF_MAIN_MOVES";
/// The folder the step `it does "move"` moves to.
const STEP_MOVES_VAR: &str = "GCT_PROOF_STEP_MOVES";

/// One name in two letter cases: one variable on Windows, except where a
/// program made the block of variables by hand.
const TWICE: [&str; 2] = ["GCT_LETTER_CASE", "Gct_Letter_Case"];

#[derive(Default)]
struct World;

fn fixture_steps(reg: &mut StepRegistry<World>) {
    reg.define(r#"^it does "([^"]*)"$"#, |_, args, _| {
        match args[0].as_str() {
            "move" => {
                let to = std::env::var_os(STEP_MOVES_VAR).expect("where the step moves to");
                std::env::set_current_dir(to).expect("change the working folder");
            }
            // A file that takes the pending name beside a linked manifest's
            // target while the run goes on.
            "foreign beside the target" => {
                fs::write("out/m.ndjson.pending", "my own notes").expect("write the foreign file");
            }
            action => act(action),
        }
    });
}

/// A refusal at a definition, raised while another panic unwinds: the process
/// aborts (README, "Refusals": "or during another panic").
fn a_refusal_during_a_panic(_: &mut StepRegistry<World>) {
    struct RaisedInTheUnwind;
    impl Drop for RaisedInTheUnwind {
        fn drop(&mut self) {
            let mut reg: StepRegistry<()> = StepRegistry::new();
            reg.define("half a sentence", |_, _, _| {});
        }
    }
    let _raised = RaisedInTheUnwind;
    panic!("a definer's own");
}

fn fixture_main() {
    let Ok(mode) = std::env::var(FIXTURE_VAR) else {
        return;
    };
    // Not a run: the variables this process has under one name in any letter case.
    if mode == "names" {
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().eq_ignore_ascii_case(TWICE[0]) {
                println!("variable {}", name.to_string_lossy());
            }
        }
        exit(0);
    }
    if let Some(to) = std::env::var_os(MAIN_MOVES_VAR) {
        let mut to = PathBuf::from(to);
        if mode == "resolved" {
            to = fs::canonicalize(to).expect("resolve the folder `main` moves to");
        }
        std::env::set_current_dir(to).expect("change the working folder before the run");
    }
    // Not a run: the working folder this process has, as the system names it.
    if mode == "folder" {
        let folder = std::env::current_dir().expect("the working folder");
        println!("folder {}", folder.display());
        exit(0);
    }
    let folder =
        std::env::var_os(FOLDER_VAR).map_or_else(|| PathBuf::from("features"), PathBuf::from);
    let mut features = Features::new(folder);
    features = if mode == "abort" {
        features.feature("counter", a_refusal_during_a_panic)
    } else {
        features.feature("counter", fixture_steps)
    };
    if let Some(manifest) = std::env::var_os(MANIFEST_VAR) {
        features = features.manifest(PathBuf::from(manifest));
    }
    features.run()
}

/// What a case gives the fixture, each as the project's own code would write it.
#[derive(Clone, Default)]
struct Given {
    /// The folder the run starts in (default: the project's, as the case made it).
    cwd: Option<PathBuf>,
    folder: Option<OsString>,
    manifest: Option<OsString>,
    main_moves: Option<PathBuf>,
    step_moves: Option<PathBuf>,
}

impl Given {
    fn paths(folder: impl AsRef<OsStr>, manifest: impl AsRef<OsStr>) -> Given {
        Given {
            folder: Some(folder.as_ref().to_os_string()),
            manifest: Some(manifest.as_ref().to_os_string()),
            ..Given::default()
        }
    }

    fn manifest(manifest: impl AsRef<OsStr>) -> Given {
        Given {
            manifest: Some(manifest.as_ref().to_os_string()),
            ..Given::default()
        }
    }

    fn started_in(mut self, cwd: &Path) -> Given {
        self.cwd = Some(cwd.to_path_buf());
        self
    }

    fn moved_by_main(mut self, to: impl Into<PathBuf>) -> Given {
        self.main_moves = Some(to.into());
        self
    }

    fn command(&self, p: &Project, mode: &str, args: &[&str]) -> Command {
        let mut cmd = p.command("", args);
        cmd.env_remove(CHILD_VAR).env(FIXTURE_VAR, mode);
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }
        let paths = [
            (FOLDER_VAR, self.folder.clone()),
            (MANIFEST_VAR, self.manifest.clone()),
            (MAIN_MOVES_VAR, self.main_moves.clone().map(OsString::from)),
            (STEP_MOVES_VAR, self.step_moves.clone().map(OsString::from)),
        ];
        for (name, value) in paths {
            if let Some(value) = value {
                cmd.env(name, value);
            }
        }
        cmd
    }

    fn run(&self, p: &Project, args: &[&str]) -> Ran {
        Ran::of(
            self.command(p, "plain", args)
                .output()
                .expect("start a run"),
        )
    }
}

// --- What a red case means --------------------------------------------------------

/// Printed with every expectation of a case that does not hold, so that one
/// read of the failure says which of three it is.
struct Why {
    /// The sentence of the README, or the comment of the code, the case
    /// stands for, and the item of the hand-overs it answers.
    stands_for: &'static str,
    /// How it looks when the system does something the code did not expect.
    system: &'static str,
    /// How it looks when the runner is at fault.
    runner: &'static str,
    /// How it looks when this test is wrong.
    test: &'static str,
}

impl Why {
    #[track_caller]
    fn broken(&self, seen: &str) -> ! {
        panic!(
            "{seen}\n  STANDS FOR: {}\n  WHICH OF THREE (the runs are in the evidence below):\n    the system: {}\n    the runner: {}\n    the test:   {}",
            self.stands_for, self.system, self.runner, self.test
        );
    }

    #[track_caller]
    fn holds(&self, held: bool, seen: impl FnOnce() -> String) {
        if !held {
            self.broken(&seen());
        }
    }

    #[track_caller]
    fn same<T: PartialEq + Debug>(&self, what: &str, seen: T, expected: T) {
        self.holds(seen == expected, || {
            format!("{what}\n    seen:     {seen:?}\n    expected: {expected:?}")
        });
    }

    /// A run's exit status, and the lines the runner said by itself.
    #[track_caller]
    fn ran(&self, ran: &Ran, code: i32, said: &[&str]) {
        self.same(
            "the exit status of the run, and the lines the runner said by itself",
            (ran.code, ran.said()),
            (Some(code), said.to_vec()),
        );
    }
}

thread_local! {
    /// Why the case that runs now could not be staged on this machine.
    static NOT_STAGED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The machine lacks what the case needs (a second drive, leave to make a
/// link, a volume that ignores case): the case is counted apart and named in
/// the output, never passed in silence.
fn not_staged(why: impl Into<String>) {
    NOT_STAGED.with(|n| *n.borrow_mut() = Some(why.into()));
}

// --- Helpers ----------------------------------------------------------------------

const THREE: [Sc; 3] = [("one", "nothing"), ("two", "nothing"), ("three", "nothing")];

/// The manifest of a run in which the three scenarios passed.
fn all_passed() -> String {
    rows(&[("one", "passed"), ("three", "passed"), ("two", "passed")])
}

/// A project in the folder `root`, as `Project::new` makes one in the
/// temporary folder.
fn project_at(root: &Path, scenarios: &[Sc]) -> Project {
    let _ = fs::remove_dir_all(root);
    let dir = root.join("project");
    fs::create_dir_all(dir.join("features")).expect("make the project");
    fs::create_dir_all(root.join("tmp")).expect("make the temporary folder");
    evidence::folder(root);
    let project = Project { dir };
    project.write("Cargo.toml", "");
    project.write(
        "features/counter.feature",
        &feature_text("The counter", scenarios),
    );
    project
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The files a run's own lines name, as they spell them, and the exit status.
fn files_named(ran: &Ran) -> Vec<String> {
    let said = ran.said();
    let mut named: Vec<String> = said
        .iter()
        .flat_map(|line| line.split_whitespace())
        .filter(|word| word.contains(".feature") || word.contains(".ndjson"))
        .map(|word| word.trim_end_matches([':', '.', ',']).to_string())
        .collect();
    if named.is_empty() {
        named = said.iter().map(|line| (*line).to_string()).collect();
    }
    named.push(format!("exit status {:?}", ran.code));
    named
}

/// The places the runner names, from the folder the run reaches `run()` in: for
/// a feature file it refuses, for a file under the pending name that is not its
/// own, and for two feature files of one name, of which the line names both.
/// Each is a `--list` run, whose own lines are the refusals alone. The project
/// is left as it was.
fn places_named(p: &Project, given: &Given) -> Vec<Vec<String>> {
    let without_a_manifest = Given {
        manifest: None,
        ..given.clone()
    };
    let feature = p.read("features/counter.feature");
    // U+200B in the feature's name: `invisible-character`, at line 1.
    p.write(
        "features/counter.feature",
        &feature.replacen("Feature: The counter", "Feature: The counter\u{200B}", 1),
    );
    let refused = files_named(&without_a_manifest.run(p, &["--list"]));
    p.write("features/counter.feature", &feature);
    p.write(PENDING, "my own notes");
    let foreign = files_named(&given.run(p, &["--list"]));
    fs::remove_file(p.dir.join(PENDING)).expect("remove the foreign file");
    // Two files of one feature name: `duplicate-feature-name`.
    p.write("features/second.feature", &feature);
    let double = files_named(&without_a_manifest.run(p, &["--list"]));
    fs::remove_file(p.dir.join("features").join("second.feature"))
        .expect("remove the second feature file");
    vec![refused, foreign, double]
}

/// What `places_named` gives when every place is relative to the working
/// folder, with `/`.
fn short_places() -> Vec<Vec<String>> {
    [
        &["features/counter.feature:1"][..],
        &["features/run-manifest.ndjson.pending"],
        &["features/counter.feature:1", "features/second.feature:1"],
    ]
    .iter()
    .map(|named| {
        let mut named: Vec<String> = named.iter().map(|n| (*n).to_string()).collect();
        named.push("exit status Some(101)".to_string());
        named
    })
    .collect()
}

const PLACES: &str =
    "the places of a refused feature file, of a foreign pending file and of two feature files of one name";

/// A full run given so: green, its manifest in the project, its rows named from
/// the manifest's folder, and nothing left behind.
#[track_caller]
fn a_full_run(why: &Why, p: &Project, given: &Given) {
    p.write(MANIFEST, OLDER);
    why.ran(&given.run(p, &[]), 0, &[]);
    why.same(
        "the manifest in the project's features folder",
        p.read(MANIFEST),
        all_passed(),
    );
    why.same(
        "the files of the features folder, and of the temporary folder, after the run",
        (names_in(&p.dir.join("features")), p.left_in_tmp()),
        (
            vec![
                "counter.feature".to_string(),
                "run-manifest.ndjson".to_string(),
            ],
            Vec::new(),
        ),
    );
}

/// Prints the name the system gives a run for its working folder. Where that is
/// not the name the case went by, the system knows the folder by one name only,
/// and the case has asked less than its own name says, green all the same.
fn say_where_it_runs(p: &Project, given: &Given) {
    let ran = Ran::of(
        given
            .command(p, "folder", &[])
            .output()
            .expect("ask a run for its working folder"),
    );
    let went = [&given.cwd, &given.main_moves]
        .into_iter()
        .flatten()
        .next_back()
        .unwrap_or(&p.dir);
    println!(
        "platform-proofs: SEEN: a run that goes by {} has the working folder {}",
        went.display(),
        ran.stdout
            .trim_end()
            .strip_prefix("folder ")
            .unwrap_or(&ran.stderr)
    );
}

/// The project's folder by one of its names, and by one of its names the
/// folder a run starts in. Three ways to give a run its paths, each a case of
/// its own, so that a red one hides no other.
///
/// Relative paths: the run starts in the project by the name `cwd`.
#[track_caller]
fn by_relative_paths(why: &Why, p: &Project, cwd: &Path) {
    let given = Given::paths("features", MANIFEST).started_in(cwd);
    say_where_it_runs(p, &given);
    a_full_run(why, p, &given);
    why.same(PLACES, places_named(p, &given), short_places());
}

/// Absolute paths by the name `named`; the run starts in the project by the
/// name `cwd`.
#[track_caller]
fn by_absolute_paths(why: &Why, p: &Project, cwd: &Path, named: &Path) {
    let folder = named.join("features");
    let given = Given::paths(&folder, folder.join("run-manifest.ndjson")).started_in(cwd);
    say_where_it_runs(p, &given);
    a_full_run(why, p, &given);
    why.same(PLACES, places_named(p, &given), short_places());
}

/// Relative paths, and a `main` that moves into the project by the name
/// `named`, an absolute path that does not depend on the working folder; the
/// run starts in the folder above the project by the name `above`.
#[track_caller]
fn by_a_main_that_moves(why: &Why, p: &Project, above: &Path, named: &Path) {
    let given = Given::paths("features", MANIFEST)
        .started_in(above)
        .moved_by_main(named);
    say_where_it_runs(p, &given);
    a_full_run(why, p, &given);
    why.same(
        "the files of the folder the run was started in",
        names_in(above),
        vec!["project".to_string(), "tmp".to_string()],
    );
    why.same(PLACES, places_named(p, &given), short_places());
}

/// The folder above the project, which holds its temporary folder too.
fn above(p: &Project) -> PathBuf {
    p.dir.parent().expect("the folder above").to_path_buf()
}

/// `C:` of a path that begins with a drive's letter.
fn drive_of(path: &Path) -> Option<OsString> {
    match path.components().next()? {
        Component::Prefix(prefix) if matches!(prefix.kind(), Prefix::Disk(_)) => {
            Some(prefix.as_os_str().to_os_string())
        }
        _ => None,
    }
}

/// `C:name`: a path relative to the working folder of a drive.
fn on_drive(drive: &OsStr, name: &str) -> OsString {
    let mut path = drive.to_os_string();
    path.push(name);
    path
}

/// The resolved form of a folder without the verbatim prefix: `\\?\C:\a` is
/// `C:\a`, with long names where the folder was given by short ones.
fn long_plain_form(dir: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(dir).ok()?;
    let Some(Component::Prefix(prefix)) = real.components().next() else {
        return None;
    };
    let Prefix::VerbatimDisk(letter) = prefix.kind() else {
        return None;
    };
    let mut plain = PathBuf::from(format!("{}:\\", char::from(letter)));
    // Without the prefix and the root.
    plain.extend(real.components().skip(2));
    Some(plain)
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A name the runner's transient files have: the pending name, a dot, a run id.
fn leftover(p: &Project, number: u8) -> PathBuf {
    p.dir
        .join(format!("{PENDING}.11111111-2222-4333-8444-{number:012}"))
}

/// Date a file's last change this many seconds from now; a negative number
/// dates it back. The date is given back.
fn dated(path: &Path, secs_from_now: i64) -> SystemTime {
    let span = Duration::from_secs(secs_from_now.unsigned_abs());
    let now = SystemTime::now();
    let at = if secs_from_now < 0 {
        now - span
    } else {
        now + span
    };
    let file = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open to date");
    file.set_modified(at).expect("date the file");
    at
}

/// A file's modified time, read by its name as `clear_leftovers` of
/// src/placing.rs reads it.
fn modified(path: &Path) -> SystemTime {
    fs::symlink_metadata(path)
        .and_then(|meta| meta.modified())
        .expect("the modified time")
}

/// The distance of a file's modified time from the clock, either way.
fn age(path: &Path) -> Duration {
    let at = modified(path);
    at.elapsed().unwrap_or_else(|ahead| ahead.duration())
}

/// Windows' share modes: what a program that has a file open leaves to others.
const NO_SHARING: u32 = 0;
const SHARE_READ: u32 = 1;
const SHARE_READ_AND_WRITE: u32 = 3;

/// Open a file for reading as another program does, with this sharing.
#[cfg(windows)]
fn open_sharing(path: &Path, mode: u32) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(mode)
        .open(path)
}

#[cfg(not(windows))]
fn open_sharing(_: &Path, _: u32) -> std::io::Result<fs::File> {
    unreachable!("a share mode is Windows': the case is asked there only")
}

/// A file name with a lone surrogate: valid on Windows, and not Unicode.
#[cfg(windows)]
fn name_that_is_not_unicode() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    let mut wide: Vec<u16> = "m".encode_utf16().collect();
    wide.push(0xD800);
    wide.extend(".ndjson".encode_utf16());
    OsString::from_wide(&wide)
}

#[cfg(not(windows))]
fn name_that_is_not_unicode() -> OsString {
    unreachable!("the case is asked on Windows only")
}

#[cfg(unix)]
fn link_to_file(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn link_to_file(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, link)
}

#[cfg(unix)]
fn link_to_folder(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn link_to_folder(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

/// A full run of the project with its manifest, by the child mode of
/// tests/supervised/project.rs.
fn spawned(p: &Project) -> Child {
    p.command("manifest", &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start a run")
}

/// How long the README says that a run waits for a file in use: "for about 2
/// seconds".
const THE_WAIT: Duration = Duration::from_secs(2);

/// A run that was seen waiting to move its manifest in.
struct Waiting {
    run: Child,
    /// The last look that saw it not waiting yet: its wait began after this.
    not_yet: Instant,
}

/// Start a run and wait until its supervising process is moving the manifest
/// in and is being refused: the pending file is there (the copy wrote it and
/// has ended) and the run's transient file is there again (the supervisor
/// wrote the manifest's bytes under it, and its rename waits for the file in
/// use).
#[track_caller]
fn until_the_placing_waits(p: &Project, why: &Why) -> Waiting {
    match the_placing_waits(p) {
        Ok(waiting) => waiting,
        Err(seen) => why.broken(&seen),
    }
}

/// The run while its placing waits, or what it was seen to do instead. A run
/// that has ended is read here: its line has the system's own answer, which no
/// other run may show again. The longest time between two looks says whether
/// this test can have missed a wait: a longer wait is always seen.
fn the_placing_waits(p: &Project) -> Result<Waiting, String> {
    let folder = p.dir.join("features");
    let began = Instant::now();
    let mut run = spawned(p);
    let (mut not_yet, mut longest) = (began, Duration::ZERO);
    loop {
        let look = Instant::now();
        let names = names_in(&folder);
        let pending = names.iter().any(|n| n == "run-manifest.ndjson.pending");
        let transient = names
            .iter()
            .any(|n| n.starts_with("run-manifest.ndjson.pending."));
        if pending && transient {
            return Ok(Waiting { run, not_yet });
        }
        let has_ended = run.try_wait().expect("ask for the run").is_some();
        let after = began.elapsed();
        longest = longest.max(not_yet.elapsed());
        not_yet = look;
        if has_ended {
            let ran = ended(run);
            return Err(format!(
                "the run was never seen waiting to move its manifest in (the longest time between two looks: {longest:?}): it ended after {after:?} with exit status {:?}, said {:?}, and the folder holds {:?}",
                ran.code,
                ran.said(),
                names_in(&folder)
            ));
        }
        if after >= Duration::from_secs(60) {
            return Err(format!(
                "the run was never seen waiting to move its manifest in, and it has not ended after {after:?}, so its output is not shown; the folder holds {names:?}"
            ));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn ended(run: Child) -> Ran {
    Ran::of(run.wait_with_output().expect("wait for the run"))
}

/// A run that gave up on a manifest which this test still held says nothing
/// about the runner where the test, on a machine that stood still, held it for
/// as long as a run waits. `held_for` is counted from the last look that saw
/// the run not waiting yet.
#[track_caller]
fn let_go_in_time(why: &Why, ran: &Ran, held_for: Duration) {
    let gave_up = ran
        .said()
        .iter()
        .any(|line| line.starts_with(PLACING_FAILED));
    why.holds(!gave_up || held_for < THE_WAIT, || {
        format!(
            "THE TEST held the manifest for {held_for:?} of the run's wait, as long as a run waits, and the run gave up: exit status {:?}, said {:?}",
            ran.code,
            ran.said()
        )
    });
}

const PLACING_FAILED: &str = "features/run-manifest.ndjson: error[manifest-placing-failed]: the manifest could not be placed when the process ended: cannot move the finished file to ";
const PLACING_FAILED_END: &str = ". The run is red. Make the manifest's path one this process can write, a file in a folder that exists, and run again.";
const PENDING_LEFT: &str = "features/run-manifest.ndjson: error[manifest-placing-failed]: the manifest was placed, and its pending file could not be removed: cannot remove ";
const PENDING_LEFT_END: &str = ". The run is red. Remove that file, make sure this process can remove files in its folder, and run again.";

// --- Windows: a path relative to a drive (`C:name`) ---------------------------------

const DRIVE_RELATIVE: Why = Why {
    stands_for: "README, \"Not run\": CI on Windows \"includes a feature folder and a manifest given in the verbatim form (`\\\\?\\C:\\...`), relative to a drive (`C:folder`)\", and \"Known limits\", the manifest: \"A relative manifest path and a relative feature folder are resolved once, when `run()` builds its trials\". Items: W1 and question 7 of handover/unit-R.md, W1 of unit-A.md, 3.1 of unit-B.md, 2.1 of unit-D.md.",
    system: "the run is red with an error of the file system that names `C:features`: Windows did not read a path with a drive and no root from the working folder of that drive.",
    runner: "a place that climbs (`../../features/...`), rows that are not `counter.feature`, or a manifest that is not in the project's `features` folder: `lexical_absolute` and `absolute_beside` (src/lib.rs) leave `C:name` as it is, because joining it to the working folder replaces the working folder. `off_the_drive` makes such a path absolute before they see it (red in CI without it, green with it): it was not reached, or changed.",
    test: "the evidence shows a folder variable that is not `<drive>:features`, or a working folder on another drive than the one named.",
};

/// The project, and its feature folder and manifest written relative to the
/// project's drive. None, said, where the temporary folder has no drive letter.
fn drive_relative() -> Option<(Project, Given)> {
    let p = Project::new(&THREE);
    let Some(drive) = drive_of(&p.dir) else {
        not_staged(format!(
            "the temporary folder {} begins with no drive letter",
            p.dir.display()
        ));
        return None;
    };
    let given = Given::paths(
        on_drive(&drive, "features"),
        on_drive(&drive, "features\\run-manifest.ndjson"),
    );
    Some((p, given))
}

fn relative_to_a_drive_a_run_places_its_manifest() {
    let Some((p, given)) = drive_relative() else {
        return;
    };
    a_full_run(&DRIVE_RELATIVE, &p, &given);
}

fn relative_to_a_drive_places_are_short() {
    let Some((p, given)) = drive_relative() else {
        return;
    };
    DRIVE_RELATIVE.same(PLACES, places_named(&p, &given), short_places());
}

fn relative_to_a_drive_paths_are_resolved_once() {
    let Some((p, mut given)) = drive_relative() else {
        return;
    };
    p.write(
        "features/counter.feature",
        &feature_text(
            "The counter",
            &[("one", "move"), ("two", "nothing"), ("three", "nothing")],
        ),
    );
    p.write(MANIFEST, OLDER);
    let elsewhere = p.dir.join("elsewhere");
    fs::create_dir(&elsewhere).expect("make the other folder");
    given.step_moves = Some(elsewhere.clone());
    DRIVE_RELATIVE.ran(&given.run(&p, &IN_ORDER), 0, &[]);
    DRIVE_RELATIVE.same(
        "the manifest in the place asked for, after a step changed the working folder",
        p.read(MANIFEST),
        all_passed(),
    );
    DRIVE_RELATIVE.same(
        "the files in the folder the step moved to",
        names_in(&elsewhere),
        Vec::<String>::new(),
    );
}

// --- Windows: a path in the verbatim form (`\\?\C:\...`) ------------------------------

const VERBATIM: Why = Why {
    stands_for: "README, \"Not run\": CI on Windows \"includes a feature folder and a manifest given in the verbatim form (`\\\\?\\C:\\...`), relative to a drive (`C:folder`)\"; the comment of `absolute_beside` (src/lib.rs): a path given absolute that leads into the working folder by another name \"is written as `cwd` is\". Items: W2 of handover/unit-R.md, W1 of unit-A.md, 3.1 of unit-B.md, 2.2 of unit-D.md, 6.1 of unit-G.md, 1.3 of unit-EF.md, item 4 of ci-round-1.md.",
    system: "the run is red with an error of the file system (code 123) and the path in the line is a relative one, or a verbatim one with no `/` and no `..` in it: Windows did not take a well-formed path. Or the output shows the fixture's `change the working folder before the run`: Windows takes no verbatim path for a working folder.",
    runner: "code 123 and a path in the line that holds a `/` or a `..` below `\\\\?\\` (the probe's rows `path.resolved-slash` and `path.resolved-dots`): std's `Path::join` takes both out, so the runner made that path another way. Or a place or a row that begins `//?/` or holds the whole path: `absolute_beside` did not find the working folder in the verbatim path, so `relative_to` fell back to the path as given.",
    test: "the evidence shows a folder variable that is not the resolved form of the project's `features` folder.",
};

/// The project's folder in the resolved form, which on Windows is the verbatim
/// one. None, said, where it is not.
fn verbatim(p: &Project) -> Option<PathBuf> {
    let real = fs::canonicalize(&p.dir).expect("resolve the project's folder");
    if matches!(real.components().next(), Some(Component::Prefix(prefix)) if prefix.kind().is_verbatim())
    {
        return Some(real);
    }
    not_staged(format!(
        "the resolved folder {} is not in the verbatim form",
        real.display()
    ));
    None
}

fn in_the_verbatim_form_the_paths_are_taken_and_places_are_short() {
    let p = Project::new(&THREE);
    if let Some(real) = verbatim(&p) {
        by_absolute_paths(&VERBATIM, &p, &p.dir, &real);
    }
}

/// `set_current_dir(canonicalize(...))` in `main`: the usual way to a folder
/// that does not depend on the working folder, and on Windows a verbatim one.
fn in_the_verbatim_form_a_main_moves_into_the_project() {
    let p = Project::new(&THREE);
    if let Some(real) = verbatim(&p) {
        by_a_main_that_moves(&VERBATIM, &p, &above(&p), &real);
    }
}

fn in_the_verbatim_form_the_temporary_folder_is_taken() {
    let p = Project::new(&THREE);
    let temp = fs::canonicalize(p.tmp()).expect("resolve the temporary folder");
    let mut cmd = Given::manifest(MANIFEST).command(&p, "plain", &[]);
    for name in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(name, &temp);
    }
    let ran = Ran::of(cmd.output().expect("start a run"));
    VERBATIM.ran(&ran, 0, &[]);
    VERBATIM.same("the manifest", p.read(MANIFEST), all_passed());
    VERBATIM.same(
        "what the run left in its temporary folder",
        p.left_in_tmp(),
        Vec::<String>::new(),
    );
}

// --- Windows: a `main` that moves relative to a drive ------------------------------------

const MOVES_TWICE: Why = Why {
    stands_for: "README, \"A supervised run\": \"A relative path, and a path joined to `current_dir()`, are followed a second time from the folder the first change led to. When the two processes reach `run()` in different folders ..., the run is refused (`error[copy-start-failed]`): no scenario runs and no manifest is written.\" Item: \"What CI must show\" of handover/unit-R2.md (\"a drive-relative `C:folder`\", \"how a verbatim path shows in the line\").",
    system: "the output shows the fixture's own `change the working folder before the run`: Windows did not take the path for a working folder, or did not read it from the working folder of its drive.",
    runner: "a green run, a scenario's name in the output, or a manifest written: the two folders were not told apart (`in_the_first_folder`, src/supervise.rs). Or the line names another folder than `sub/sub`, or one that cannot be opened by the name shown.",
    test: "the words of the cause of `copy-start-failed` were changed (they were not yet approved when this was written): tests/supervised-copy.rs, `moved_again`, has them too.",
};

/// A `main` that moves by `to`, which depends on the working folder, in a
/// project whose `sub` and `sub/sub` hold the same feature file: the copy moves
/// a second time. Prints how the line spells the folder.
fn refused_in_its_second_folder(p: &Project, mode: &str, to: impl Into<PathBuf>) {
    let text = p.read("features/counter.feature");
    let folders = ["features", "sub/features", "sub/sub/features"];
    for folder in folders {
        fs::create_dir_all(p.dir.join(folder)).expect("make a folder further down");
        p.write(&format!("{folder}/counter.feature"), &text);
        p.write(&format!("{folder}/run-manifest.ndjson"), OLDER);
    }
    let given = Given::paths("features", MANIFEST).moved_by_main(to);
    let ran = Ran::of(given.command(p, mode, &[]).output().expect("start a run"));
    let said = ran.said();
    let named = said
        .first()
        .and_then(|line| line.split_once(" in the working folder "))
        .and_then(|(_, rest)| rest.split_once(", not the folder "))
        .map(|(folder, _)| folder);
    MOVES_TWICE.holds(
        ran.code == Some(101)
            && ran.stdout.is_empty()
            && said.len() == 1
            && said[0].starts_with("error[copy-start-failed]: ")
            && named.is_some(),
        || {
            format!(
                "the run is not refused with the one line of `copy-start-failed` for its working folder: exit status {:?}, said {said:?}, standard output:\n{}",
                ran.code, ran.stdout
            )
        },
    );
    let named = named.unwrap_or_default();
    MOVES_TWICE.same(
        "the folder the line names, resolved",
        fs::canonicalize(named).map_err(|e| format!("{named}: {e}")),
        fs::canonicalize(p.dir.join("sub").join("sub")).map_err(|e| e.to_string()),
    );
    MOVES_TWICE.same(
        "the manifests in the three folders, and what is in their folders",
        folders.map(|f| {
            (
                p.read(&format!("{f}/run-manifest.ndjson")),
                names_in(&p.dir.join(f)),
            )
        }),
        folders.map(|_| {
            (
                OLDER.to_string(),
                vec![
                    "counter.feature".to_string(),
                    "run-manifest.ndjson".to_string(),
                ],
            )
        }),
    );
    println!("platform-proofs: SEEN: the line of `copy-start-failed` spells the folder {named}");
}

fn a_main_that_moves_relative_to_a_drive_is_refused() {
    let p = Project::new(&THREE);
    match drive_of(&p.dir) {
        Some(drive) => refused_in_its_second_folder(&p, "plain", on_drive(&drive, "sub")),
        None => not_staged(format!(
            "the temporary folder {} begins with no drive letter",
            p.dir.display()
        )),
    }
}

/// `set_current_dir(canonicalize("sub"))`: absolute, and taken from the working
/// folder all the same.
fn a_main_that_moves_to_a_resolved_relative_path_is_refused() {
    let p = Project::new(&THREE);
    refused_in_its_second_folder(&p, "resolved", "sub");
}

// --- Windows: a folder by another of its names (a short 8.3 name) ----------------------

const SHORT_NAME: Why = Why {
    stands_for: "The comment of `absolute_beside` (src/lib.rs): a path given absolute can lead into the working folder by \"a Windows short name (`RUNNER~1`)\"; \"such a path is written as `cwd` is\". Items: item 4 of handover/ci-round-1.md, 6.1 of unit-G.md.",
    system: "the run is red before any scenario: the system did not open the folder by one of its two names.",
    runner: "a place that climbs to the drive's root and down again, or holds a whole path: `absolute_beside` did not find, by resolving, the folder of the working folder that the given path passes through.",
    test: "the evidence shows that the working folder and the folder variable are spelled alike: then nothing was asked.",
};

/// A project, and its folder with every name long. None, said, where the
/// temporary folder has one name only.
fn with_a_short_name() -> Option<(Project, PathBuf)> {
    let p = Project::new(&THREE);
    match long_plain_form(&p.dir) {
        Some(long) if long != p.dir => Some((p, long)),
        other => {
            not_staged(format!(
                "the temporary folder has one name here: given {}, resolved {other:?}",
                p.dir.display()
            ));
            None
        }
    }
}

fn through_a_short_name_from_the_long_one() {
    if let Some((p, long)) = with_a_short_name() {
        by_absolute_paths(&SHORT_NAME, &p, &long, &p.dir);
    }
}

fn through_a_long_name_from_the_short_one() {
    if let Some((p, long)) = with_a_short_name() {
        by_absolute_paths(&SHORT_NAME, &p, &p.dir, &long);
    }
}

// --- Windows: a feature folder on another drive ---------------------------------------

const OTHER_DRIVE: Why = Why {
    stands_for: "The comments of `relative_to` and `place_text_of` (src/lib.rs): \"Roots that cannot reach each other (Windows drives) fall back to the target as resolved\", \"with `/`\". Items: the place of a file on another drive (handover/unit-W.md), 154 of unit-B.md (\"another Windows drive\"), F3 of unit-D.md.",
    system: "the run is red before any scenario with an error of the file system: the folder on the other drive could not be read from a process whose working folder is on the first.",
    runner: "a place or a row with `\\`, or one that begins with `..`: the fall-back for two roots is not reached, or its text keeps the system's separator.",
    test: "the evidence shows a feature folder on the same drive as the working folder.",
};

const OTHER_DRIVE_RELATIVE: Why = Why {
    stands_for: "README, \"Not run\": CI on Windows \"includes a feature folder and a manifest given in the verbatim form (`\\\\?\\C:\\...`), relative to a drive (`C:folder`)\"; the comments of `relative_to` and `place_text_of` (src/lib.rs): \"Roots that cannot reach each other (Windows drives) fall back to the target as resolved\". Item: 2.1 of handover/unit-D.md (\"`C:features`, `D:features`) prints a wrong place\").",
    system: "the run is red with an error of the file system that names `D:features`, and the evidence shows the variable `=D:` set to the folder above it: Windows, or std, did not take the working folder of the other drive from that variable.",
    runner: "the place is `D:/features/counter.feature`, a well-formed path of a file that is not there: `lexical_absolute` (src/lib.rs) leaves `D:name` as it is, and `place_text_of` joins its parts with `/`, so the drive gains a root. `off_the_drive` makes such a path absolute before they see it: it was not reached, or changed.",
    test: "the evidence shows no variable `=D:`, or a folder variable that is not `<other drive>:features`.",
};

/// A folder on another drive than the project's; removed when it is dropped.
struct OnAnotherDrive {
    root: PathBuf,
    features: PathBuf,
}

impl OnAnotherDrive {
    /// The one feature file there, its feature named so.
    fn write(&self, feature: &str) {
        fs::write(
            self.features.join("counter.feature"),
            feature_text(feature, &THREE),
        )
        .expect("write the feature file");
    }
}

impl Drop for OnAnotherDrive {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// None, said, where the build's folder is on the temporary folder's drive.
fn on_another_drive(p: &Project) -> Option<OnAnotherDrive> {
    // cargo's folder for a test's own files: on the drive of the build.
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gct-platform-proofs-{}", std::process::id()));
    let (Some(here), Some(there)) = (drive_of(&p.dir), drive_of(&root)) else {
        not_staged(format!(
            "no drive letter in {} or in {}",
            p.dir.display(),
            root.display()
        ));
        return None;
    };
    if here.eq_ignore_ascii_case(&there) {
        not_staged(format!(
            "this machine gave one drive: the temporary folder and the build's folder are both on {}",
            here.to_string_lossy()
        ));
        return None;
    }
    let _ = fs::remove_dir_all(&root);
    let features = root.join("features");
    fs::create_dir_all(&features).expect("make the folder on the other drive");
    Some(OnAnotherDrive { root, features })
}

/// A run that refuses the feature file on the other drive says one line, and
/// the line begins with the file's whole path, with `/`. It is not split at
/// white space (`files_named`): the build's folder may have some in its name.
#[track_caller]
fn named_by_its_whole_path(why: &Why, ran: &Ran, there: &OnAnotherDrive) {
    let place = format!("{}/counter.feature:1", slashes(&there.features));
    let said = ran.said();
    why.holds(
        ran.code == Some(101)
            && said.len() == 1
            && said[0].starts_with(&format!("{place}: error[invisible-character]")),
        || {
            format!(
                "the place of a refused feature file on the other drive\n    seen:     exit status {:?}, said {said:?}\n    expected: exit status Some(101), and one line that begins {place:?}",
                ran.code
            )
        },
    );
}

fn on_another_drive_a_place_is_the_whole_path() {
    let p = Project::new(&THREE);
    let Some(there) = on_another_drive(&p) else {
        return;
    };
    there.write("The counter\u{200B}");
    let given = Given {
        folder: Some(there.features.clone().into_os_string()),
        ..Given::default()
    };
    let ran = given.run(&p, &["--list"]);
    named_by_its_whole_path(&OTHER_DRIVE, &ran, &there);
}

/// `D:features` in a run whose working folder is on `C:`. A process finds the
/// working folder of another drive in a variable named `=D:`, which a shell
/// keeps and hands to the programs it starts; here the test does.
fn relative_to_another_drive_a_place_is_the_whole_path() {
    let p = Project::new(&THREE);
    let Some(there) = on_another_drive(&p) else {
        return;
    };
    there.write("The counter\u{200B}");
    let drive = drive_of(&there.root).expect("the letter of the other drive");
    let given = Given {
        folder: Some(on_drive(&drive, "features")),
        ..Given::default()
    };
    let mut cmd = given.command(&p, "plain", &["--list"]);
    cmd.env(format!("={}", drive.to_string_lossy()), &there.root);
    let ran = Ran::of(cmd.output().expect("start a run"));
    named_by_its_whole_path(&OTHER_DRIVE_RELATIVE, &ran, &there);
}

/// The manifest is in the project, and its rows name the feature file on the
/// other drive.
fn on_another_drive_a_row_is_the_whole_path() {
    let p = Project::new(&THREE);
    let Some(there) = on_another_drive(&p) else {
        return;
    };
    there.write("The counter");
    OTHER_DRIVE.ran(
        &Given::paths(&there.features, MANIFEST).run(&p, &[]),
        0,
        &[],
    );
    let mut expected = String::from("{\"run-manifest\":1}\n");
    for title in ["one", "three", "two"] {
        expected.push_str(&format!(
            "{{\"file\":\"{}/counter.feature\",\"title\":\"{title}\",\"status\":\"passed\"}}\n",
            slashes(&there.features)
        ));
    }
    OTHER_DRIVE.same(
        "the manifest's rows for a feature folder on the other drive",
        p.read(MANIFEST),
        expected,
    );
}

// --- Windows: a drive that is another folder, and a share ------------------------------

const MAPPED: Why = Why {
    stands_for: "README, \"A supervised run\": the run is refused only \"when the two processes reach `run()` in different folders\"; the comment of `absolute_beside` (src/lib.rs): a path given absolute that leads into the working folder by another name \"is written as `cwd` is\". Items: \"What CI must show\" of handover/unit-R2.md (\"a mapped or network drive\"), its second read's 1.1 and 1.3.",
    system: "the run is red before any scenario with an error of the file system that names the mapped drive or the share: the system does not resolve such a folder (`fs::canonicalize`), or gives a child no working folder there.",
    runner: "`copy-start-failed` for one folder reached twice, a place that climbs or holds a whole path, or a row that is not `counter.feature`.",
    test: "`subst` failed (the case then says it could not be staged), or the evidence shows a working folder that is not on the mapped drive or the share.",
};

/// A drive letter that stands for a folder, taken away again when dropped.
struct Mapped(String);

impl Mapped {
    /// None, said, where the system makes no such drive.
    fn to(folder: &Path) -> Option<Mapped> {
        let free = ('G'..='Z')
            .rev()
            .map(|letter| format!("{letter}:"))
            .find(|drive| !Path::new(&format!("{drive}\\")).exists());
        let Some(drive) = free else {
            not_staged("no drive letter is free");
            return None;
        };
        match Command::new("subst").arg(&drive).arg(folder).output() {
            Ok(out) if out.status.success() => Some(Mapped(drive)),
            other => {
                not_staged(format!("`subst {drive}` made no drive: {other:?}"));
                None
            }
        }
    }

    /// The project's folder by the mapped drive.
    fn project(&self) -> PathBuf {
        PathBuf::from(format!("{}\\project", self.0))
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        let _ = Command::new("subst").args([&*self.0, "/D"]).output();
    }
}

fn on_a_mapped_drive_by_relative_paths() {
    let p = Project::new(&THREE);
    if let Some(drive) = Mapped::to(&above(&p)) {
        by_relative_paths(&MAPPED, &p, &drive.project());
    }
}

fn on_a_mapped_drive_by_the_folders_own_name() {
    let p = Project::new(&THREE);
    if let Some(drive) = Mapped::to(&above(&p)) {
        by_absolute_paths(&MAPPED, &p, &drive.project(), &p.dir);
    }
}

fn on_a_mapped_drive_a_main_moves_into_the_project() {
    let p = Project::new(&THREE);
    if let Some(drive) = Mapped::to(&above(&p)) {
        by_a_main_that_moves(&MAPPED, &p, &above(&p), &drive.project());
    }
}

/// The project by the share the system keeps of its drive (`\\\\localhost\\C$`).
/// None, said, where this account may not use it.
fn on_the_share(p: &Project) -> Option<PathBuf> {
    let Some(drive) = drive_of(&p.dir) else {
        not_staged(format!("no drive letter in {}", p.dir.display()));
        return None;
    };
    let letter = drive.to_string_lossy().replace(':', "");
    let mut share = PathBuf::from(format!("\\\\localhost\\{letter}$\\"));
    // Without the drive and the root.
    share.extend(p.dir.components().skip(2));
    if let Err(e) = fs::read(share.join("Cargo.toml")) {
        not_staged(format!("{} cannot be read: {e}", share.display()));
        return None;
    }
    Some(share)
}

fn on_a_share_by_relative_paths() {
    let p = Project::new(&THREE);
    if let Some(share) = on_the_share(&p) {
        by_relative_paths(&MAPPED, &p, &share);
    }
}

fn on_a_share_a_main_moves_into_the_project() {
    let p = Project::new(&THREE);
    if let Some(share) = on_the_share(&p) {
        by_a_main_that_moves(&MAPPED, &p, &above(&p), &share);
    }
}

// --- Every system: what a red case of the next two groups shows -------------------------

/// The cases of a held manifest are asked on Windows alone, and a run that does
/// not wait there is the news they are for: it ends within the helper, so what
/// it said must be in the helper's message.
fn a_run_that_never_waits_is_shown_with_its_end_and_its_lines() {
    let why = Why {
        stands_for: "The task of this unit (scope/0.13/handover/unit-W.md): a failure in CI prints the exit status and both streams, so that nobody has to run it again. No sentence of the README. Item: F1 of reviews/unit-W-ladder.md.",
        system: "not the system: the run here is ended by its own step, with code 3, before any manifest is written.",
        runner: "the message has another exit status than 3, or another line than `copy-stopped` with that code.",
        test: "the message has no exit status or no line of the run: `the_placing_waits` does not read a run that has ended.",
    };
    let p = Project::new(&[("one", "exit 3")]);
    let Err(seen) = the_placing_waits(&p) else {
        why.broken("a run that ended early is taken for one whose placing waits");
    };
    shown_with_its_end(&why, &seen);
}

/// The same for the two cases that kill a process of a run held in a step.
fn a_run_that_ends_before_its_step_is_shown_with_its_end_and_its_lines() {
    let why = Why {
        stands_for: "The task of this unit (scope/0.13/handover/unit-W.md): a failure in CI prints the exit status and both streams, so that nobody has to run it again. No sentence of the README. Item: finding 3.2 of reviews/unit-W-second-read.md.",
        system: "not the system: the run here is ended by its own step, with code 3, and never comes to a step that waits.",
        runner: "the message has another exit status than 3, or another line than `copy-stopped` with that code.",
        test: "the message has no exit status or no line of the run: `held_or_ended` (tests/supervised/project.rs) does not read a run that has ended.",
    };
    let p = Project::new(&[("one", "exit 3")]);
    let Err(seen) = held_or_ended(&p, &mut p.command("manifest", &[])) else {
        why.broken("a run that ended early is taken for one held in a step");
    };
    shown_with_its_end(&why, &seen);
}

/// The message for a run that its own step ended with code 3 holds that end
/// and the run's line.
#[track_caller]
fn shown_with_its_end(why: &Why, seen: &str) {
    let line = stopped("ended with code 3", " with code 3");
    for part in ["exit status Some(3)", &line] {
        why.holds(seen.contains(part), || {
            format!("the message for a run that ended early does not hold {part:?}:\n{seen}")
        });
    }
}

// --- Windows: the manifest while another program has it open -------------------------

const HELD_MANIFEST: Why = Why {
    stands_for: "README, \"Known limits\", the manifest: \"On Windows, where a file that another program holds open without sharing it cannot be replaced, a run tries again, each time it meets one, for about 2 seconds; a file that stays open longer makes it red (`manifest-placing-failed`).\" Items: DOC4 of handover/unit-R.md, item 1 of ci-round-1.md, 201 and 457 of unit-EF.md (\"the rename over an open file\").",
    system: "the run fails before the placing (a line that names another call than \"move the finished file\"), or Windows answers the rename with a code that is none of 5, 32, 33 (the line names it, also where the run was never seen waiting), or with none, and the run is green though the file was held: the system's answers are not the ones `in_use` (src/placing.rs) knows. The probe's rows `file.not-shared.*` and `file.rename-over-*` show them.",
    runner: "the run is green with the old manifest still in place, red while the file was free, or red with one of the three codes and never seen waiting, the longest time between two looks being less than 2 seconds: `when_free` or `rename_whole` (src/placing.rs) does not do what the README says.",
    test: "the machine stood still: the run was never seen waiting and the longest time between two looks is 2 seconds or more, so that the wait passed unseen; or the message says that THE TEST held the manifest too long; or the run waited longer than 10 seconds. Run it once more alone.",
};

fn a_manifest_held_open_with_sharing_is_replaced() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    // As std opens a file: others may read, write, remove and replace it.
    let held = fs::File::open(p.dir.join(MANIFEST)).expect("open the manifest");
    HELD_MANIFEST.ran(&p.run("manifest", &[]), 0, &[]);
    HELD_MANIFEST.same(
        "the manifest, read by its name while the other handle is open",
        p.read(MANIFEST),
        all_passed(),
    );
    drop(held);
    HELD_MANIFEST.same(
        "the files of the features folder after the run",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
        ],
    );
}

fn a_manifest_held_without_sharing_for_a_moment_is_waited_for() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    let held = open_sharing(&p.dir.join(MANIFEST), NO_SHARING).expect("hold the manifest");
    let Waiting { run, not_yet } = until_the_placing_waits(&p, &HELD_MANIFEST);
    std::thread::sleep(Duration::from_millis(100));
    drop(held);
    let held_for = not_yet.elapsed();
    let ran = ended(run);
    let_go_in_time(&HELD_MANIFEST, &ran, held_for);
    HELD_MANIFEST.ran(&ran, 0, &[]);
    HELD_MANIFEST.same("the manifest", p.read(MANIFEST), all_passed());
    HELD_MANIFEST.same(
        "the files of the features folder after the run",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
        ],
    );
}

fn a_manifest_held_without_sharing_for_good_makes_the_run_red() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    let held = open_sharing(&p.dir.join(MANIFEST), NO_SHARING).expect("hold the manifest");
    let Waiting { run, not_yet } = until_the_placing_waits(&p, &HELD_MANIFEST);
    let seen_waiting = Instant::now();
    let ran = ended(run);
    let (at_least, at_most) = (seen_waiting.elapsed(), not_yet.elapsed());
    drop(held);
    let said = ran.said();
    HELD_MANIFEST.holds(
        ran.code == Some(101)
            && said.len() == 1
            && said[0].starts_with(PLACING_FAILED)
            && said[0].ends_with(PLACING_FAILED_END),
        || {
            format!(
                "the run is not red with the one line of `manifest-placing-failed`: exit status {:?}, said {said:?}",
                ran.code
            )
        },
    );
    HELD_MANIFEST.holds(ran.stdout.contains("test result: ok."), || {
        format!("not every trial passed:\n{}", ran.stdout)
    });
    // "About 2 seconds". The wait began between two looks, and the end of a run
    // on a loaded machine takes its time: each bound is held against the
    // figure that such a machine cannot push over it.
    HELD_MANIFEST.holds(
        at_most >= Duration::from_millis(1500) && at_least < Duration::from_secs(10),
        || {
            format!(
                "the run waited between {at_least:?} and {at_most:?} for the file, not about 2 seconds"
            )
        },
    );
    HELD_MANIFEST.same("the older manifest", p.read(MANIFEST), OLDER.to_string());
    // The record of the run stays, and nothing else.
    HELD_MANIFEST.same(
        "the files of the features folder after the run",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
            "run-manifest.ndjson.pending".to_string(),
        ],
    );
    HELD_MANIFEST.holds(p.read(PENDING).ends_with(&all_passed()), || {
        format!(
            "the pending file is not the run's record:\n{}",
            p.read(PENDING)
        )
    });
}

/// DOC4: a program that lets others read and write the file it has open, and
/// not remove or replace it (what most programs do). The README's "without
/// sharing it" does not say which of the two this is. What it promises for
/// every case is asserted: the reader finds the whole old manifest or the
/// whole new one, and the exit status says which. Which of the two the system
/// made of it is printed, for the README's sentence.
fn a_manifest_held_with_sharing_of_reading_and_writing_only() {
    let why = Why {
        stands_for: "README, \"When the manifest is placed\": \"a reader finds the whole old manifest or the whole new one, never a fragment\", and \"A failed placing is red\". Item: DOC4 of handover/unit-R.md (\"holds open without sharing it\" is too narrow).",
        system: "nothing here expects one answer of the system: the line `SEEN` in the output says which it gave.",
        runner: "a green run over the old manifest, a red run over the new one, a manifest that is neither, or a red run with another line than `manifest-placing-failed`.",
        test: "the hold could not be opened (the panic says so), or the evidence shows no run.",
    };
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    let held =
        open_sharing(&p.dir.join(MANIFEST), SHARE_READ_AND_WRITE).expect("hold the manifest");
    let ran = p.run("manifest", &[]);
    let manifest = p.read(MANIFEST);
    drop(held);
    let said = ran.said();
    let replaced = ran.code == Some(0) && said.is_empty() && manifest == all_passed();
    let refused = ran.code == Some(101)
        && said.len() == 1
        && said[0].starts_with(PLACING_FAILED)
        && said[0].ends_with(PLACING_FAILED_END)
        && manifest == OLDER;
    why.holds(replaced != refused, || {
        format!(
            "neither a green run with the new manifest nor a red one with the old: exit status {:?}, said {said:?}, the manifest:\n{manifest}",
            ran.code
        )
    });
    println!(
        "platform-proofs: SEEN: a manifest that another program has open, sharing reading and writing and not removal, {}",
        if replaced {
            "IS replaced: the README's \"without sharing it\" is right as it stands"
        } else {
            "is NOT replaced, and the run is red after its wait: the README's \"without sharing it\" is too narrow (DOC4)"
        }
    );
}

// --- Windows: the pending file while another program has it open ----------------------

const HELD_PENDING: Why = Why {
    stands_for: "README, \"When the manifest is placed\": \"The same name is used, with other words, when the manifest is in its place and only the run's pending file could not be removed.\" Items: R4b \"end to end\" and the first Windows line under \"Unproven\" of handover/unit-R.md; 457 of unit-EF.md (\"removing a file that is open in two processes\").",
    system: "the removal of a file that another program has open and does not share for removal SUCCEEDS on this Windows (the run is green and the file is gone), or the removal of one it does share fails: the probe's rows `file.not-shared.remove` and `file.process-holds.remove` say otherwise.",
    runner: "the line says the manifest \"could not be placed\" though it is in its place, or the run is green with its pending file left: `place` and `remove_own_pending` (src/placing.rs), `fault_line` (src/supervise.rs).",
    test: "the message says that the run was never seen waiting (then the cases of a manifest held without sharing say why), or that THE TEST held the manifest too long (the machine stood still), or the pending file could not be opened in the window: run it once more alone.",
};

/// A run in the window in which another program can take its pending file:
/// the supervisor waits for the manifest, which the test holds; it has looked
/// at the pending file already, and removes it after the rename. The pending
/// file is opened there with this sharing (None: as std opens a file, which
/// lets others remove it), and the manifest let go. The run has ended and is
/// read here; the pending file is still held.
#[track_caller]
fn a_run_whose_pending_file_is_taken(p: &Project, sharing: Option<u32>) -> (Ran, fs::File) {
    let manifest = open_sharing(&p.dir.join(MANIFEST), NO_SHARING).expect("hold the manifest");
    let Waiting { run, not_yet } = until_the_placing_waits(p, &HELD_PENDING);
    let pending = p.dir.join(PENDING);
    let held = match sharing {
        Some(mode) => open_sharing(&pending, mode),
        None => fs::File::open(&pending),
    };
    drop(manifest);
    let held_for = not_yet.elapsed();
    let ran = ended(run);
    match held {
        Ok(held) => {
            let_go_in_time(&HELD_PENDING, &ran, held_for);
            (ran, held)
        }
        Err(e) => HELD_PENDING.broken(&format!(
            "the pending file could not be opened while the run waited: {e}; the run then ended with exit status {:?} and said {:?}",
            ran.code,
            ran.said()
        )),
    }
}

fn a_pending_file_held_against_removal_is_a_fault_of_its_own() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    // Others may read the file, and neither remove nor replace it.
    let (ran, held) = a_run_whose_pending_file_is_taken(&p, Some(SHARE_READ));
    let said = ran.said();
    HELD_PENDING.holds(
        ran.code == Some(101)
            && said.len() == 1
            && said[0].starts_with(PENDING_LEFT)
            && said[0].contains("run-manifest.ndjson.pending: ")
            && said[0].ends_with(PENDING_LEFT_END),
        || {
            format!(
                "the run is not red with the one line that says the manifest was placed and its pending file left: exit status {:?}, said {said:?}",
                ran.code
            )
        },
    );
    HELD_PENDING.same("the manifest, in its place", p.read(MANIFEST), all_passed());
    drop(held);
    HELD_PENDING.holds(p.read(PENDING).ends_with(&all_passed()), || {
        format!(
            "the pending file left is not the run's record:\n{}",
            p.read(PENDING)
        )
    });
}

fn a_pending_file_held_with_sharing_is_removed() {
    let p = Project::new(&THREE);
    p.write(MANIFEST, OLDER);
    let (ran, held) = a_run_whose_pending_file_is_taken(&p, None);
    HELD_PENDING.ran(&ran, 0, &[]);
    HELD_PENDING.same("the manifest, in its place", p.read(MANIFEST), all_passed());
    drop(held);
    HELD_PENDING.same(
        "the files of the features folder, the other program's handle closed",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
        ],
    );
}

// --- Windows: a leftover that another program has open --------------------------------

fn a_leftover_in_use_is_left_to_its_run() {
    let why = Why {
        stands_for: "README, \"When the manifest is placed\": the next run \"removes the second once it is more than 60 seconds old, by the distance of its modified time from this machine's clock (on Windows, only when no other program has it open)\"; the comment of the Windows `remove_leftover` (src/placing.rs), \"NOT RUN where this was built\". Items: the second Windows line under \"Unproven\" of handover/unit-R.md, item 2 and finding 4 of ci-round-1.md.",
        system: "the file reads as young while it is held, though it was dated an hour back (the message gives its age): Windows did not keep, or did not show by name, a time set through the open handle. Then this case shows nothing about the removal.",
        runner: "the leftover is gone while another program had it open: `remove_leftover` took a file in use, which may be the one a live run is about to rename. Or it is still there after the second run, free and old: nothing clears it.",
        test: "the second half is red and the age printed is under a minute: closing the handle changed the date and the test's own dating after it did not hold.",
    };
    let p = Project::new(&THREE);
    let left = leftover(&p, 1);
    // As `write_whole` opens the file it writes: others may remove it.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&left)
        .expect("make the leftover");
    file.write_all(OLDER.as_bytes())
        .expect("write the leftover");
    file.set_modified(SystemTime::now() - Duration::from_secs(3600))
        .expect("date the leftover");
    why.holds(age(&left) > Duration::from_secs(60), || {
        format!(
            "the held file reads as {:?} old by its name, not as an hour",
            age(&left)
        )
    });
    why.ran(&p.run("manifest", &[]), 0, &[]);
    why.same(
        "the leftover that another program has open, after a full run",
        p.read(&format!("{PENDING}.11111111-2222-4333-8444-000000000001")),
        OLDER.to_string(),
    );
    why.same("the manifest", p.read(MANIFEST), all_passed());
    drop(file);
    // Free now, and old: the next run clears it.
    dated(&left, -3600);
    why.holds(age(&left) > Duration::from_secs(60), || {
        format!(
            "the freed file reads as {:?} old, not as an hour",
            age(&left)
        )
    });
    why.ran(&p.run("manifest", &[]), 0, &[]);
    why.same(
        "the files of the features folder after the second run",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
        ],
    );
}

// --- Windows: a killed copy, a killed supervisor ---------------------------------------

fn a_killed_copy_ends_the_run_with_code_1() {
    let why = Why {
        stands_for: "README, \"Not run\": \"A killed process there has a code, 1, and no signal: a killed copy ends the run with exit status 1, and its line reads \"ended with code 1\".\" Items: 457 of handover/unit-EF.md (\"a stopped copy's code\"), \"Decided\" 2 of ci-round-2.md (the line was never read).",
        system: "another exit status than 1: `taskkill /F` gave the copy another code on this Windows than the probe's row `process.taskkill` showed.",
        runner: "exit status 1 and another line, or no line: `judge` (src/supervise.rs) does not keep the code with the words \"ended with code 1\", or the older manifest was replaced.",
        test: "`taskkill` itself failed (the panic says so), or the evidence shows that it was given another process than the copy.",
    };
    let p = Project::new(&[("one", "wait")]);
    p.write(MANIFEST, OLDER);
    let (run, pid) = held(&p, &mut p.command("manifest", &[]));
    let killed = Command::new("taskkill")
        .args(["/F", "/PID", pid.trim()])
        .stdin(Stdio::null())
        .output()
        .expect("run taskkill");
    assert!(
        killed.status.success(),
        "taskkill /F /PID {pid}: {killed:?}"
    );
    let line = stopped("ended with code 1", " with code 1");
    why.ran(&ended(run), 1, &[&line]);
    why.same("the older manifest", p.read(MANIFEST), OLDER.to_string());
    why.same(
        "what the run left in its temporary folder",
        p.left_in_tmp(),
        Vec::<String>::new(),
    );
}

fn a_killed_supervisor_leaves_the_record_to_the_next_run() {
    let why = Why {
        stands_for: "README, \"When the manifest is placed\": \"A killed run or a failed placing leaves `<manifest>.pending`. ... The next run that places the manifest replaces the first\"; the case \"a killed supervisor\" of tests/supervised-copy.rs, which is for Unix only. Items: 283 of handover/unit-EF.md (the copy removes the run file's name: \"On Windows this needs delete-while-open ... UNPROVEN\"), and its \"Everything on Windows\".",
        system: "the copy did not go on after its supervisor was killed (the pending file never came): Windows ended it with its parent, against the probe's row `process.orphan`. Or a file stays in the temporary folder: the name of a file that is open could not be removed there.",
        runner: "the older manifest was replaced by a run nobody judged, or the next full run did not replace the record.",
        test: "the evidence shows that the process killed was not the first one of the run.",
    };
    let p = Project::new(&[("one", "wait")]);
    p.write(MANIFEST, OLDER);
    let (mut run, _) = held(&p, &mut p.command("manifest", &[]));
    run.kill().expect("kill the supervisor");
    let _ = run.wait();
    p.write("go-on", "");
    // The copy has the run's streams: they end when it does, and what it said
    // is in the evidence of every failure below.
    let left_alone = ended(run);
    why.holds(p.dir.join(PENDING).exists(), || {
        format!(
            "the pending file of the killed run never came; its copy said {:?}",
            left_alone.said()
        )
    });
    why.same("the older manifest", p.read(MANIFEST), OLDER.to_string());
    why.holds(
        p.read(PENDING).ends_with(&rows(&[("one", "passed")])),
        || {
            format!(
                "the pending file is not the run's record:\n{}",
                p.read(PENDING)
            )
        },
    );
    let first = pending_run_id(&p);
    why.same(
        "what the killed run left in its temporary folder",
        p.left_in_tmp(),
        Vec::<String>::new(),
    );
    // A later full run replaces the record and places its own manifest.
    p.write(
        "features/counter.feature",
        &feature_text("The counter", &THREE),
    );
    why.ran(&p.run("manifest", &[]), 0, &[]);
    why.same(
        "the manifest of the later run",
        p.read(MANIFEST),
        all_passed(),
    );
    why.holds(!p.dir.join(PENDING).exists(), || {
        format!(
            "a pending file stays after the later run (the killed run's id was {first}):\n{}",
            p.read(PENDING)
        )
    });
}

// --- Windows: a manifest path that is not Unicode --------------------------------------

fn a_manifest_path_that_is_not_unicode_is_placed_as_given() {
    let why = Why {
        stands_for: "README, \"When the manifest is placed\": \"Where every scenario had passed, nothing else had made the run red, and an exit with code 0 came before the manifest was placed, the run is red\"; the rulings behind it, D134 (\"if there's no manifest when it is requested, the run cannot be green\") and D132 (the pending file: \"after a successful check it is gone\"). Nothing says that a name that is not Unicode is another matter. Item: 1.5 of handover/unit-EF.md (\"a manifest path with an unpaired surrogate is mangled\"): seen on Windows in rounds 7 and 8 of CI, and repaired since.",
        system: "the file could not be made under such a name at all (the line names the file system's error): the probe's row `path.not-unicode` says it can.",
        runner: "a FALSE GREEN: exit status 0 and no line, nothing at the path asked for, the manifest under another name (U+FFFD where the surrogate was) and the run's own pending file left. That was the fault before the repair: the path went through text between the two processes (`path_bytes` and `path_from` of src/supervise.rs, whose pair for Windows now carries its UTF-16 units). Or the run is red and says so: the runner refuses a path that it takes on Unix.",
        test: "the evidence shows a manifest variable without the lone surrogate.",
    };
    let p = Project::new(&THREE);
    let name = name_that_is_not_unicode();
    let manifest = Path::new("features").join(&name);
    why.ran(&Given::manifest(&manifest).run(&p, &[]), 0, &[]);
    let listed: Vec<OsString> = fs::read_dir(p.dir.join("features"))
        .expect("list the features folder")
        .map(|e| e.expect("entry").file_name())
        .filter(|n| n != "counter.feature")
        .collect();
    why.same("the files beside the feature file", listed, vec![name]);
    why.same(
        "the manifest under the name given",
        fs::read_to_string(p.dir.join(&manifest)).unwrap_or_else(|e| format!("<{e}>")),
        all_passed(),
    );
}

// --- Windows: two variables whose names differ in letter case only -------------------------

fn two_variables_that_differ_in_letter_case_only() {
    let why = Why {
        stands_for: "README, \"A supervised run\": the supervising process \"starts the same test binary again, with the same arguments, environment and standard streams\". Item: 1.2 of handover/unit-EF.md (\"variables that differ only in case make the copy's digest differ; red after the manifest was placed\"): seen on Windows in rounds 7 and 8 of CI, and repaired since.",
        system: "the run is red with an error of another program than the runner: the block of variables made by `env` lacks what the run needs (the evidence has its output).",
        runner: "`copy-stopped` with code 0 below a green run, and the manifest replaced all the same: the copy does not know itself and supervises a copy of its own. That was the fault before the repair: the copy has one of the two variables, and the digest in the run's file held both names (`identity`, src/supervise.rs, which now takes the names a child gets).",
        test: "the evidence shows no run of `env`, or one without the two variables among its arguments.",
    };
    let p = Project::new(&THREE);
    let exe = std::env::current_exe().expect("own path");
    let vars = TWICE.map(|name| format!("{name}=1"));
    // std's own Command cannot make such a block: it takes the two for one.
    // The `env` of the shell CI runs its steps in can.
    let by_env = |mode: &str| {
        let mut cmd = p.command_of(Path::new("env"), "", &[&*vars[0], &*vars[1]]);
        cmd.arg(&exe)
            .env_remove(CHILD_VAR)
            .env(FIXTURE_VAR, mode)
            .env(MANIFEST_VAR, MANIFEST);
        cmd.output().map(Ran::of)
    };
    let has = |ran: &Ran, name: &str| ran.stdout.lines().any(|l| l == format!("variable {name}"));
    match by_env("names") {
        Ok(ran) if ran.code == Some(0) && TWICE.iter().all(|name| has(&ran, name)) => {}
        other => {
            let shown = other.map(|ran| (ran.code, ran.stdout, ran.stderr));
            not_staged(format!("`env` gave its child no two variables: {shown:?}"));
            return;
        }
    }
    p.write(MANIFEST, OLDER);
    let ran = by_env("plain").expect("start a run");
    why.ran(&ran, 0, &[]);
    why.same("the manifest", p.read(MANIFEST), all_passed());
}

// --- Windows: the linter command and a path typed with a backslash -----------------------

fn the_linter_prints_a_path_with_a_backslash_as_typed() {
    let why = Why {
        stands_for: "README, the table of what the JavaScript runner has, `gct-lint`: \"paths printed as typed, walked ones joined with `/`\". Items: 3.2 of handover/unit-B.md (\"`gct-lint` prints `\\` in its refusal lines\"), and `join_shown` (src/bin/gct-lint.rs), whose half for a folder typed with a last backslash is compiled on Windows only.",
        system: "the command says that a path is not there: Windows did not take the path as typed.",
        runner: "a finding's or a refusal's line that spells the path another way than it was typed, or the two spelled apart.",
        test: "the lines differ in the rule or its line only: the two feature files no longer give these findings.",
    };
    let p = Project::new(&THREE);
    fs::create_dir(p.dir.join("features").join("sub")).expect("make a folder further down");
    fs::write(
        p.dir.join("features").join("sub").join("bytes.feature"),
        b"Feature: Bytes \xFF\n",
    )
    .expect("write a file that is not UTF-8");
    p.write(
        "features/sub/hollow.feature",
        "Feature: Hollow\n\n  Scenario: no Then\n    Given nothing\n",
    );
    let lint = Path::new(env!("CARGO_BIN_EXE_gct-lint"));
    for (typed, places) in [
        (
            "features\\sub",
            &[
                "features\\sub/bytes.feature",
                "features\\sub/hollow.feature",
            ][..],
        ),
        (
            "features\\sub\\",
            &[
                "features\\sub\\bytes.feature",
                "features\\sub\\hollow.feature",
            ],
        ),
        (
            "features\\sub\\hollow.feature",
            &["features\\sub\\hollow.feature"],
        ),
    ] {
        let ran = Ran::of(
            p.command_of(lint, "", &[typed])
                .env_remove(CHILD_VAR)
                .output()
                .expect("run gct-lint"),
        );
        let lines: Vec<&str> = ran
            .stdout
            .lines()
            .map(|l| l.split_once("]: ").map_or(l, |(head, _)| head))
            .collect();
        let expected: Vec<String> = places
            .iter()
            .map(|place| {
                if place.ends_with("bytes.feature") {
                    format!("{place}:1: error[not-utf8")
                } else {
                    format!("{place}:3: warn[no-then")
                }
            })
            .collect();
        why.same(
            &format!("the lines of `gct-lint {typed}`, up to their messages"),
            lines,
            expected.iter().map(String::as_str).collect(),
        );
    }
}

// --- Windows: the line ends of the feature files ---------------------------------------

fn feature_files_under(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("list a folder of the checkout") {
        let path = entry.expect("entry").path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            if !["target", ".git", "node_modules"].contains(&&*name) {
                feature_files_under(&path, found);
            }
        } else if path.extension().is_some_and(|x| x == "feature") {
            found.push(path);
        }
    }
}

fn every_feature_file_of_the_checkout_ends_its_lines_with_a_line_feed() {
    let why = Why {
        stands_for: "`.gitattributes`: `*.feature text eol=lf`, on which every proof rests that compares a feature file's bytes, a column or a hash on a system whose git turns line ends (handover/ci-round-1.md, \"The feature files are `eol=lf` there\"). Items: failures 3 and 4 of ci-round-1.md, \"line ends of the files a test reads\" (handover/unit-W.md). The other files a test reads are read by lines; the probe's rows `checkout.*` show their line ends.",
        system: "git's `core.autocrlf` won over the attribute for the files named: the probe's row `checkout.eol` shows the attribute git applied.",
        runner: "not the runner: no code of the crate is asked here.",
        test: "a feature file that holds a carriage return on purpose was added to the repository: then it needs `-text` in `.gitattributes` and a line here.",
    };
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    feature_files_under(checkout, &mut found);
    // The folders that the published crate has too.
    for folder in ["features", "tests/fixtures"] {
        why.holds(
            found.iter().any(|f| f.starts_with(checkout.join(folder))),
            || format!("no feature file was found under {folder}, of {found:?}"),
        );
    }
    let with_cr: Vec<String> = found
        .iter()
        .filter(|path| {
            fs::read(path)
                .expect("read a feature file")
                .contains(&b'\r')
        })
        .map(|path| slashes(path))
        .collect();
    why.same(
        "the feature files that hold a carriage return",
        with_cr,
        Vec::<String>::new(),
    );
}

// --- Every system: an abort -------------------------------------------------------------

fn a_refusal_during_another_panic_aborts_and_the_run_is_red() {
    let why = Why {
        stands_for: "README, \"Refusals\": \"during another panic, a refusal at a definition or a declaration aborts the process that raised it. For a definition that is the second process: the run is red, with a `copy-stopped` line that does not name the refusal; the refusal stands in the output above it. On Unix the abort is a signal: the line names it, and the exit status is still 101. On Windows it is a code: the line reads \"ended with code\", and the exit status is that code.\" Items: \"What only CI can prove\" of handover/ci-round-2.md (\"no run shows it, before or after this round\").",
        system: "another code or signal than this test expects for an abort (Windows: 0xC0000409, the probe's row `process.abort`; Unix: signal 6): the line then names that one, and the README's sentence still holds.",
        runner: "a green run, no `copy-stopped` line, a line that names the refusal, or no refusal in the output above the line.",
        test: "the copy did not abort: the output shows the definer's own panic alone, and the refusal in the unwinding was not raised.",
    };
    let p = Project::new(&THREE);
    let ran = Ran::of(
        Given::default()
            .command(&p, "abort", &[])
            .output()
            .expect("start a run"),
    );
    let (code, line) = if cfg!(windows) {
        // The code of an abort, as a parent reads it.
        let code = 0xC000_0409_u32 as i32;
        (
            code,
            stopped(
                &format!("ended with code {code}"),
                &format!(" with code {code}"),
            ),
        )
    } else {
        (101, stopped("was stopped by signal 6", ""))
    };
    let said = ran.said();
    why.same(
        "the exit status of the run, and the last line the runner said by itself",
        (ran.code, said.last().copied()),
        (Some(code), Some(&*line)),
    );
    let refusal = ran.stderr.find("error[whole-sentence]");
    let stopped_at = ran.stderr.find("error[copy-stopped]");
    why.holds(refusal.is_some() && refusal < stopped_at, || {
        format!(
            "the refusal does not stand in the output above the `copy-stopped` line:\n{}",
            ran.stderr
        )
    });
    why.same(
        "how often the output names the refusal",
        ran.stderr.matches("error[whole-sentence]").count(),
        1,
    );
}

// --- Windows and macOS: a manifest that is a link ---------------------------------------

const LINKED: Why = Why {
    stands_for: "The comment of `real_place` (src/placing.rs): \"a path that is a symbolic link is placed at the link's target and the link is kept ... whether the target exists yet or not\"; `fault_line` (src/supervise.rs) names a foreign pending file by its place from the working folder. Items: 1.3 of handover/unit-EF.md (\"a `\\\\?\\` path in a `foreign-pending-file` line of a linked manifest\"), W3 of unit-R.md (\"a dangling link with `..` under `\\\\?\\`\"), number 4 of candidate-gate-survivors.md (\"A chain of links is followed\", for Unix only).",
    system: "the run is red with an error of the file system about the link or its target, and the path in the line holds no `..`: the system does not resolve or read a link as `real_place` expects (the probe's rows `file.link-*`).",
    runner: "code 123 and a path in the line that holds a `..` below `\\\\?\\` (the probe's row `path.resolved-dots`): `real_place` joined the link's target to the resolved folder and left it in. Or a place that holds a whole path (`//?/C:/...`, or `/private/...` on macOS) and not `out/...`; or the manifest written over the link and not at its target.",
    test: "the evidence shows that `features/run-manifest.ndjson` was no link when the run began.",
};

/// A project whose manifest path is a link to `../out/<name>`.
fn with_a_linked_manifest(name: &str) -> Option<Project> {
    let p = Project::new(&THREE);
    fs::create_dir(p.dir.join("out")).expect("make the folder of the target");
    let target = Path::new("..").join("out").join(name);
    if let Err(e) = link_to_file(&target, &p.dir.join(MANIFEST)) {
        not_staged(format!("this account may not make a link to a file: {e}"));
        return None;
    }
    Some(p)
}

fn a_foreign_pending_file_beside_a_linked_manifests_target_has_a_short_place() {
    let Some(p) = with_a_linked_manifest("m.ndjson") else {
        return;
    };
    p.write("out/m.ndjson", OLDER);
    p.write("out/m.ndjson.pending", "my own notes");
    let line = FOREIGN.replacen(PENDING, "out/m.ndjson.pending", 1);
    LINKED.ran(&p.run("manifest", &["--list"]), 101, &[&line]);
    LINKED.same(
        "the files beside the link's target",
        (p.read("out/m.ndjson"), p.read("out/m.ndjson.pending")),
        (OLDER.to_string(), "my own notes".to_string()),
    );

    // The same file, come while the run went on: the copy finds it when it
    // writes its own, and names it by the same place.
    fs::remove_file(p.dir.join("out/m.ndjson.pending")).expect("remove the foreign file");
    p.write(
        "features/counter.feature",
        &feature_text("The counter", &[("one", "foreign beside the target")]),
    );
    LINKED.ran(&Given::manifest(MANIFEST).run(&p, &[]), 101, &[&line]);
    LINKED.same(
        "the files beside the link's target, after a run that met the foreign file at its end",
        (p.read("out/m.ndjson"), p.read("out/m.ndjson.pending")),
        (OLDER.to_string(), "my own notes".to_string()),
    );
}

fn a_manifest_that_is_a_dangling_link_is_placed_at_its_target() {
    let Some(p) = with_a_linked_manifest("later.ndjson") else {
        return;
    };
    LINKED.ran(&p.run("manifest", &[]), 0, &[]);
    LINKED.same(
        "the manifest at the link's target",
        p.read("out/later.ndjson"),
        all_passed(),
    );
    LINKED.same(
        "the files of the target's folder",
        names_in(&p.dir.join("out")),
        vec!["later.ndjson".to_string()],
    );
    let still_a_link = fs::symlink_metadata(p.dir.join(MANIFEST))
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false);
    LINKED.holds(still_a_link, || {
        "the manifest's path is no longer a link after the run".to_string()
    });
}

/// Twenty links, the last to a file that is not there yet, and then with that
/// file there. More than one round of `real_place`, fewer than any system's own
/// bound.
fn a_manifest_behind_a_long_chain_of_links_is_placed_at_its_end() {
    let Some(p) = with_a_linked_manifest("link-19") else {
        return;
    };
    let mut links = Vec::new();
    for n in 1..=19 {
        let to = match n {
            1 => "later.ndjson".to_string(),
            n => format!("link-{}", n - 1),
        };
        links.push(format!("link-{n}"));
        link_to_file(Path::new(&to), &p.dir.join("out").join(format!("link-{n}")))
            .expect("make a link of the chain");
    }
    let mut beside = links.clone();
    beside.push("later.ndjson".to_string());
    beside.sort();
    for target in ["not there yet", "there, an older manifest"] {
        LINKED.ran(&p.run("manifest", &[]), 0, &[]);
        LINKED.same(
            &format!("the manifest at the end of the chain, its file {target}"),
            p.read("out/later.ndjson"),
            all_passed(),
        );
        LINKED.same(
            &format!("the files beside it, its file {target}"),
            names_in(&p.dir.join("out")),
            beside.clone(),
        );
        LINKED.holds(
            links
                .iter()
                .all(|link| p.dir.join("out").join(link).is_symlink()),
            || format!("a link of the chain is a file now, its file {target}"),
        );
        p.write("out/later.ndjson", OLDER);
    }
}

// --- Windows: a temporary folder that is a link ----------------------------------------

/// The case of the same name in tests/supervised-copy.rs is for Unix only.
fn a_temporary_folder_that_is_a_link() {
    let why = Why {
        stands_for: "README, \"A supervised run\": \"The temporary folder must lie outside the project\", \"A temporary folder inside the project is refused (`error[copy-start-failed]`)\": the folder it names, by whatever name. Items: number 3 of handover/candidate-gate-survivors.md (\"a temporary folder that is a link\", for Unix only); 1.3 of unit-EF.md, its second half (how the line spells the project: the line `SEEN`).",
        system: "the line names an error of the file system: Windows did not resolve a link to a folder, or the system's `temp_dir` gave another folder than the one in `TMP`.",
        runner: "the first run is green, or the second is refused: `make_the_file` (src/supervise.rs) judges the link and not the folder it leads to. Or something stays in the temporary folder.",
        test: "the evidence shows that `TMP` was not the link's path, or the listing that the link was no link.",
    };
    let run_with_tmp = |p: &Project, temp: &Path| {
        let mut cmd = Given::default().command(p, "plain", &[]);
        for name in ["TMPDIR", "TMP", "TEMP"] {
            cmd.env(name, temp);
        }
        Ran::of(cmd.output().expect("start a run"))
    };
    // Outside the project, and leading into it.
    let p = Project::new(&THREE);
    let inside = p.dir.join("tmp");
    fs::create_dir(&inside).expect("make a folder in the project");
    let link = p.dir.with_file_name("into");
    if let Err(e) = link_to_folder(&inside, &link) {
        not_staged(format!("this account may not make a link to a folder: {e}"));
        return;
    }
    let ran = run_with_tmp(&p, &link);
    let said = ran.said();
    let named = said
        .first()
        .and_then(|line| line.split_once(" is inside the project "))
        .and_then(|(_, rest)| rest.split_once(", where a run leaves "))
        .map(|(project, _)| project);
    why.holds(
        ran.code == Some(101)
            && ran.stdout.is_empty()
            && said.len() == 1
            && said[0].starts_with("error[copy-start-failed]: ")
            && named.is_some(),
        || {
            format!(
                "a temporary folder that leads into the project is not refused with the one line of `copy-start-failed`: exit status {:?}, said {said:?}, standard output:\n{}",
                ran.code, ran.stdout
            )
        },
    );
    why.same(
        "the files of the folder in the project that the link leads to",
        names_in(&inside),
        Vec::<String>::new(),
    );
    println!(
        "platform-proofs: SEEN: the line of `copy-start-failed` for a temporary folder in the project spells the project {}",
        named.unwrap_or_default()
    );
    // Inside the project, and leading out of it.
    let p = Project::new(&THREE);
    let link = p.dir.join("out-of");
    link_to_folder(&p.tmp(), &link).expect("make the second link");
    why.ran(&run_with_tmp(&p, &link), 0, &[]);
    why.same(
        "what the run left in the temporary folder",
        p.left_in_tmp(),
        Vec::<String>::new(),
    );
}

// --- Windows and macOS: the time of a leftover ------------------------------------------

const LEFTOVER_AGE: Why = Why {
    stands_for: "README, \"When the manifest is placed\": the next run that places the manifest removes a leftover `<manifest>.pending.<id>` \"once it is more than 60 seconds old, by the distance of its modified time from this machine's clock ...; a younger one may be the file of a run that is still writing\". Items: \"Windows and macOS: the modified time of a file another run holds open reads as young\" and \"a back-dated file and one dated ahead on each file system\" (handover/unit-R.md, \"Unproven\").",
    system: "a date read back is not the date set (the message says how far off), or a file just made and still open reads as old: the file system of the temporary folder does not keep or show a modified time as `old_enough` (src/placing.rs) assumes.",
    runner: "the dates read back as set, and a young leftover is gone or an old one stays after a full green run: `clear_leftovers` (src/placing.rs).",
    test: "the machine stood still for most of a minute between the dating and the run, so that a file dated 15 seconds back became old: run it once more alone.",
};

fn a_young_leftover_that_another_process_holds_open_is_left() {
    let p = Project::new(&THREE);
    let left = leftover(&p, 2);
    // As `write_whole` of a live run has it: made, written, still open.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&left)
        .expect("make the file");
    file.write_all(OLDER.as_bytes()).expect("write the file");
    LEFTOVER_AGE.holds(age(&left) < Duration::from_secs(30), || {
        format!(
            "a file just made, written and still open reads as {:?} from the clock by its name",
            age(&left)
        )
    });
    LEFTOVER_AGE.ran(&p.run("manifest", &[]), 0, &[]);
    LEFTOVER_AGE.same(
        "the files of the features folder after a full run, the other process still writing",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
            "run-manifest.ndjson.pending.11111111-2222-4333-8444-000000000002".to_string(),
        ],
    );
    file.write_all(b"more").expect("write on");
    drop(file);
    LEFTOVER_AGE.same(
        "the file the other process wrote",
        fs::read_to_string(&left).unwrap_or_else(|e| format!("<{e}>")),
        format!("{OLDER}more"),
    );
}

fn a_leftover_dated_back_or_ahead_is_cleared_and_a_young_one_stays() {
    let p = Project::new(&THREE);
    // Seconds from now: an hour either way is old, 15 seconds either way young.
    let staged = [(3, -3600_i64), (4, 3600), (5, -15), (6, 15)];
    for (number, secs) in staged {
        let left = leftover(&p, number);
        fs::write(&left, OLDER).expect("make a leftover");
        let (set, read) = (dated(&left, secs), modified(&left));
        let off = read.duration_since(set).unwrap_or_else(|e| e.duration());
        // The coarsest file system, FAT, keeps a time to 2 seconds.
        LEFTOVER_AGE.holds(off <= Duration::from_secs(2), || {
            format!("a file dated {secs} seconds from now reads as dated {off:?} away from that")
        });
    }
    LEFTOVER_AGE.ran(&p.run("manifest", &[]), 0, &[]);
    LEFTOVER_AGE.same(
        "the files of the features folder after a full run",
        names_in(&p.dir.join("features")),
        vec![
            "counter.feature".to_string(),
            "run-manifest.ndjson".to_string(),
            "run-manifest.ndjson.pending.11111111-2222-4333-8444-000000000005".to_string(),
            "run-manifest.ndjson.pending.11111111-2222-4333-8444-000000000006".to_string(),
        ],
    );
}

// --- macOS: a working folder that cannot be read ---------------------------------------

/// The case "a working folder that cannot be read" of tests/supervised-copy.rs
/// is for Linux only. Windows lets nobody remove a working folder.
fn a_working_folder_that_cannot_be_read() {
    let why = Why {
        stands_for: "README, the table of names, `copy-start-failed`: the second process \"reached `run()` in another working folder than the first, or cannot read its own\". Item: \"What CI must show\" of handover/unit-R2.md (\"whether the unreadable-folder case, run on Linux only, holds there\").",
        system: "the line names a folder: this system still gives a working folder its name when it has been removed, and resolves it.",
        runner: "a green run, a scenario's name in the output, or another line: `in_the_first_folder` (src/supervise.rs).",
        test: "the output shows a panic of the fixture (`remove the working folder`, `change the folder`): the folder was not removed.",
    };
    let p = Project::new(&THREE);
    let text = p.read("features/counter.feature");
    for folder in ["sub/sub", "sub/features"] {
        fs::create_dir_all(p.dir.join(folder)).expect("make a folder further down");
    }
    p.write("sub/features/counter.feature", &text);
    let ran = p.run("moves-relative moves-gone", &[]);
    let said = ran.said();
    why.holds(
        ran.code == Some(101)
            && ran.stdout.is_empty()
            && said.len() == 1
            && said[0].starts_with("error[copy-start-failed]: ")
            && said[0].contains(" could not start the run: the working folder cannot be read: "),
        || {
            format!(
                "the run is not refused for a working folder that cannot be read: exit status {:?}, said {said:?}, standard output:\n{}",
                ran.code, ran.stdout
            )
        },
    );
}

// --- macOS: the working folder reached through a link (`/tmp`) ---------------------------

const THROUGH_A_LINK: Why = Why {
    stands_for: "README, \"A supervised run\": a `main` \"must change it to a folder that does not depend on the working folder\", and then both processes are in one folder; the comment of `absolute_beside` (src/lib.rs): a path given absolute can lead into the working folder by \"a link on the way\", and \"is written as `cwd` is\". Items: 460 of handover/unit-EF.md (\"macOS: `/tmp` is a link there; the paths are resolved before they are compared, not run\"), \"What CI must show\" of unit-R2.md (\"`/tmp` as a link\").",
    system: "the run is red before any scenario with an error that names a path under the link: the system gave the child another working folder than the one asked for and reached through the link.",
    runner: "a place that climbs to the root and down again (`../../private/tmp/...`), a manifest row that is not `counter.feature`, a manifest that is not in the project, or `copy-start-failed` for a `main` that moved by an absolute path: the two processes of a run compare folders as text where one is the link's name and the other the resolved one.",
    test: "the message says the folder is no link on this machine and the case still ran, or the evidence shows a working folder that does not begin with the link.",
};

/// A project under a folder that is a link (`/tmp` on macOS), and its folder by
/// the resolved name. None, said, where the folder is no link.
fn under_the_link(link: &Path) -> Option<(Project, PathBuf)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let real = fs::canonicalize(link).unwrap_or_else(|_| link.to_path_buf());
    if real == link {
        not_staged(format!("{} is no link on this machine", link.display()));
        return None;
    }
    let name = format!(
        "gct-platform-proofs-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let p = project_at(&link.join(&name), &THREE);
    Some((p, real.join(name).join("project")))
}

const TMP: &str = "/tmp";

fn under_the_link_tmp_by_relative_paths() {
    if let Some((p, _)) = under_the_link(Path::new(TMP)) {
        by_relative_paths(&THROUGH_A_LINK, &p, &p.dir);
    }
}

fn under_the_link_tmp_by_the_links_name() {
    if let Some((p, _)) = under_the_link(Path::new(TMP)) {
        by_absolute_paths(&THROUGH_A_LINK, &p, &p.dir, &p.dir);
    }
}

fn under_the_link_tmp_by_the_resolved_name() {
    if let Some((p, real)) = under_the_link(Path::new(TMP)) {
        by_absolute_paths(&THROUGH_A_LINK, &p, &p.dir, &real);
    }
}

fn under_the_link_tmp_a_main_moves_into_the_project() {
    if let Some((p, _)) = under_the_link(Path::new(TMP)) {
        by_a_main_that_moves(&THROUGH_A_LINK, &p, &above(&p), &p.dir);
    }
}

// --- Windows and macOS: a volume that ignores letter case --------------------------------

const OTHER_CASE: Why = Why {
    stands_for: "README, \"A supervised run\": a `main` \"must change it to a folder that does not depend on the working folder\", and then both processes are in one folder; the comment of `absolute_beside` (src/lib.rs): a path given absolute that leads into the working folder by another name \"is written as `cwd` is\". Items: 2.2 of handover/unit-D.md (\"a folder given in other letter case ... prints another place\"), \"What CI must show\" of unit-R2.md (\"a volume that ignores case\").",
    system: "the run is red before any scenario with an error that names the folder in capitals: the volume did not take the other spelling for a working folder though it took it for a file.",
    runner: "a place that climbs (`../PROJECT/features/...`) or holds a whole path, rows that are not `counter.feature`, or `copy-start-failed` for a `main` that moved by an absolute path: two spellings of one folder are compared as text, and `fs::canonicalize` gave each back as it was spelled (Linux does so on a volume that ignores case, and there this case is red).",
    test: "the line `SEEN` and the evidence show one spelling both for the working folder and in the folder variable: then nothing was asked.",
};

/// A project in the folder `project`, and that folder spelled `PROJECT`. None,
/// said, where these are two folders.
fn spelled_otherwise() -> Option<(Project, PathBuf)> {
    let p = Project::new(&THREE);
    let other = p.dir.with_file_name("PROJECT");
    if !other.join("Cargo.toml").exists() {
        not_staged(format!(
            "the volume of {} keeps `project` and `PROJECT` apart",
            p.dir.display()
        ));
        return None;
    }
    Some((p, other))
}

fn on_a_volume_that_ignores_case_the_working_folder_in_capitals() {
    if let Some((p, other)) = spelled_otherwise() {
        by_relative_paths(&OTHER_CASE, &p, &other);
    }
}

fn on_a_volume_that_ignores_case_the_paths_in_capitals() {
    if let Some((p, other)) = spelled_otherwise() {
        by_absolute_paths(&OTHER_CASE, &p, &p.dir, &other);
    }
}

fn on_a_volume_that_ignores_case_the_paths_as_on_disk() {
    if let Some((p, other)) = spelled_otherwise() {
        by_absolute_paths(&OTHER_CASE, &p, &other, &p.dir);
    }
}

fn on_a_volume_that_ignores_case_a_main_moves_into_the_project() {
    if let Some((p, other)) = spelled_otherwise() {
        by_a_main_that_moves(&OTHER_CASE, &p, &above(&p), &other);
    }
}

// --- main ----------------------------------------------------------------------------

/// The systems a case is for. Linux is not one of the first three: what those
/// cases ask is proved there by the targets the release was built with. The
/// few that no other target asks anywhere are for every system.
#[derive(Clone, Copy)]
enum On {
    Windows,
    MacOs,
    Both,
    Every,
}

fn asked_here(on: On) -> bool {
    match on {
        On::Windows => cfg!(windows),
        On::MacOs => cfg!(target_os = "macos"),
        On::Both => cfg!(any(windows, target_os = "macos")),
        On::Every => true,
    }
}

fn main() {
    fixture_main();
    child_mode();
    evidence::on_panic();
    let only = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let cases: Vec<(&str, On, fn())> = vec![
        (
            "relative to a drive: a run places its manifest",
            On::Windows,
            relative_to_a_drive_a_run_places_its_manifest,
        ),
        (
            "relative to a drive: places are short",
            On::Windows,
            relative_to_a_drive_places_are_short,
        ),
        (
            "relative to a drive: paths are resolved once",
            On::Windows,
            relative_to_a_drive_paths_are_resolved_once,
        ),
        (
            "relative to a drive: a main that moves so is refused",
            On::Windows,
            a_main_that_moves_relative_to_a_drive_is_refused,
        ),
        (
            "a main that moves to a resolved relative path is refused",
            On::Windows,
            a_main_that_moves_to_a_resolved_relative_path_is_refused,
        ),
        (
            "in the verbatim form: the paths are taken and places are short",
            On::Windows,
            in_the_verbatim_form_the_paths_are_taken_and_places_are_short,
        ),
        (
            "in the verbatim form: a main moves into the project",
            On::Windows,
            in_the_verbatim_form_a_main_moves_into_the_project,
        ),
        (
            "in the verbatim form: the temporary folder is taken",
            On::Windows,
            in_the_verbatim_form_the_temporary_folder_is_taken,
        ),
        (
            "through a short name, from the long one",
            On::Windows,
            through_a_short_name_from_the_long_one,
        ),
        (
            "through a long name, from the short one",
            On::Windows,
            through_a_long_name_from_the_short_one,
        ),
        (
            "on another drive: a place is the whole path",
            On::Windows,
            on_another_drive_a_place_is_the_whole_path,
        ),
        (
            "relative to another drive: a place is the whole path",
            On::Windows,
            relative_to_another_drive_a_place_is_the_whole_path,
        ),
        (
            "on another drive: a row is the whole path",
            On::Windows,
            on_another_drive_a_row_is_the_whole_path,
        ),
        (
            "on a mapped drive: relative paths",
            On::Windows,
            on_a_mapped_drive_by_relative_paths,
        ),
        (
            "on a mapped drive: the folder's own name",
            On::Windows,
            on_a_mapped_drive_by_the_folders_own_name,
        ),
        (
            "on a mapped drive: a main moves into the project",
            On::Windows,
            on_a_mapped_drive_a_main_moves_into_the_project,
        ),
        (
            "on a share: relative paths",
            On::Windows,
            on_a_share_by_relative_paths,
        ),
        (
            "on a share: a main moves into the project",
            On::Windows,
            on_a_share_a_main_moves_into_the_project,
        ),
        (
            "a run that never waits is shown with its end and its lines",
            On::Every,
            a_run_that_never_waits_is_shown_with_its_end_and_its_lines,
        ),
        (
            "a run that ends before its step is shown with its end and its lines",
            On::Every,
            a_run_that_ends_before_its_step_is_shown_with_its_end_and_its_lines,
        ),
        (
            "a manifest held open with sharing is replaced",
            On::Windows,
            a_manifest_held_open_with_sharing_is_replaced,
        ),
        (
            "a manifest held without sharing for a moment is waited for",
            On::Windows,
            a_manifest_held_without_sharing_for_a_moment_is_waited_for,
        ),
        (
            "a manifest held without sharing for good makes the run red",
            On::Windows,
            a_manifest_held_without_sharing_for_good_makes_the_run_red,
        ),
        (
            "a manifest held with sharing of reading and writing only",
            On::Windows,
            a_manifest_held_with_sharing_of_reading_and_writing_only,
        ),
        (
            "a pending file held against removal is a fault of its own",
            On::Windows,
            a_pending_file_held_against_removal_is_a_fault_of_its_own,
        ),
        (
            "a pending file held with sharing is removed",
            On::Windows,
            a_pending_file_held_with_sharing_is_removed,
        ),
        (
            "a leftover in use is left to its run",
            On::Windows,
            a_leftover_in_use_is_left_to_its_run,
        ),
        (
            "a killed copy ends the run with code 1",
            On::Windows,
            a_killed_copy_ends_the_run_with_code_1,
        ),
        (
            "a killed supervisor leaves the record to the next run",
            On::Windows,
            a_killed_supervisor_leaves_the_record_to_the_next_run,
        ),
        (
            "a manifest path that is not Unicode is placed as given",
            On::Windows,
            a_manifest_path_that_is_not_unicode_is_placed_as_given,
        ),
        (
            "two variables that differ in letter case only",
            On::Windows,
            two_variables_that_differ_in_letter_case_only,
        ),
        (
            "the linter prints a path with a backslash as typed",
            On::Windows,
            the_linter_prints_a_path_with_a_backslash_as_typed,
        ),
        (
            "every feature file of the checkout ends its lines with a line feed",
            On::Windows,
            every_feature_file_of_the_checkout_ends_its_lines_with_a_line_feed,
        ),
        (
            "a refusal during another panic aborts and the run is red",
            On::Every,
            a_refusal_during_another_panic_aborts_and_the_run_is_red,
        ),
        (
            "a foreign pending file beside a linked manifest's target has a short place",
            On::Both,
            a_foreign_pending_file_beside_a_linked_manifests_target_has_a_short_place,
        ),
        (
            "a manifest that is a dangling link is placed at its target",
            On::Both,
            a_manifest_that_is_a_dangling_link_is_placed_at_its_target,
        ),
        (
            "a manifest behind a long chain of links is placed at its end",
            On::Windows,
            a_manifest_behind_a_long_chain_of_links_is_placed_at_its_end,
        ),
        (
            "a temporary folder that is a link",
            On::Windows,
            a_temporary_folder_that_is_a_link,
        ),
        (
            "a young leftover that another process holds open is left",
            On::Both,
            a_young_leftover_that_another_process_holds_open_is_left,
        ),
        (
            "a leftover dated back or ahead is cleared and a young one stays",
            On::Both,
            a_leftover_dated_back_or_ahead_is_cleared_and_a_young_one_stays,
        ),
        (
            "a working folder that cannot be read",
            On::MacOs,
            a_working_folder_that_cannot_be_read,
        ),
        (
            "under the link /tmp: relative paths",
            On::MacOs,
            under_the_link_tmp_by_relative_paths,
        ),
        (
            "under the link /tmp: the link's name",
            On::MacOs,
            under_the_link_tmp_by_the_links_name,
        ),
        (
            "under the link /tmp: the resolved name",
            On::MacOs,
            under_the_link_tmp_by_the_resolved_name,
        ),
        (
            "under the link /tmp: a main moves into the project",
            On::MacOs,
            under_the_link_tmp_a_main_moves_into_the_project,
        ),
        (
            "on a volume that ignores case: the working folder in capitals",
            On::Both,
            on_a_volume_that_ignores_case_the_working_folder_in_capitals,
        ),
        (
            "on a volume that ignores case: the paths in capitals",
            On::Both,
            on_a_volume_that_ignores_case_the_paths_in_capitals,
        ),
        (
            "on a volume that ignores case: the paths as on disk",
            On::Both,
            on_a_volume_that_ignores_case_the_paths_as_on_disk,
        ),
        (
            "on a volume that ignores case: a main moves into the project",
            On::Both,
            on_a_volume_that_ignores_case_a_main_moves_into_the_project,
        ),
    ];
    let system = std::env::consts::OS;
    let (mut named, mut ok, mut failed, mut not_asked) = (0, 0, 0, 0);
    let mut unstaged = Vec::new();
    for (name, on, case) in cases {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        named += 1;
        if !asked_here(on) {
            not_asked += 1;
            continue;
        }
        evidence::begin();
        NOT_STAGED.with(|n| n.borrow_mut().take());
        match catch_unwind(case) {
            Ok(()) => match NOT_STAGED.with(|n| n.borrow_mut().take()) {
                None => {
                    ok += 1;
                    println!("platform-proofs: {name} ok");
                }
                Some(why) => {
                    println!("platform-proofs: {name} COULD NOT BE STAGED on this machine: {why}");
                    unstaged.push(name);
                }
            },
            Err(_) => {
                failed += 1;
                // `FAILED ` and then the name: `named` in tools/ci/run-targets.sh
                // takes the line by it into the table of a CI run.
                println!("platform-proofs: FAILED {name}");
            }
        }
    }
    if named == 0 {
        println!("platform-proofs: no case has that name");
        exit(101);
    }
    // One line, the last: the table of a CI run shows it for every system.
    println!(
        "platform-proofs: {ok} ok, {failed} FAILED, {} could not be staged on this machine, {not_asked} not asked on {system} (they are for Windows or macOS)",
        unstaged.len()
    );
    if failed > 0 {
        exit(101);
    }
}
