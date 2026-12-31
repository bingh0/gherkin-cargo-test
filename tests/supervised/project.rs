// A project made for a proof of the supervised copy, and its runs: this binary
// again, started in the project's folder as the project's test target. Shared
// by tests/supervised-copy.rs, tests/features-0.13.rs, tests/host-needs.rs and
// tests/platform-proofs.rs. Each has the module `evidence`, which remembers
// every run for the message of a case that fails.

// Each of them uses a part of it.
#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{exit, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Barrier, OnceLock};
use std::time::{Duration, Instant};

use gherkin_cargo_test::{Features, StepRegistry};

use crate::evidence::{self, Child, Command};

/// The child's mode.
pub const CHILD_VAR: &str = "GCT_SUPERVISED_COPY_CHILD";
pub const PREFIX: &str = "gherkin-cargo-test: ";
pub const DEFINER_TRACE: &str = "definer.log";
pub const MANIFEST: &str = "features/run-manifest.ndjson";
pub const BESIDE: &str = "account.ndjson";
pub const PENDING: &str = "features/run-manifest.ndjson.pending";
pub const OLDER: &str = "{\"run-manifest\":1}\n{\"file\":\"old.feature\",\"title\":\"an earlier run\",\"status\":\"passed\"}\n";

// --- The child: a project's test target ----------------------------------------

/// The one definition: `it does "<action>"`.
pub fn steps<W: 'static>(reg: &mut StepRegistry<W>) {
    // Where `main` moves, a definer leaves a trace in the folder it runs in.
    if std::env::var(CHILD_VAR).is_ok_and(|mode| mode.contains("moves-")) {
        fs::write(DEFINER_TRACE, "").expect("leave a trace");
    }
    reg.define(r#"^it does "([^"]*)"$"#, |_, args, _| act(&args[0]));
    if std::env::var(CHILD_VAR).is_ok_and(|mode| mode.contains("unused")) {
        reg.define_exact("a sentence no scenario says", |_, _, _| {});
    }
}

pub fn act(action: &str) {
    let (verb, rest) = action.split_once(' ').unwrap_or((action, ""));
    match verb {
        "nothing" => {}
        "fail" => panic!("it fails"),
        "fail-lines" => panic!("it fails\nthe second line of the failure"),
        // Long enough for a thread of `main` to act while the scenario runs.
        // It says when it is over, so that a line can be seen to come after.
        "doze" => {
            std::thread::sleep(Duration::from_millis(rest.parse().expect("a time")));
            eprintln!("dozed");
        }
        // A second call of `run()`, from a step.
        "again" => again(),
        "exit" => exit(rest.parse().expect("an exit code")),
        // Two scenarios that run at once; the one that names a code ends the
        // process, the other waits for it.
        "meet" => {
            static MEET: OnceLock<Barrier> = OnceLock::new();
            MEET.get_or_init(|| Barrier::new(2)).wait();
            match rest {
                "" => std::thread::sleep(Duration::from_secs(60)),
                code => exit(code.parse().expect("an exit code")),
            }
        }
        // A thread that outlives its scenario ends the process while a check
        // trial of the runner runs, after the last scenario has ended.
        "later" => {
            let code: i32 = rest.trim_end_matches(" fail").parse().expect("a code");
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(40));
                exit(code)
            });
            assert!(!rest.ends_with(" fail"), "it fails");
        }
        // The pipe of the standard output, which nobody reads yet, is filled,
        // so that the harness is held where it prints next: at this
        // scenario's own outcome, after the scenario has ended and before
        // the next trial starts. A thread ends the process there.
        "stall" => {
            let code: i32 = rest.parse().expect("a code");
            fill_the_standard_output();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                exit(code)
            });
        }
        // A thread that ends the process as soon as the pending file is there:
        // it races the copy's own exit.
        "beat" => {
            let code: i32 = rest.trim_end_matches(" fail").parse().expect("a code");
            std::thread::spawn(move || loop {
                if Path::new(PENDING).exists() {
                    exit(code)
                }
            });
            assert!(!rest.ends_with(" fail"), "it fails");
        }
        "wait" => {
            fs::write("copy.pid.new", std::process::id().to_string()).expect("write the pid");
            fs::rename("copy.pid.new", "copy.pid").expect("name the pid file");
            let began = Instant::now();
            while !Path::new("go-on").exists() {
                assert!(began.elapsed() < Duration::from_secs(60), "never told");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        // Another run started by this step, in the folder `inner`: this very
        // binary, or a copy of it at another path.
        "start" => {
            let exe = std::env::current_exe().expect("own path");
            let exe = match rest {
                "same" => exe,
                "other" => PathBuf::from("other-binary")
                    .canonicalize()
                    .expect("copied"),
                _ => panic!("start what?"),
            };
            let out = Command::new(exe)
                .args(std::env::args_os().skip(1))
                .current_dir("inner")
                .output()
                .expect("start the inner run");
            keep_inner(&out);
        }
        "stdin" => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).expect("read");
            assert_eq!(text, rest);
        }
        "foreign" => fs::write(PENDING, "my own notes").expect("write"),
        // The same while the run's file cannot grow: the report of the
        // refusal cannot be written.
        #[cfg(target_os = "linux")]
        "unreported-refusal" => {
            limit_file_size("0:");
            act("refusal");
            limit_file_size("unlimited:");
        }
        // The same while another thread holds the lock of standard error for
        // good: the line cannot be said.
        #[cfg(target_os = "linux")]
        "locked-refusal" => {
            limit_file_size("0:");
            let (held, holds) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _lock = std::io::stderr().lock();
                held.send(()).expect("say that it is held");
                loop {
                    std::thread::park();
                }
            });
            holds.recv().expect("the lock is held");
            act("refusal");
        }
        // The same where a destructor that the end of the process runs waits
        // for a thread that comes to report.
        #[cfg(target_os = "linux")]
        "joined-refusal" => {
            limit_file_size("0:");
            JOINS.with(|joins| joins.replace(Some(Joins)));
            act("refusal");
        }
        // A refusal the step catches: on record all the same.
        "refusal" => {
            let caught = catch_unwind(AssertUnwindSafe(|| {
                let mut reg: StepRegistry<()> = StepRegistry::new();
                reg.define("half a sentence", |_, _, _| {});
            }));
            assert!(caught.is_err());
        }
        _ => panic!("no action {action}"),
    }
}

/// The soft limit on the size of a file this process writes, which stands for
/// a full disk (the signal that would end the process is ignored by whoever
/// starts it).
#[cfg(target_os = "linux")]
fn limit_file_size(soft: &str) {
    let set = std::process::Command::new("prlimit")
        .arg(format!("--pid={}", std::process::id()))
        .arg(format!("--fsize={soft}"))
        .status()
        .expect("run prlimit");
    assert!(set.success(), "set the limit");
}

/// Fill the pipe of the standard output, whatever it holds on this system: a
/// thread writes one byte at a time, and the pipe is full when a write has
/// not come back for a while. That thread stays in its write for good.
fn fill_the_standard_output() {
    /// More than any pipe holds: somebody reads the output, and the stage
    /// cannot be set.
    const MOST: usize = 4 << 20;
    static WRITTEN: AtomicUsize = AtomicUsize::new(0);
    std::thread::spawn(|| {
        let mut out = std::io::stdout();
        while WRITTEN.load(Ordering::Relaxed) < MOST {
            out.write_all(b".")
                .and_then(|()| out.flush())
                .expect("fill the pipe");
            WRITTEN.fetch_add(1, Ordering::Relaxed);
        }
    });
    let began = Instant::now();
    let (mut seen, mut since) = (0, Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(10));
        let written = WRITTEN.load(Ordering::Relaxed);
        assert!(
            written < MOST && began.elapsed() < Duration::from_secs(60),
            "the standard output never filled: {written} bytes"
        );
        if written != seen {
            (seen, since) = (written, Instant::now());
        } else if written > 0 && since.elapsed() > Duration::from_millis(300) {
            return;
        }
    }
}

pub fn keep_inner(out: &Output) {
    let text = format!(
        "code {:?}\n{}{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    fs::write("inner.txt", text).expect("keep what the inner run said");
}

/// A World whose `default` panics the first time: a panic outside the steps.
#[derive(Default)]
struct Sound;
struct FirstFails;

impl Default for FirstFails {
    fn default() -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        assert!(MADE.fetch_add(1, Ordering::Relaxed) > 0, "no world");
        FirstFails
    }
}

/// A run that `main` starts before its own, told apart from it by nothing but
/// what `change` does to the command.
fn run_first(exe: &Path, change: impl FnOnce(&mut Command)) {
    let mut cmd = Command::new(exe);
    change(&mut cmd);
    keep_inner(&cmd.output().expect("start the run before"));
}

/// Dropped by the main thread's own exit, that is after the copy's last report:
/// it makes the process another program, which ends it with this code. So the
/// copy ends with another code than the one it said, on every try, with no race.
#[cfg(target_os = "linux")]
struct LastWord(String);

#[cfg(target_os = "linux")]
impl Drop for LastWord {
    fn drop(&mut self) {
        use std::os::unix::process::CommandExt;
        let code = format!("exit {}", self.0);
        let e = std::process::Command::new("sh").args(["-c", &code]).exec();
        eprintln!("the last word was not said: {e}");
    }
}

#[cfg(target_os = "linux")]
struct Joins;

#[cfg(target_os = "linux")]
impl Drop for Joins {
    fn drop(&mut self) {
        // Started here, after the loss was found: it comes second, always.
        let _ = std::thread::spawn(|| act("refusal")).join();
    }
}

#[cfg(target_os = "linux")]
thread_local! {
    static JOINS: std::cell::RefCell<Option<Joins>> = const { std::cell::RefCell::new(None) };
}

/// Dropped by the main thread's exit (the mode `late-report`).
#[cfg(target_os = "linux")]
struct TooLate;

#[cfg(target_os = "linux")]
impl Drop for TooLate {
    fn drop(&mut self) {
        limit_file_size("0:");
        std::thread::spawn(|| act("refusal"));
        // Until the run's file is empty, which that thread makes it before it
        // says its line, and then a moment for the line. Bounded, for a runner
        // that empties nothing.
        let started = std::time::Instant::now();
        while !the_run_file_is_empty() && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Whether the run's file, which this copy holds open and whose name is gone,
/// has no bytes.
#[cfg(target_os = "linux")]
fn the_run_file_is_empty() -> bool {
    let open = fs::read_dir("/proc/self/fd")
        .into_iter()
        .flatten()
        .flatten();
    open.map(|entry| entry.path()).any(|path| {
        fs::read_link(&path).is_ok_and(|to| to.to_string_lossy().contains(".run (deleted)"))
            && fs::metadata(&path).is_ok_and(|meta| meta.len() == 0)
    })
}

#[cfg(target_os = "linux")]
thread_local! {
    static TOO_LATE: std::cell::RefCell<Option<TooLate>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(target_os = "linux")]
thread_local! {
    static LAST_WORD: std::cell::RefCell<Option<LastWord>> =
        const { std::cell::RefCell::new(None) };
}

/// The line of `again` that calls `run()`.
pub const AGAIN_LINE: u32 = line!() + 6;

/// A run of the folder `again`: the second call of `run()` where one has been
/// made already in this process.
pub fn again() -> ! {
    let again = Features::new("again");
    again.feature::<Sound>("asked", steps).run()
}

/// A test target of a project: the feature files of `features`, each bound.
pub fn child_mode() {
    let Ok(mode) = std::env::var(CHILD_VAR) else {
        return;
    };
    let mut starts = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("starts.log")
        .expect("log the start");
    starts.write_all(b"start\n").expect("log the start");
    let mut features = Features::new("features");
    // A folder that cannot be listed names no feature: the run finds the fault.
    let mut names: Vec<String> = fs::read_dir("features")
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let path = e.expect("entry").path();
            (path.extension()? == "feature")
                .then(|| path.file_stem().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names.retain(|name| name != "zz-late");
    // This `main` moves away after it has listed: the listing is of the folder
    // it was started in, so it names its one feature by hand, the same in both
    // processes (unit P: a run whose two processes differ is refused).
    if mode.contains("moves-absolute") {
        names = vec!["inner".to_string()];
    }
    for name in &names {
        features = if mode.contains("bad-world") {
            features.feature::<FirstFails>(name, steps)
        } else {
            features.feature::<Sound>(name, steps)
        };
    }
    if mode.contains("definer") {
        features = features.feature("zz-late", |_: &mut StepRegistry<()>| {
            panic!("a definer's own")
        });
    }
    if mode.contains("quits") {
        // In the copy only, while it builds its trials.
        features = features.feature("zz-late", |_: &mut StepRegistry<()>| exit(0));
    }
    if mode.contains("manifest") {
        features = features.manifest(MANIFEST);
    }
    // A manifest beside the feature folder, for a fault of the folder itself.
    if mode.contains("account-beside") {
        features = features.manifest(BESIDE);
    }
    // The roads to a second `run()` in one process.
    if mode.contains("again-check") {
        features = features.need("thing", "the check calls run()", || again());
    }
    if mode.contains("again-load") {
        features = features.feature("zz-late", |_: &mut StepRegistry<()>| again());
    }
    if mode.contains("again-caught") {
        // What the first call panicked with is caught, and `run()` is called
        // again.
        let _ = catch_unwind(AssertUnwindSafe(move || features.run()));
        if mode.contains("swallow") {
            let _: std::thread::Result<()> = catch_unwind(|| again());
            exit(0)
        }
        again()
    }
    if mode.contains("again-while-unwinding") {
        // The first call panics. The panic's hook starts a thread that calls
        // `run()` and gives it time to wait, before the first call unwinds.
        let once = std::sync::Once::new();
        let locked = mode.contains("locked");
        std::panic::set_hook(Box::new(move |_| {
            once.call_once(|| {
                std::thread::spawn(move || {
                    // The waiting call may hold the lock of standard error.
                    let _lock = locked.then(|| std::io::stderr().lock());
                    again()
                });
                std::thread::sleep(Duration::from_millis(500));
            })
        }));
        let _ = catch_unwind(AssertUnwindSafe(move || features.run()));
        loop {
            std::thread::park()
        }
    }
    // A thread that calls `run()` a while after it starts: in both processes,
    // or in the first one only.
    let first_only = mode.contains("again-first-process");
    if mode.contains("again-thread")
        || (first_only && std::env::var_os("GCT_SUPERVISED_RUN").is_none())
    {
        let after = std::env::var("GCT_AGAIN_AFTER").expect("how long after");
        let after = Duration::from_millis(after.parse().expect("a time"));
        std::thread::spawn(move || {
            std::thread::sleep(after);
            again()
        });
    }
    // One `run()`, on a thread that is joined.
    if mode.contains("on-a-thread") {
        std::thread::spawn(|| again())
            .join()
            .expect("it never ends");
    }
    // The unsupervised seam over the folder `again`, and then the one `run()`.
    if mode.contains("seam-then-run") {
        let args = libtest_mimic::Arguments::from_args();
        let first = Features::new("again").feature::<Sound>("asked", steps);
        assert!(!first.__unsupervised_run_with(&args).conclusion.has_failed());
    }
    if mode.contains("orphan") {
        features = features.feature::<Sound>("nobody", steps);
    }
    if mode.contains("need") {
        features = features.need("absent", "no host has it", || false);
    }
    if mode.contains("wip") {
        features = features.wip_scenarios("counter", ["held"]);
    }
    if mode.contains("seam") && !mode.contains("seam-then-run") {
        let args = libtest_mimic::Arguments::from_args();
        let report = features.__unsupervised_run_with(&args);
        for line in report.refusal.iter().chain(&report.note) {
            eprintln!("{line}");
        }
        exit(
            if report.refusal.is_some() || report.conclusion.has_failed() {
                101
            } else {
                0
            },
        );
    }
    // A run that `main` starts before its own, told apart by one variable.
    if mode.contains("before") && std::env::var_os("GCT_BEFORE_INNER").is_none() {
        let out = Command::new(std::env::current_exe().expect("own path"))
            .args(std::env::args_os().skip(1))
            .env("GCT_BEFORE_INNER", "1")
            .current_dir("inner")
            .output()
            .expect("start the run before");
        keep_inner(&out);
    }
    if mode.contains("new-name") {
        std::env::set_var(format!("GCT_NEW_NAME_{}", std::process::id()), "1");
    }
    let own = std::env::current_exe().expect("own path");
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    // The same binary and variables, other arguments.
    if mode.contains("args-first") && !args.iter().any(|a| a == "warmup") {
        run_first(&own, |c| {
            c.args(["warmup", "--list"]);
        });
    }
    // As many arguments, other words.
    if mode.contains("words-first") && !args.iter().any(|a| a == "--list") {
        run_first(&own, |c| {
            c.args(["warmup", "--list"]);
        });
    }
    // As many variables, one of them under another name.
    if mode.contains("name-first") && std::env::var_os("GCT_INSTEAD").is_none() {
        run_first(&own, |c| {
            c.args(&args).env_remove("TEMP").env("GCT_INSTEAD", "1");
        });
    }
    // One variable more, its name another's but for the letter case.
    let small = CHILD_VAR.to_ascii_lowercase();
    if mode.contains("case-first") && std::env::var_os(&small).is_none() {
        run_first(&own, |c| {
            c.args(&args).env(&small, "1");
        });
    }
    // As many variables, one name written in the other letter case.
    if mode.contains("case-instead") && std::env::var_os("temp").is_none() {
        run_first(&own, |c| {
            c.args(&args).env_remove("TEMP").env("temp", "1");
        });
    }
    // The same arguments and variables, another binary.
    if mode.contains("other-first") && own.file_stem() != Some("other-binary".as_ref()) {
        let other = PathBuf::from("other-binary")
            .canonicalize()
            .expect("copied");
        run_first(&other, |c| {
            c.args(&args);
        });
    }
    // A hermetic `main`: it keeps a list of variables and removes the rest.
    if mode.contains("clear-env") {
        // The proof's own stop, so that a runner with no bound ends too.
        if fs::read_to_string("starts.log").map_or(0, |t| t.lines().count()) > 60 {
            exit(77);
        }
        for (name, _) in std::env::vars_os() {
            if ![CHILD_VAR, "PATH", "TMPDIR", "TMP", "TEMP"]
                .iter()
                .any(|keep| name == *keep)
            {
                std::env::remove_var(&name);
            }
        }
    }
    // A `main` that takes a while before it comes to `run()`, in the copy.
    if mode.contains("slow-main") && std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
        wait_for(Path::new("go-on"));
    }
    // The copy's standard output, filled until `GCT_ROOM` bytes are left in a
    // pipe nobody reads yet: the harness blocks at a known line, and a thread
    // ends the process there with 0.
    #[cfg(target_os = "linux")]
    if let Ok(room) = std::env::var("GCT_ROOM") {
        if std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
            let room: usize = room.parse().expect("a room");
            let size = stdout_pipe_size(std::env::var_os("GCT_SMALL_PIPE").is_some());
            let mut out = std::io::stdout();
            out.write_all(&vec![b'.'; size - room])
                .and_then(|()| out.flush())
                .expect("fill the pipe");
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(500));
                exit(0)
            });
        }
    }
    // The copy ends as it said it would, and with the code of `GCT_LAST_WORD`.
    #[cfg(target_os = "linux")]
    if let Ok(code) = std::env::var("GCT_LAST_WORD") {
        if std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
            LAST_WORD.with(|word| *word.borrow_mut() = Some(LastWord(code)));
        }
    }
    #[cfg(unix)]
    if mode.contains("unstartable") {
        use std::os::unix::fs::PermissionsExt;
        let exe = std::env::current_exe().expect("own path");
        fs::set_permissions(exe, fs::Permissions::from_mode(0o600)).expect("chmod");
    }
    // In the copy, a folder stands in place of the run's file: any user's
    // attempt to take the file fails.
    if mode.contains("no-run-file") {
        if let Ok(value) = std::env::var("GCT_SUPERVISED_RUN") {
            let (_, path) = value.split_once(':').expect("a depth and a path");
            fs::remove_file(path).expect("remove the run's file");
            fs::create_dir(path).expect("make a folder of its name");
        }
    }
    // Last before the run: a `main` that changes the working folder, in each
    // process.
    if mode.contains("moves-") {
        move_before_the_run(&mode);
    }
    // In the copy only: see `TooLate`.
    #[cfg(target_os = "linux")]
    if mode.contains("late-report") && std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
        TOO_LATE.with(|late| late.replace(Some(TooLate)));
    }
    // A project hook that prints nothing.
    if mode.contains("quiet-hook") {
        std::panic::set_hook(Box::new(|_| {}));
    }
    // In the copy only, no file may grow: its first report cannot be written.
    #[cfg(target_os = "linux")]
    if mode.contains("no-first-report") && std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
        limit_file_size("0:");
    }
    // A `main` that catches every panic of the run and ends green.
    if mode.contains("swallow") {
        let _: std::thread::Result<()> = catch_unwind(AssertUnwindSafe(move || features.run()));
        exit(0)
    }
    features.run()
}

/// The ways a `main` changes the working folder before `run()`.
fn move_before_the_run(mode: &str) {
    let here = || std::env::current_dir().expect("the working folder");
    let to = if mode.contains("moves-absolute") {
        PathBuf::from(std::env::var_os("GCT_MOVE_TO").expect("where to"))
    } else if mode.contains("moves-relative") {
        PathBuf::from("sub")
    } else if mode.contains("moves-joined") {
        here().join("sub")
    } else if mode.contains("moves-newline") {
        PathBuf::from("a\nb")
    } else if mode.contains("moves-ignored") {
        // A `main` that does not look whether the change worked.
        let _ = std::env::set_current_dir("sub");
        return;
    } else {
        // A folder of this process's own, with the same feature file, so that
        // the run would be green in it.
        let fresh = here().with_file_name(format!("fresh-{}", std::process::id()));
        fs::create_dir_all(fresh.join("features")).expect("a fresh folder");
        fs::copy(
            "features/counter.feature",
            fresh.join("features/counter.feature"),
        )
        .expect("copy the feature file");
        fresh
    };
    std::env::set_current_dir(to).expect("change the folder");
    // In the copy only: the folder it moved to is removed, and cannot be read.
    if mode.contains("moves-gone") && std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
        fs::remove_dir_all(here()).expect("remove the working folder");
    }
}

// --- The project and its runs --------------------------------------------------

pub struct Project {
    /// The project's folder; its parent holds the private temporary folder.
    pub dir: PathBuf,
}

/// A scenario: its title and its action.
pub type Sc<'a> = (&'a str, &'a str);

pub fn feature_text(name: &str, scenarios: &[Sc]) -> String {
    let mut text = format!("Feature: {name}\n");
    for (title, action) in scenarios {
        text.push_str(&format!(
            "\n  Scenario: {title}\n    Given it does \"{action}\"\n"
        ));
    }
    text
}

impl Project {
    pub fn new(scenarios: &[Sc]) -> Project {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "gct-supervised-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("project");
        fs::create_dir_all(dir.join("features")).expect("make the project");
        fs::create_dir_all(root.join("tmp")).expect("make the temporary folder");
        evidence::folder(&root);
        let project = Project { dir };
        project.write("Cargo.toml", "");
        project.write(
            "features/counter.feature",
            &feature_text("The counter", scenarios),
        );
        project
    }

    /// A second feature file, last in order, whose binding check takes a
    /// while and whose one scenario is parked: a moment after the last
    /// scenario in which the runner's own check trials still run.
    pub fn with_a_long_last_check(self) -> Project {
        self.add_a_long_last_check();
        self
    }

    pub fn add_a_long_last_check(&self) {
        let mut text = String::from("Feature: The ledger\n\n  @skip\n  Scenario: parked\n");
        // An optimised build checks some ten times faster, and the thread's
        // sleep in `later` stays the same.
        let steps = if cfg!(debug_assertions) {
            60_000
        } else {
            600_000
        };
        text.push_str(&"    Given it does \"nothing\"\n".repeat(steps));
        self.write("features/ledger.feature", &text);
    }

    /// A folder `inner` with a project of its own.
    pub fn with_inner(self, scenarios: &[Sc]) -> Project {
        fs::create_dir_all(self.dir.join("inner/features")).expect("make inner");
        self.write(
            "inner/features/inner.feature",
            &feature_text("Inner", scenarios),
        );
        self
    }

    pub fn write(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).expect("write a project file");
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.dir.join(name)).unwrap_or_else(|e| format!("<{name}: {e}>"))
    }

    pub fn tmp(&self) -> PathBuf {
        self.dir.with_file_name("tmp")
    }

    pub fn command(&self, mode: &str, args: &[&str]) -> Command {
        self.command_of(&std::env::current_exe().expect("own path"), mode, args)
    }

    pub fn command_of(&self, exe: &Path, mode: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(exe);
        // Nothing inherited that changes what a run does or prints.
        for (k, _) in std::env::vars_os() {
            let name = k.to_string_lossy();
            if [
                "ABDD_",
                "NEXTEST",
                "GITHUB_ACTIONS",
                "CLAUDECODE",
                "CLICOLOR",
                "NO_COLOR",
                "GCT_",
                "RUST_BACKTRACE",
            ]
            .iter()
            .any(|p| name.starts_with(p))
            {
                cmd.env_remove(&k);
            }
        }
        cmd.args(args)
            .current_dir(&self.dir)
            .env(CHILD_VAR, mode)
            .stdin(Stdio::null());
        // The run's temporary folder, on each operating system.
        for name in ["TMPDIR", "TMP", "TEMP"] {
            cmd.env(name, self.tmp());
        }
        cmd
    }

    pub fn run(&self, mode: &str, args: &[&str]) -> Ran {
        Ran::of(self.command(mode, args).output().expect("start a run"))
    }

    /// A run whose output nobody reads until the run has ended: the stage of
    /// the action `stall`.
    pub fn unread(&self, cmd: &mut Command) -> Ran {
        let child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start a run");
        let mut ran = Ran::of(child.wait_then_read().expect("read the run"));
        // What filled the pipe.
        ran.stdout = ran.stdout.trim_end_matches('.').to_string();
        ran
    }

    /// Every file under the project's folder, with its text.
    pub fn files(&self) -> Vec<(String, String)> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
            for entry in fs::read_dir(dir).expect("list") {
                let path = entry.expect("entry").path();
                if path.is_dir() {
                    walk(&path, base, out);
                } else {
                    let name = path.strip_prefix(base).unwrap().to_string_lossy();
                    let text = fs::read(&path).expect("read");
                    out.push((
                        name.replace('\\', "/"),
                        String::from_utf8_lossy(&text).into_owned(),
                    ));
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.dir, &self.dir, &mut out);
        // The child's own log.
        out.retain(|(name, _)| name != "starts.log" && name != "copy.pid" && name != "go-on");
        out.sort();
        out
    }

    /// The names left in the temporary folder.
    pub fn left_in_tmp(&self) -> Vec<String> {
        fs::read_dir(self.tmp())
            .expect("list the temporary folder")
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        evidence::gone(self.dir.parent().unwrap());
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(self.dir.parent().unwrap());
        }
    }
}

pub struct Ran {
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    pub fn of(out: Output) -> Ran {
        #[cfg(unix)]
        let signal = std::os::unix::process::ExitStatusExt::signal(&out.status);
        #[cfg(not(unix))]
        let signal = None;
        Ran {
            code: out.status.code(),
            signal,
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// The lines the runner printed on its own.
    pub fn said(&self) -> Vec<&str> {
        self.stderr
            .lines()
            .chain(self.stdout.lines())
            .filter_map(|l| l.strip_prefix(PREFIX))
            .collect()
    }

    /// A run of the unsupervised seam without the line of its call, which is
    /// said once: what is left compares with a run of `run()`.
    #[track_caller]
    pub fn without_the_seams_line(mut self) -> Ran {
        let line = format!("{PREFIX}{}\n", unsupervised("__unsupervised_run_with"));
        assert_eq!(self.stderr.matches(&line).count(), 1, "{}", self.stderr);
        self.stderr = self.stderr.replace(&line, "");
        self
    }

    #[track_caller]
    pub fn is(&self, code: i32, said: &[&str]) {
        assert_eq!(
            (self.code, self.said()),
            (Some(code), said.to_vec()),
            "stdout:\n{}\nstderr:\n{}",
            self.stdout,
            self.stderr
        );
    }
}

/// What a call of one of the two unsupervised functions says, without the
/// prefix.
pub fn unsupervised(function: &str) -> String {
    format!("{function} was called: this part of the run is not supervised. Nothing judges how it ends, and it places no manifest. Only run() gives a verdict.")
}

/// How many bytes the pipe of standard output holds, asked of the system: it is
/// not always 65536. Once the pipes of one user hold as many pages as
/// `/proc/sys/fs/pipe-user-pages-soft` allows, Linux gives a new pipe a small
/// buffer (pipe(7)), and a fill of a fixed size then never returns. With
/// `small`, the pipe is first shrunk to 8192 bytes, and the size is said on the
/// standard error for the case that asked to see. Panics, and so never guesses,
/// if a call fails or the answer is not a pipe's size.
#[cfg(target_os = "linux")]
fn stdout_pipe_size(small: bool) -> usize {
    use std::ffi::c_int;
    // The one foreign call of these tests: the standard library links the C
    // library on Linux, and has no call of its own for a pipe's size.
    extern "C" {
        fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    }
    const F_SETPIPE_SZ: c_int = 1031;
    const F_GETPIPE_SZ: c_int = 1032;
    if small {
        // SAFETY: takes and returns integers only; no memory is passed.
        let set = unsafe { fcntl(1, F_SETPIPE_SZ, 8192 as c_int) };
        // Not 8192 where a page is larger: the case would prove nothing.
        assert_eq!(
            set,
            8192,
            "shrink the pipe of standard output: {}",
            std::io::Error::last_os_error()
        );
    }
    // SAFETY: as above.
    let got = unsafe { fcntl(1, F_GETPIPE_SZ) };
    let size = usize::try_from(got).unwrap_or_else(|_| {
        panic!(
            "no size for the pipe of standard output: {}",
            std::io::Error::last_os_error()
        )
    });
    assert!(
        size >= 4096 && size.is_power_of_two(),
        "not the size of a pipe: {size}"
    );
    if small {
        eprintln!("the staged pipe holds {size} bytes");
    }
    size
}

/// A run whose copy fills the pipe of its standard output until `room` bytes
/// are left, and ends with 0 where the harness then blocks. The fill is taken
/// from the size the system gives for that pipe, whatever it is, and nobody
/// reads the pipe before the run has ended, so no load on the machine lets the
/// harness go on past the room.
#[cfg(target_os = "linux")]
pub fn blocked_at(p: &Project, mut cmd: Command, room: usize) -> Ran {
    let mut ran = p.unread(cmd.env("GCT_ROOM", room.to_string()));
    ran.stdout = ran.stdout.trim_start_matches('.').to_string();
    ran
}

/// The same with no room at all: the harness is held before its first line,
/// so no trial has run and nothing is listed.
#[cfg(target_os = "linux")]
pub fn blocked_at_once(p: &Project, cmd: Command) -> Ran {
    let ran = blocked_at(p, cmd, 0);
    assert_eq!(ran.stdout, "", "not held before its first line");
    ran
}

/// Run a binary this process has just copied. A child another thread is
/// starting at that moment can hold the copy's write handle until it runs, and
/// the system then calls the file busy: try again.
pub fn run_fresh(cmd: &mut Command) -> Ran {
    let began = Instant::now();
    loop {
        match cmd.output() {
            Err(e)
                if e.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && began.elapsed() < Duration::from_secs(20) =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            out => return Ran::of(out.expect("start the copied binary")),
        }
    }
}

pub fn early(what: &str) -> String {
    format!("error[early-exit]: the process ended early, with code 0, {what}. The run is red. Remove the exit call, or let the step fail.")
}

/// The line of the forms of `early-exit` with no scenario running: it ends
/// without the words about a step.
pub fn early_short(what: &str) -> String {
    format!("error[early-exit]: the process ended early, with code 0, {what}. The run is red. Remove the exit call.")
}

/// The two clauses of those forms, approved by the owner on 2026-12-25 with
/// that ending.
pub const BEFORE_EVERY_SCENARIO: &str = "before every scenario had run";
pub const BEFORE_EVERY_CHECK: &str = "before every check of the runner had run";

pub fn stopped(how: &str, with: &str) -> String {
    format!("error[copy-stopped]: the supervised copy {how} before it finished. The run is red{with}. Code of the test program may have ended the process (main, a definer, the check of a need, or a step), or something outside stopped it, such as a job's time limit. Find which: the output above may show it.")
}

pub const UNPLACED: &str = "error[unplaced-manifest]: the run ended before its manifest features/run-manifest.ndjson was placed. Where a manifest was asked for and none is placed, the run cannot be green. Let the process end by itself after the last scenario.";
pub const FOREIGN: &str = "features/run-manifest.ndjson.pending: error[foreign-pending-file]: this file has the name of the manifest's pending file and does not carry the runner's mark, so the runner does not touch it and writes no manifest. Move or remove it.";

pub fn rows(rows: &[(&str, &str)]) -> String {
    let mut text = String::from("{\"run-manifest\":1}\n");
    for (title, status) in rows {
        text.push_str(&format!(
            "{{\"file\":\"counter.feature\",\"title\":\"{title}\",\"status\":\"{status}\"}}\n"
        ));
    }
    text
}

/// The run id in the mark of the pending file, checked in its place.
pub fn pending_run_id(project: &Project) -> String {
    let text = project.read(PENDING);
    text.strip_prefix("{\"run-manifest-pending\":1,\"run\":\"")
        .and_then(|t| t.get(..36))
        .unwrap_or_else(|| panic!("no mark: {text}"))
        .to_string()
}

/// Wait for a file the child writes.
pub fn wait_for(path: &Path) -> String {
    let began = Instant::now();
    loop {
        if let Ok(text) = fs::read_to_string(path) {
            return text;
        }
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "never came: {path:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A run held in a step, with the process id of its copy.
#[track_caller]
pub fn held(project: &Project, cmd: &mut Command) -> (Child, String) {
    match held_or_ended(project, cmd) {
        Ok(held) => held,
        Err(seen) => panic!("{seen}"),
    }
}

/// The same, or what the run was seen to do instead. A run that ended before
/// its step is read here, so that what it said is in the message and in the
/// evidence: no other run may show it again.
pub fn held_or_ended(project: &Project, cmd: &mut Command) -> Result<(Child, String), String> {
    let pid = project.dir.join("copy.pid");
    let _ = fs::remove_file(&pid);
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start a run");
    let began = Instant::now();
    loop {
        if let Ok(pid) = fs::read_to_string(&pid) {
            return Ok((child, pid));
        }
        if child.try_wait().expect("ask for the run").is_some() {
            let ran = Ran::of(child.wait_with_output().expect("read the run"));
            return Err(format!(
                "the run ended before it came to its step: exit status {:?}, said {:?}",
                ran.code,
                ran.said()
            ));
        }
        if began.elapsed() >= Duration::from_secs(60) {
            return Err(format!(
                "the run never came to its step in 60 s and has not ended, so its output is not shown: no {pid:?}"
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(unix)]
pub fn kill(signal: &str, target: &str) {
    let done = Command::new("kill")
        .args(["-s", signal, "--", target])
        .status()
        .expect("run kill");
    assert!(done.success(), "kill -s {signal} {target}");
}
/// One trial at a time, in the order of the file.
pub const IN_ORDER: [&str; 2] = ["--test-threads", "1"];

/// Run until the thread's exit came while the last check trial ran. Taken
/// again: a try in which a loaded machine let the copy finish first, which
/// shows nothing; and one in which the exit came while the exiting scenario
/// still ran (the thread's sleep is 40 ms, and a loaded machine can hold the
/// scenario's thread for longer), which shows the case of "an exit with 0
/// while scenarios run".
pub fn until_the_exit_came_first(p: &Project, mode: &str, manifest: Option<&str>) -> Ran {
    for _ in 0..10 {
        if let Some(text) = manifest {
            p.write(MANIFEST, text);
        }
        let ran = p.run(mode, &IN_ORDER);
        if !ran.stdout.contains("test result: ") && !came_while_running(&ran) {
            return ran;
        }
    }
    panic!("in ten tries the exit never came after the last scenario and before the copy's end");
}

/// Run until the exit of the action `stall` came where the stage wants it:
/// after the scenario `title` of "The counter" had ended, with the harness
/// held at that scenario's outcome, so that no later trial had started. Taken
/// again: a try in which the pipe was not full yet when the scenario ended (a
/// loaded machine can hold the thread that fills it), so that the harness went
/// on; and a try in which the exit came before the scenario's end was
/// reported (the thread's sleep is 200 ms, and a loaded machine can hold the
/// scenario's thread for longer), which shows the case of "an exit with 0
/// while scenarios run".
pub fn until_the_exit_came_after(p: &Project, title: &str, cmd: impl Fn() -> Command) -> Ran {
    // The line of a trial that has no outcome yet: `test <name> ... `, the
    // name behind the column of the kinds and padded to the longest.
    let name = format!("The counter :: {title}");
    let open = |last: &str| {
        let line = last.trim_end().strip_suffix(" ...")?;
        Some(last.starts_with("test ") && line.trim_end().ends_with(&name))
    };
    for _ in 0..10 {
        let ran = p.unread(&mut cmd());
        // With more than one thread the harness prints a trial's line only
        // with its outcome: held at the first one, it has printed none.
        let none = !ran.stdout.lines().any(|line| line.starts_with("test "));
        let held = none || ran.stdout.lines().last().and_then(open) == Some(true);
        if held && !came_while_running(&ran) {
            return ran;
        }
    }
    panic!("in ten tries the exit never came at the outcome of \"{title}\"");
}

/// The exit came while a scenario ran: the line says so.
fn came_while_running(ran: &Ran) -> bool {
    ran.said().iter().any(|l| l.contains(" was running. "))
}
