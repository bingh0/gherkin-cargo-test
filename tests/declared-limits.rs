// What the README declares that this runner does not see, or does in place of
// a refusal that only the JavaScript runner prints ("What the JavaScript
// runner has alone", "Known limits"). Each case expects exactly what the
// runner does today. It passes while the limit exists. When a later release
// closes the limit the case turns red, and that is the signal to remove the
// sentence from the README.
//
// Every case is a run in a child process: this binary again, started in a
// folder of its own outside the repository, as cargo starts a project's test
// target.

use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::{exit, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gherkin_cargo_test::{Features, StepRegistry};
use libtest_mimic::{Arguments, Trial};

#[path = "evidence/evidence.rs"]
mod evidence;

use evidence::Command;

const CHILD_VAR: &str = "GCT_DECLARED_LIMITS_CHILD";
const PREFIX: &str = "gherkin-cargo-test: ";
const MANIFEST: &str = "features/run-manifest.ndjson";
const PENDING: &str = "features/run-manifest.ndjson.pending";
const FOREIGN: &str = "another program's file\n";

// --- The child: a project's test target ----------------------------------------

#[derive(Default)]
struct World;

const NOTHING: &str = "nothing happens";
const OUTLIVES: &str = "a step starts a thread that outlives the run";
const PANICS: &str = "a step starts a thread that panics and does not join it";
const CATCHES: &str = "a step defines a loose pattern and catches the refusal";
const FAILS: &str = "a step fails";
const CATCHES_ANOTHER: &str = "a step defines another loose pattern and catches the refusal";
const OWN_RUN_FAILS: &str = "a step runs a failing run of its own";
const EXITS: &str = "a step ends the process with 0";
const EXPECTS: &str = "a step joins a thread and expects its panic";
const OWN_CATCH: &str = "a thread catches its own panic and goes on";
const SERVES: &str = "a step starts a server beside a job it does not wait for";
const FAILS_LATE: &str = "a step fails after a while";
const ASKS: &str = "a step asks for a limit";
const HOOK_MARK: &str = "the project's hook saw a panic";

/// The step code of a case: only the sentences its feature file holds, since
/// the runner refuses a definition that no scenario uses.
fn steps(reg: &mut StepRegistry<World>) {
    let text = fs::read_to_string("features/limits.feature").expect("the feature file");
    if text.contains(NOTHING) {
        reg.define_exact(NOTHING, |_, _, _| {});
    }
    // A thread that is still running when the last scenario ends.
    if text.contains(OUTLIVES) {
        reg.define_exact(OUTLIVES, |_, _, _| {
            std::thread::spawn(|| std::thread::sleep(Duration::from_secs(60)));
        });
    }
    // A panic on a thread that the step does not join. The step waits until
    // the thread has ended, so the panic is over before the scenario is.
    if text.contains(PANICS) {
        reg.define_exact(PANICS, |_, _, _| {
            static OVER: AtomicBool = AtomicBool::new(false);
            struct Mark;
            impl Drop for Mark {
                fn drop(&mut self) {
                    OVER.store(true, Ordering::SeqCst);
                }
            }
            std::thread::spawn(|| {
                let _mark = Mark;
                panic!("a panic on a thread nobody joined");
            });
            while !OVER.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
    }
    // Two correct scenarios in which a thread panics.
    if text.contains(EXPECTS) {
        reg.define_exact(EXPECTS, |_, _, _| {
            assert!(std::thread::spawn(|| panic!("expected")).join().is_err());
        });
    }
    if text.contains(OWN_CATCH) {
        reg.define_exact(OWN_CATCH, |_, _, _| {
            let worker = std::thread::spawn(|| {
                assert!(catch_unwind(|| panic!("caught at home")).is_err());
            });
            worker.join().expect("the thread went on");
        });
    }
    // A thread that waits for work until the process ends, which is correct,
    // beside one still in a job, which is not waited for.
    if text.contains(SERVES) {
        reg.define_exact(SERVES, |_, _, _| {
            let (work, server) = std::sync::mpsc::channel::<()>();
            std::thread::spawn(move || server.recv());
            std::mem::forget(work);
            std::thread::spawn(|| std::thread::sleep(Duration::from_secs(60)));
            #[cfg(target_os = "linux")]
            eprintln!(
                "tasks alive: {}",
                fs::read_dir("/proc/self/task").expect("the tasks").count()
            );
        });
    }
    if text.contains(ASKS) {
        reg.define_exact(ASKS, |_, _, _| {
            gherkin_cargo_test::harness::patience(Duration::from_secs(1));
        });
    }
    // It says that it has started, and fails long after: time for a thread of
    // the supervising process to end that process.
    if text.contains(FAILS_LATE) {
        reg.define_exact(FAILS_LATE, |_, _, _| {
            fs::write("step-started", "").expect("write the mark");
            std::thread::sleep(Duration::from_secs(2));
            panic!("a step that fails late");
        });
    }
    if text.contains(EXITS) {
        reg.define_exact(EXITS, |_, _, _| exit(0));
    }
    if text.contains(FAILS) {
        reg.define_exact(FAILS, |_, _, _| panic!("a step that fails"));
    }
    if text.contains(OWN_RUN_FAILS) {
        reg.define_exact(OWN_RUN_FAILS, |_, _, _| a_failing_run_of_its_own());
    }
    if text.contains(CATCHES_ANOTHER) {
        reg.define_exact(CATCHES_ANOTHER, |_, _, _| {
            let caught = catch_unwind(|| {
                let mut own: StepRegistry<World> = StepRegistry::new();
                own.define("another part of a sentence", |_, _, _| {});
            });
            assert!(caught.is_err(), "the loose pattern is refused");
        });
    }
    // A refusal raised by a registry that the step makes, and caught there.
    if text.contains(CATCHES) {
        reg.define_exact(CATCHES, |_, _, _| {
            let caught = catch_unwind(AssertUnwindSafe(|| {
                let mut own: StepRegistry<World> = StepRegistry::new();
                own.define("a part of a sentence", |_, _, _| {});
            }));
            assert!(caught.is_err(), "the loose pattern is refused");
        });
    }
}

/// A `__unsupervised_run_with` over a folder of its own whose one scenario fails, on purpose,
/// as a proof of a helper does.
fn a_failing_run_of_its_own() {
    let args = Arguments::from_iter(["t", "--test-threads=1"]);
    let report = Features::new("inner")
        .feature("inner", |r: &mut StepRegistry<World>| {
            r.define_exact("it is wrong", |_, _, _| panic!("wrong on purpose"));
        })
        .__unsupervised_run_with(&args);
    assert!(report.conclusion.has_failed(), "the inner scenario fails");
}

/// The code before the run raises a refusal and catches it.
fn catch_before_the_run() {
    let caught = catch_unwind(|| {
        let mut own: StepRegistry<World> = StepRegistry::new();
        own.define("a part of a sentence", |_, _, _| {});
    });
    assert!(caught.is_err(), "the loose pattern is refused");
}

/// `main` takes a value for its steps from the working folder, then moves by
/// an absolute path, before `run()`.
fn takes_a_value_then_moves() -> ! {
    let value = fs::read_to_string("value.txt").expect("the value");
    let to = PathBuf::from(std::env::var_os("GCT_MOVE_TO").expect("where to"));
    let package = to.parent().expect("the package").to_path_buf();
    std::env::set_current_dir(to).expect("change the folder");
    Features::new(package.join("features"))
        .feature("limits", move |r: &mut StepRegistry<World>| {
            r.define_exact("the value is the other folder's", move |_, _, _| {
                assert_eq!(value, "other");
            });
        })
        .manifest(package.join(MANIFEST))
        .run()
}

fn loose(reg: &mut StepRegistry<World>) {
    reg.define("a part of a sentence", |_, _, _| {});
}

fn unknown_flag(reg: &mut StepRegistry<World>) {
    reg.define("(?y)^nothing happens$", |_, _, _| {});
}

/// A World whose `drop` panics where a step armed it.
#[derive(Default)]
struct DropFails(bool);

impl Drop for DropFails {
    fn drop(&mut self) {
        assert!(!self.0, "no drop");
    }
}

/// A World whose `default` panics the first time it is made.
struct FirstFails;

impl Default for FirstFails {
    fn default() -> Self {
        static MADE: AtomicBool = AtomicBool::new(false);
        assert!(MADE.swap(true, Ordering::SeqCst), "no world");
        FirstFails
    }
}

/// A project whose definer for `limits` writes `zz.feature` anew, with `tag`
/// on its scenario, and whose host lacks the need `net`.
fn mending(tag: &'static str) -> Features {
    Features::new("features")
        .feature("limits", move |reg: &mut StepRegistry<World>| {
            fs::write(
                "features/zz.feature",
                format!("Feature: Mended\n{tag}{}", scenario("late", NOTHING)),
            )
            .expect("mend the file");
            reg.define_exact(NOTHING, |_, _, _| {});
        })
        .feature("zz", |reg: &mut StepRegistry<World>| {
            reg.define_exact(NOTHING, |_, _, _| {});
        })
        .need("net", "These scenarios need a network.", || false)
}

/// A definer whose thread holds the standard output from before the run has
/// counted its tests, so that the harness waits at its first line and no trial
/// starts, and ends the process with 0 after `wait`.
fn exits_before_the_first_trial(wait: Duration) -> impl Fn(&mut StepRegistry<World>) {
    move |reg| {
        steps(reg);
        let (held, holds) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _output = std::io::stdout().lock();
            held.send(()).expect("the definer waits");
            std::thread::sleep(wait);
            exit(0)
        });
        holds.recv().expect("the output is held");
    }
}

fn child(case: &str) -> ! {
    let features = || Features::new("features").feature("limits", steps);
    if let Some(ms) = case.strip_prefix("exits-before-the-first-trial-") {
        let wait = Duration::from_millis(ms.parse().expect("milliseconds"));
        Features::new("features")
            .feature("limits", exits_before_the_first_trial(wait))
            .run()
    }
    match case {
        "run" => features().run(),
        // A hook of the project's own that only prints a mark.
        "marks" => {
            std::panic::set_hook(Box::new(|_| eprintln!("{HOOK_MARK}")));
            features().run()
        }
        // A thread that `main` left in the supervising process ends it with 0.
        "exit-beside" => {
            if std::env::var_os("GCT_SUPERVISED_RUN").is_none() {
                std::thread::spawn(|| {
                    while !std::path::Path::new("step-started").exists() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    exit(0)
                });
            }
            features().run()
        }
        "mend-every" => mending("").every_need_met().run(),
        "mend-all" => mending("  @needs:net\n").run(),
        "manifest" => features().manifest(MANIFEST).run(),
        "manifest-bad-world" => Features::new("features")
            .feature("limits", |reg: &mut StepRegistry<FirstFails>| {
                reg.define_exact(NOTHING, |_, _, _| {});
                reg.define_exact(FAILS, |_, _, _| panic!("a step that fails"));
            })
            .manifest(MANIFEST)
            .run(),
        "manifest-bad-drop" => Features::new("features")
            .feature("limits", |reg: &mut StepRegistry<DropFails>| {
                reg.define_exact(NOTHING, |ctx, _, _| ctx.world.0 = true);
                reg.define_exact(FAILS, |_, _, _| panic!("a step that fails"));
            })
            .manifest(MANIFEST)
            .run(),
        "manifest-unmet" => features()
            .need("box", "These scenarios need a box.", || false)
            .manifest(MANIFEST)
            .run(),
        // `main` catches what leaves `run()` and goes on.
        "main-goes-on" => {
            let caught = catch_unwind(AssertUnwindSafe(|| {
                features().run();
            }));
            eprintln!("main went on: caught={}", caught.is_err());
            exit(0)
        }
        "held" => features().wip_scenarios("limits", ["held one"]).run(),
        "run-with" => {
            let report = features().__unsupervised_run_with(&Arguments::from_args());
            println!(
                "run_with: failed={} refusal={}",
                report.conclusion.num_failed,
                report.refusal.is_some()
            );
            exit(0)
        }
        "run-with-twice" => {
            let first = features().__unsupervised_run_with(&Arguments::from_args());
            println!("first: failed={}", first.conclusion.num_failed);
            let second = Features::new("inner").__unsupervised_run_with(&Arguments::from_args());
            println!("second: failed={}", second.conclusion.num_failed);
            exit(0)
        }
        // The tests run by the caller itself, all of them.
        "own-run" => {
            let trials = features().__unsupervised_build_trials();
            libtest_mimic::run(&Arguments::from_args(), trials).exit()
        }
        "leave-out" => {
            let trials: Vec<Trial> = features()
                .__unsupervised_build_trials()
                .into_iter()
                .filter(|t| !t.name().contains("left out"))
                .collect();
            libtest_mimic::run(&Arguments::from_args(), trials).exit()
        }
        "late-definition" => {
            let mut reg: StepRegistry<World> = StepRegistry::new();
            reg.define("^first$", |_, _, _| {});
            let looked_up = reg.find("first").is_some();
            reg.define("^second$", |_, _, _| {});
            println!(
                "registry: looked up={looked_up} defined after={}",
                reg.find("second").is_some()
            );
            exit(0)
        }
        "caught-before-run" => {
            catch_before_the_run();
            features().run()
        }
        "own-run-fails-before-run" => {
            a_failing_run_of_its_own();
            catch_before_the_run();
            features().run()
        }
        "takes-a-value-then-moves" => takes_a_value_then_moves(),
        // A `main` that runs one folder after another.
        "loop-over-folders" => {
            #[allow(clippy::never_loop, unreachable_code)]
            for dir in ["features", "other"] {
                Features::new(dir).feature("limits", steps).run();
            }
            exit(0)
        }
        // The seam over a failed scenario, and the report is not read.
        "unread-report" => {
            features().__unsupervised_run_with(&Arguments::from_args());
            exit(0)
        }
        // A setting that is good in the first process and bad in the second:
        // `main` gives a variable that is there another value, or the settings
        // file changes between the two.
        "value-changed-in-copy" | "file-changed-in-copy" => {
            let copy = std::env::var_os("GCT_SUPERVISED_RUN").is_some();
            if case == "value-changed-in-copy" {
                std::env::set_var("ABDD_TIME_SCALE", if copy { "never" } else { "1" });
            } else {
                let file = std::env::current_dir()
                    .expect("the folder")
                    .join("settings");
                let scale = if copy { "never" } else { "1" };
                fs::write(&file, format!("ABDD_TIME_SCALE={scale}\n")).expect("write it");
                std::env::set_var("ABDD_MACHINE_ENV", file);
            }
            features().run()
        }
        // A variable under a new name: the second process takes itself for a
        // run of its own, and reads the settings first.
        "name-added-in-copy" | "bad-in-both" => {
            if case == "bad-in-both" || std::env::var_os("GCT_SUPERVISED_RUN").is_some() {
                std::env::set_var("ABDD_TIME_SCALE", "never");
            }
            features().run()
        }
        // As cargo-nextest sets it, in both processes.
        "manifest-under-nextest" => {
            std::env::set_var("NEXTEST", "1");
            features().manifest(MANIFEST).run()
        }
        "main-catches" => {
            let caught = catch_unwind(|| {
                Features::new("features").feature("limits", loose).run();
            });
            println!("main: caught={}", caught.is_err());
            exit(0)
        }
        "unknown-flag" => Features::new("features")
            .feature("limits", unknown_flag)
            .run(),
        other => panic!("which case is {other}?"),
    }
}

// --- The parent: one run of the child, in a folder of its own ------------------

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    dir: PathBuf,
}

impl Ran {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }

    /// The lines the runner printed on its own.
    fn said(&self) -> Vec<String> {
        self.all()
            .lines()
            .filter_map(|l| l.strip_prefix(PREFIX))
            .map(str::to_string)
            .collect()
    }

    #[track_caller]
    fn ends(&self, code: i32) {
        assert_eq!(self.code, Some(code), "the exit status:\n{}", self.all());
    }

    #[track_caller]
    fn names_no_refusal(&self) {
        assert!(
            !self.all().contains("error["),
            "no named refusal:\n{}",
            self.all()
        );
    }
}

impl Drop for Ran {
    fn drop(&mut self) {
        evidence::gone(&self.dir);
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

/// The project's folder of the case `name`.
fn folder_of(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("gct-declared-limits-{}-{name}", std::process::id()))
}

/// Run the child `mode` over one feature file with these scenario lines, as
/// cargo would run a project's test target.
fn run(name: &str, mode: &str, scenarios: &str, args: &[&str]) -> Ran {
    let dir = folder_of(name);
    let _ = fs::remove_dir_all(&dir);
    evidence::folder(&dir);
    fs::create_dir_all(dir.join("features")).expect("make the project");
    fs::write(
        dir.join("features/limits.feature"),
        format!("Feature: Limits\n{scenarios}"),
    )
    .expect("write the feature");
    #[cfg(unix)]
    if name == "lock-link" {
        std::os::unix::fs::symlink("user@host.1", dir.join("features/.#limits.feature"))
            .expect("make the lock link");
    }
    // A file named with a label, which no definer is bound to.
    if name == "labelled-file" {
        fs::write(
            dir.join("features/[skip] Limits.feature"),
            "Feature: Another\n  Scenario: a\n    Then a sentence nobody defines\n",
        )
        .expect("write the labelled file");
    }
    // A second file, which does not parse.
    if ["later", "early", "not-early"].contains(&name) {
        fs::write(
            dir.join("features/broken.feature"),
            "Feature: Broken\n  Scenario: broken\n    Given x\n    \"\"\"\n",
        )
        .expect("write the broken feature");
    }
    // A file of another program under the manifest's pending name.
    if name.starts_with("foreign-") {
        fs::write(dir.join(PENDING), FOREIGN).expect("write the foreign file");
    }
    // A file that does not parse until the definer of the file before it
    // writes it anew.
    if name.starts_with("mend-") {
        fs::write(dir.join("features/zz.feature"), "no feature here\n")
            .expect("write the file to mend");
    }
    // The second folder of `loop-over-folders`, with a broken scenario.
    if name == "loop" {
        fs::create_dir(dir.join("other")).expect("make the second folder");
        fs::write(
            dir.join("other/limits.feature"),
            format!("Feature: Other\n{}", scenario("never run", FAILS)),
        )
        .expect("write the second folder");
    }
    // The folder of `a_failing_run_of_its_own`.
    fs::create_dir(dir.join("inner")).expect("make the inner folder");
    fs::write(
        dir.join("inner/inner.feature"),
        "Feature: Inner\n  Scenario: wrong\n    Then it is wrong\n",
    )
    .expect("write the inner feature");
    // Where `takes-a-value-then-moves` goes: `inner`, with another value.
    if mode == "takes-a-value-then-moves" {
        fs::write(dir.join("value.txt"), "package").expect("write the value");
        fs::write(dir.join("inner/value.txt"), "other").expect("write the value");
    }
    let mut cmd = Command::new(std::env::current_exe().expect("own path"));
    // Nothing inherited that changes what a run does or prints.
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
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
        .any(|p| k.starts_with(p))
            || k == "TERM"
        {
            cmd.env_remove(k.as_ref());
        }
    }
    // A standard output that takes nothing: the harness panics at its first line.
    #[cfg(target_os = "linux")]
    if mode == "main-goes-on" {
        cmd.stdout(fs::File::create("/dev/full").expect("open the full device"));
    }
    let out = cmd
        .args(["--test-threads", "1"])
        .args(args)
        .current_dir(&dir)
        .env(CHILD_VAR, mode)
        .env("GCT_MOVE_TO", dir.join("inner"))
        .stdin(Stdio::null())
        .output()
        .expect("start the child");
    Ran {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        dir,
    }
}

fn scenario(title: &str, step: &str) -> String {
    format!("  Scenario: {title}\n    Then {step}\n")
}

/// The README holds these words, however its lines are broken.
#[track_caller]
fn the_readme_says(words: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let text = fs::read_to_string(path).expect("the README");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains(words), "the README does not say: {words}");
}

// --- The cases -----------------------------------------------------------------

/// README, "Known limits", An early end: a report that the first process cannot
/// read. Only the sentence: the fault is not staged here; the judgement over it
/// is held by a unit test of the supervisor.
fn the_readme_says_what_a_report_that_cannot_be_read_is() {
    the_readme_says(
        "what that process did is not judged: the run is red (`copy-report-failed`, with the \
         second process's code when that is not 0) and no manifest is placed",
    );
}

/// README, "Named refusals" and "Known limits", Refusals: the two names that
/// keep the second process's own code, in both places that list them. Only the
/// sentences: the code kept is held by a unit test of the supervisor.
fn the_readme_names_both_lines_that_keep_the_copys_code() {
    for owner in ["copy's", "second process's"] {
        the_readme_says(&format!(
            "with exit status 101 (`copy-stopped`, and `copy-report-failed` where the first \
             process cannot read the report, keep the {owner} own code when that is not 0)"
        ));
    }
}

/// README, "Known limits", Threads; D23. The JavaScript runner's
/// `pending-timer` has this as its nearest Rust form.
fn a_thread_still_running_at_the_end_is_not_seen() {
    let ran = run(
        "alive",
        "manifest",
        &scenario(
            "work left behind",
            "a step starts a thread that outlives the run",
        ),
        &[],
    );
    ran.ends(0);
    ran.names_no_refusal();
    assert_eq!(ran.said(), Vec::<String>::new(), "{}", ran.all());
    assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
    let manifest = fs::read_to_string(ran.dir.join(MANIFEST)).expect("a manifest is placed");
    assert!(
        manifest.contains(r#""title":"work left behind","status":"passed""#),
        "{manifest}"
    );
}

/// README, "Known limits", Threads; D23. The JavaScript runner's
/// `failure-outside-step` and `unreported-worker` have this as their Rust form.
fn a_panic_on_a_thread_nobody_joined_is_not_seen() {
    let ran = run(
        "panic",
        "manifest",
        &scenario(
            "a crash nobody waited for",
            "a step starts a thread that panics and does not join it",
        ),
        &[],
    );
    assert!(
        ran.stderr.contains("a panic on a thread nobody joined"),
        "the thread did panic:\n{}",
        ran.all()
    );
    ran.ends(0);
    ran.names_no_refusal();
    assert_eq!(ran.said(), Vec::<String>::new(), "{}", ran.all());
    assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
    let manifest = fs::read_to_string(ran.dir.join(MANIFEST)).expect("a manifest is placed");
    assert!(
        manifest.contains(r#""title":"a crash nobody waited for","status":"passed""#),
        "{manifest}"
    );
}

/// README, "Known limits", Threads; D115, kept as a test: why no hook and no
/// count of threads judges a thread. A panic hook sees the panic of two correct
/// scenarios, so a runner that judged by one would turn both red.
fn a_hook_sees_the_panics_of_two_correct_scenarios() {
    for (name, step) in [("expects", EXPECTS), ("own-catch", OWN_CATCH)] {
        let ran = run(name, "marks", &scenario("correct", step), &[]);
        ran.ends(0);
        ran.names_no_refusal();
        assert!(ran.stderr.contains(HOOK_MARK), "{}", ran.all());
        assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
    }
}

/// README, "Known limits", An early end: nothing watches the supervising
/// process. Its own thread ends it with 0, and the copy, which goes on and
/// reports a red, is not judged.
fn a_thread_of_the_supervising_process_can_end_it_green() {
    let ran = run("beside", "exit-beside", &scenario("late", FAILS_LATE), &[]);
    ran.ends(0);
    assert!(
        ran.stdout.contains("test result: FAILED. "),
        "{}",
        ran.all()
    );
}

/// README, "Known limits", Names: a FILE whose name begins with a label is not
/// refused. The test of its check and a parked scenario are listed under one
/// name (the repair is 0.14's).
fn a_file_named_with_a_label_can_share_a_test_name() {
    let title = "step definitions are complete and unambiguous";
    let ran = run(
        "labelled-file",
        "run",
        &format!("  @skip\n{}", scenario(title, NOTHING)),
        &["--list"],
    );
    ran.ends(0);
    ran.names_no_refusal();
    let name = format!("[skip] Limits :: {title}: test");
    assert_eq!(
        ran.stdout.lines().filter(|l| l.ends_with(&name)).count(),
        2,
        "{}",
        ran.all()
    );
}

/// The same, for a thread that still runs: a server that waits for ever and an
/// unfinished job are both only threads that are alive at the end.
fn a_server_thread_beside_an_unfinished_job_is_green() {
    let ran = run("serves", "marks", &scenario("serving", SERVES), &[]);
    ran.ends(0);
    ran.names_no_refusal();
    assert!(!ran.stderr.contains(HOOK_MARK), "{}", ran.all());
    assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
    // Linux alone lists a process's tasks: the step's own thread, the server
    // and the job at least, and the count does not say which is which.
    #[cfg(target_os = "linux")]
    {
        let tasks: usize = ran
            .stderr
            .lines()
            .find_map(|l| l.strip_prefix("tasks alive: "))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no count:\n{}", ran.all()));
        assert!(tasks >= 3, "{tasks}");
    }
}

/// README, "What the JavaScript runner has alone": a scenario that the test
/// file skips itself (`untagged-skip` there). This pins the unsupervised seam,
/// not a public limit: no manifest is placed there.
fn a_test_file_that_leaves_tests_out_is_not_judged() {
    let scenarios = format!(
        "{}{}",
        scenario("kept", NOTHING),
        scenario("left out", NOTHING)
    );
    let ran = run("leave-out", "leave-out", &scenarios, &[]);
    ran.ends(0);
    ran.names_no_refusal();
    assert!(ran.stdout.contains("Limits :: kept"), "{}", ran.stdout);
    assert!(!ran.stdout.contains("left out"), "{}", ran.stdout);
    assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
    let left: Vec<_> = fs::read_dir(ran.dir.join("features"))
        .expect("the feature folder")
        .map(|e| e.expect("an entry").file_name())
        .collect();
    assert_eq!(left, ["limits.feature"], "no manifest, no pending file");
}

/// README, "Known limits": a call of `run()` that would have come after the
/// first run ended is never made, so a loop over folders runs the first one.
fn a_loop_over_folders_runs_the_first_folder_only() {
    let ran = run("loop", "loop-over-folders", &scenario("one", NOTHING), &[]);
    ran.ends(0);
    ran.names_no_refusal();
    assert!(ran.stdout.contains("Limits :: one"), "{}", ran.stdout);
    assert!(!ran.all().contains("never run"), "{}", ran.all());
}

/// This pins the unsupervised seam, not a public limit: it is why the two
/// functions are hidden and behind a feature. A failed scenario under
/// `__unsupervised_run_with` whose report nobody reads ends with 0.
fn the_seam_is_green_over_a_failed_scenario_when_the_report_is_not_read() {
    let ran = run("unread", "unread-report", &scenario("one", FAILS), &[]);
    ran.ends(0);
    assert!(
        ran.stdout.contains("test result: FAILED. "),
        "{}",
        ran.stdout
    );
}

/// README, "What the JavaScript runner has alone": a step defined after
/// matching began (`late-definition` there).
fn a_registry_used_alone_accepts_a_definition_after_a_lookup() {
    let ran = run("late", "late-definition", &scenario("one", NOTHING), &[]);
    ran.ends(0);
    ran.names_no_refusal();
    assert!(
        ran.stdout
            .contains("registry: looked up=true defined after=true"),
        "{}",
        ran.all()
    );
}

/// README, "What the JavaScript runner has alone": a refusal at a definition
/// ends the target with 101 also when `main` catches the panic.
fn a_refusal_at_a_definition_ends_the_target_also_when_main_catches_it() {
    let ran = run(
        "main-catches",
        "main-catches",
        &scenario("one", NOTHING),
        &[],
    );
    ran.ends(101);
    assert!(
        ran.stderr.contains("error[whole-sentence]: "),
        "{}",
        ran.all()
    );
    assert!(
        !ran.stdout.contains("main: caught="),
        "main did not go on:\n{}",
        ran.all()
    );
    assert!(
        !ran.stdout.contains("running "),
        "no test started:\n{}",
        ran.stdout
    );
}

/// This pins the unsupervised seam, not a public limit: under
/// `__unsupervised_run_with` a refusal that a step
/// raises and catches leaves the report green.
fn run_with_is_green_over_a_refusal_that_a_step_caught() {
    let ran = run(
        "run-with",
        "run-with",
        &scenario(
            "a registry in a step",
            "a step defines a loose pattern and catches the refusal",
        ),
        &[],
    );
    assert!(
        ran.stderr.contains("error[whole-sentence]: "),
        "{}",
        ran.all()
    );
    ran.ends(0);
    assert!(
        ran.stdout.contains("run_with: failed=0 refusal=false"),
        "{}",
        ran.all()
    );
}

/// This pins the unsupervised seam, not a public limit: the tests of
/// `__unsupervised_build_trials`, run by the caller, are green over the same
/// refusal.
fn tests_the_caller_runs_are_green_over_a_refusal_that_a_step_caught() {
    let ran = run(
        "own-run",
        "own-run",
        &scenario("a registry in a step", CATCHES),
        &[],
    );
    assert!(
        ran.stderr.contains("error[whole-sentence]: "),
        "{}",
        ran.all()
    );
    ran.ends(0);
    assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
}

/// The refusal that the step of `CATCHES` and the case `caught-before-run`
/// raise, as a line of the runner's own says it, without the prefix and the
/// place.
const CAUGHT: &str = "error[whole-sentence]: the pattern a part of a sentence is not written";

/// The lines of the runner's own that carry the refusal.
fn said_refusals(ran: &Ran) -> Vec<String> {
    let mut said = ran.said();
    said.retain(|l| l.contains(CAUGHT));
    said
}

/// The same under `run()` is red, after "test result: ok", and the refusal is
/// said at the end, once, though two scenarios raised and caught it.
fn run_says_a_refusal_that_a_step_caught_at_the_end() {
    let scenarios = format!(
        "{}{}",
        scenario("a registry in a step", CATCHES),
        scenario("the same again", CATCHES)
    );
    for args in [&[][..], &["the same again"][..]] {
        let ran = run("run-caught", "run", &scenarios, args);
        ran.ends(101);
        assert!(ran.stdout.contains("test result: ok. "), "{}", ran.stdout);
        let said = ran.said();
        assert_eq!(said.len(), 1, "one line of the runner:\n{}", ran.all());
        assert_eq!(said_refusals(&ran), said, "{}", ran.all());
    }
}

/// Where a trial failed the run already ends with a named failure, and the
/// refusal is not said again: it stands in the output of the step's own panic,
/// or in the failing trial's message.
fn a_run_with_a_failed_trial_adds_no_line_for_a_caught_refusal() {
    let scenarios = format!(
        "{}{}",
        scenario("a registry in a step", CATCHES),
        scenario("one that fails", FAILS)
    );
    let ran = run("caught-and-failed", "run", &scenarios, &[]);
    ran.ends(101);
    assert!(
        ran.stdout.contains("test result: FAILED. "),
        "{}",
        ran.stdout
    );
    assert_eq!(said_refusals(&ran), Vec::<String>::new(), "{}", ran.all());
}

/// A refusal caught by the code before `run()` is said too: no trial runs.
fn run_says_a_refusal_that_was_caught_before_it() {
    let ran = run(
        "caught-before-run",
        "caught-before-run",
        &scenario("one", NOTHING),
        &[],
    );
    ran.ends(101);
    assert!(!ran.stdout.contains("running "), "{}", ran.stdout);
    assert_eq!(ran.said().len(), 1, "{}", ran.all());
    assert_eq!(said_refusals(&ran), ran.said(), "{}", ran.all());
}

/// Two refusals with different words are both said, in the order they were put
/// on record.
fn run_says_two_caught_refusals_in_their_order() {
    let scenarios = format!(
        "{}{}",
        scenario("one", CATCHES),
        scenario("two", CATCHES_ANOTHER)
    );
    let ran = run("two-caught", "run", &scenarios, &[]);
    ran.ends(101);
    let said = ran.said();
    assert_eq!(said.len(), 2, "two lines of the runner:\n{}", ran.all());
    assert!(said[0].contains(CAUGHT), "{}", ran.all());
    assert!(
        said[1].contains("the pattern another part of a sentence is not written"),
        "{}",
        ran.all()
    );
}

/// A trial that failed in another run of the process does not hold the text:
/// the refusal is said at the end.
fn a_failed_trial_of_another_run_does_not_silence_the_refusal() {
    let in_a_step = format!(
        "{}{}",
        scenario("a run of its own", OWN_RUN_FAILS),
        scenario("a registry in a step", CATCHES)
    );
    for (name, mode, scenarios) in [
        ("inner-step", "run", in_a_step),
        (
            "inner-main",
            "own-run-fails-before-run",
            scenario("one", NOTHING),
        ),
    ] {
        let ran = run(name, mode, &scenarios, &[]);
        ran.ends(101);
        assert!(ran.all().contains("wrong on purpose"), "{}", ran.all());
        assert_eq!(said_refusals(&ran).len(), 1, "{}", ran.all());
    }
}

/// README, "A supervised run": the two processes compare the feature files,
/// the manifest's place and the names given, and no value held by a step. A
/// value that `main` took for its steps from the working folder before it
/// moved is taken from the new folder in the copy, and nothing is refused.
fn a_value_for_the_steps_taken_before_a_move_is_not_seen() {
    let other = scenario("the value", "the value is the other folder's");
    let ran = run("moves", "takes-a-value-then-moves", &other, &[]);
    ran.ends(0);
    ran.names_no_refusal();
    assert!(ran.stdout.contains("Limits :: the value"), "{}", ran.all());
}

/// README, "Known limits": an editor's lock link beside an unsaved feature
/// file has a feature file's name and cannot be read, so a run of a part of
/// the folder is red too.
#[cfg(unix)]
fn an_editors_lock_link_turns_a_filtered_run_red() {
    let ran = run("lock-link", "run", &scenario("good", NOTHING), &["good"]);
    ran.ends(101);
    assert!(ran.stdout.contains("Limits :: good"), "{}", ran.all());
    let said = ran.said();
    assert_eq!(said.len(), 1, "{}", ran.all());
    assert!(
        said[0].starts_with("cannot read features/.#limits.feature: "),
        "{}",
        said[0]
    );
}

/// README, "Faults of a file or of the folder": where the run ends early and
/// the selection left the file's check out, the fault is not said.
fn an_early_end_says_that_and_not_the_fault_of_a_file() {
    // The same folder and selection with a step that returns: the fault is said.
    let ran = run("not-early", "run", &scenario("good", NOTHING), &["good"]);
    ran.ends(101);
    assert!(ran.all().contains("broken.feature"), "{}", ran.all());
    let ran = run("early", "run", &scenario("good", EXITS), &["good"]);
    ran.ends(101);
    // The line follows the harness's own on stdout.
    assert!(ran.all().contains("error[early-exit]"), "{}", ran.all());
    assert!(!ran.all().contains("broken.feature"), "{}", ran.all());
}

/// README, "Feature files": a definer that rewrites a file which did not parse,
/// between the runner's two readings of it, leaves `host-lacks-need` and
/// `all-unmet` unsaid, and the run is green.
fn a_definer_that_mends_a_file_leaves_a_refusal_of_needs_unsaid() {
    let tagged = format!("  @needs:net\n{}", scenario("good", NOTHING));
    for mode in ["mend-every", "mend-all"] {
        let ran = run(mode, mode, &tagged, &[]);
        ran.ends(0);
        assert!(
            ran.said().iter().any(|l| l.contains("unmet: ")),
            "{}",
            ran.all()
        );
        ran.names_no_refusal();
        assert!(!ran.all().contains("zz.feature:2"), "{}", ran.all());
    }
}

/// The unsupervised seam: a fault of a folder or a file is on the process's
/// record, so a later call in the same process, over a sound folder too, is
/// stopped, by an unwind that prints nothing.
fn the_seam_stops_a_later_run_after_a_broken_file_without_a_line() {
    let ran = run("later", "run-with-twice", &scenario("good", NOTHING), &[]);
    ran.ends(101);
    assert!(ran.stdout.contains("first: failed=1"), "{}", ran.all());
    assert!(!ran.stdout.contains("second: "), "{}", ran.all());
    assert!(!ran.all().contains("panicked at"), "{}", ran.all());
}

/// README, "When the manifest is placed": a scenario whose World's `default`
/// panics has no row, and the manifest is withheld without a line, also where
/// another scenario has a `failed` row.
fn a_world_that_panics_withholds_the_manifest_without_a_line() {
    let both = scenario("no world", NOTHING) + &scenario("fails", FAILS);
    let ran = run("bad-world", "manifest-bad-world", &both, &[]);
    ran.ends(101);
    assert!(ran.stdout.contains("2 failed"), "{}", ran.all());
    assert!(!ran.dir.join(MANIFEST).exists(), "{}", ran.all());
    assert!(!ran.all().contains("was withheld"), "{}", ran.all());
}

/// README, "Known limits": a World whose `drop` panics after the steps passed
/// fails the test of a scenario whose row already reads `passed`. When this
/// turns red the limit is closed: remove the sentence from the README.
fn a_world_whose_drop_panics_leaves_a_passed_row() {
    let both = scenario("no drop", NOTHING) + &scenario("fails", FAILS);
    let ran = run("bad-drop", "manifest-bad-drop", &both, &[]);
    ran.ends(101);
    assert!(ran.stdout.contains("2 failed"), "{}", ran.all());
    let manifest = std::fs::read_to_string(ran.dir.join(MANIFEST)).expect("a manifest");
    assert!(
        manifest.contains(r#""title":"no drop","status":"passed""#),
        "{manifest}"
    );
}

/// README, "What the JavaScript runner has alone": the regex engine has no
/// flag that makes a match depend on an earlier one (`stateful-flag` there).
/// A flag it does not know is an invalid pattern, in the words of 0.12.0, and
/// has no name.
fn an_unknown_flag_is_an_invalid_pattern_with_no_name() {
    let ran = run("flag", "unknown-flag", &scenario("one", NOTHING), &[]);
    ran.ends(101);
    ran.names_no_refusal();
    assert!(
        ran.stderr
            .contains(r#"invalid step pattern "(?y)^nothing happens$""#),
        "{}",
        ran.all()
    );
    assert!(
        !ran.stdout.contains("running "),
        "no test started:\n{}",
        ran.stdout
    );
}

/// README, "What the JavaScript runner has alone": one name-filter message
/// for a filter that reached only a skipped scenario, only an unbound one held
/// in the register, and only an unbound one that is not held.
fn one_message_for_every_filter_that_reached_only_parked_scenarios() {
    let scenarios = format!(
        "  @skip\n{}{}{}{}",
        scenario("skipped one", NOTHING),
        scenario("held one", "no step code has these words"),
        scenario("loose one", "no step code has these words either"),
        scenario("bound one", NOTHING),
    );
    let mut lines = Vec::new();
    for filter in ["skipped one", "held one", "loose one"] {
        let ran = run("filter", "held", &scenarios, &[filter]);
        ran.ends(101);
        ran.names_no_refusal();
        let said = ran.said();
        assert_eq!(said.len(), 1, "one line of the runner:\n{}", ran.all());
        assert!(
            said[0].contains("matched only ignored scenarios"),
            "{}",
            said[0]
        );
        lines.push(said[0].replace(filter, "<filter>"));
    }
    assert_eq!(lines[0], lines[1], "skipped, and unbound and held");
    assert_eq!(
        lines[1], lines[2],
        "unbound and held, and unbound and not held"
    );
}

/// README, "What the JavaScript runner has alone": an exit with 0 before the
/// first scenario of a selection is `early-exit` where a scenario was to run,
/// though the selection left every check out, and `copy-stopped` where neither
/// a scenario nor a check was to run.
fn an_exit_before_the_first_selected_scenario_is_an_early_exit() {
    let one = scenario("one", NOTHING);
    let cut = |filter: &str, words: &str| {
        // An exit before the tests are counted is another end. On a loaded
        // machine the count can come late: then the thread waits longer.
        let mut seen = String::new();
        for wait in [200, 2_000, 10_000] {
            let mode = format!("exits-before-the-first-trial-{wait}");
            let ran = run("cut", &mode, &one, &[filter]);
            ran.ends(101);
            assert!(!ran.all().contains("running 1 test"), "{}", ran.all());
            seen = ran.all();
            if seen.contains(words) {
                return;
            }
        }
        panic!("no run said {words}:\n{seen}");
    };
    cut("one", "before every scenario had run");
    // Both ends have this one line, before the count and after it.
    cut("no such scenario", "error[copy-stopped]");
    the_readme_says(
        "`copy-stopped` where no scenario was to run and no check of the runner's own was left to \
         run (else `early-exit`)",
    );
}

/// README, "A supervised run": any panic that leaves `run()` in the copy, not
/// a definer's alone, lets `main` go on where `main` catches it. Here it is the
/// harness's, which cannot write its first line.
#[cfg(target_os = "linux")]
fn main_goes_on_after_a_panic_of_the_harness_and_the_run_is_red() {
    let ran = run("full", "main-goes-on", &scenario("one", NOTHING), &[]);
    ran.ends(101);
    assert!(
        ran.stderr.contains("main went on: caught=true"),
        "{}",
        ran.stderr
    );
    the_readme_says(
        "(a panic that leaves `run()` in the second process, such as a definer's own, and that \
         `main` catches is the one exception, and the run is red)",
    );
}

/// README, "Known limits", Refusals: a refusal withholds the manifest, but not
/// `unmet-scenario` beside a `failed` row.
fn an_unmet_scenario_made_to_run_does_not_withhold_the_manifest() {
    let both = format!("  @needs:box\n{}", scenario("unmet", NOTHING)) + &scenario("fails", FAILS);
    let ran = run("unmet-row", "manifest-unmet", &both, &["--include-ignored"]);
    ran.ends(101);
    assert!(ran.all().contains("error[unmet-scenario]"), "{}", ran.all());
    let manifest = fs::read_to_string(ran.dir.join(MANIFEST)).expect("a manifest");
    for status in ["unmet", "failed"] {
        assert!(
            manifest.contains(&format!(r#""status":"{status}""#)),
            "{manifest}"
        );
    }
    the_readme_says(
        "any refusal of the process but the two named under [When the manifest is \
         placed](#when-the-manifest-is-placed-and-when-it-is-withheld) withholds it",
    );
}

/// README, "Known limits", Settings: the first process reads the settings;
/// a setting that is bad in the second process only stops nothing by itself.
fn a_bad_setting_of_the_second_process_alone_is_not_refused() {
    let one = scenario("one", NOTHING);
    // Bad in the first process, or under a name the second one alone has:
    // the refusal.
    for mode in ["bad-in-both", "name-added-in-copy"] {
        let ran = run(mode, mode, &one, &[]);
        ran.ends(2);
        assert!(ran.all().contains("settings error"), "{}", ran.all());
        assert!(!ran.stdout.contains("running "), "{}", ran.stdout);
    }
    for mode in ["value-changed-in-copy", "file-changed-in-copy"] {
        let ran = run(mode, mode, &one, &[]);
        ran.ends(0);
        ran.names_no_refusal();
        assert!(!ran.all().contains("settings error"), "{}", ran.all());
        assert!(
            ran.stdout.contains("test result: ok. 3 passed"),
            "{}",
            ran.all()
        );
    }
    // A step that asks for a limit reads the settings there: under both
    // modes, which shows that the second process did have a bad setting.
    let asks = scenario("asks", ASKS);
    for mode in ["value-changed-in-copy", "file-changed-in-copy"] {
        let ran = run(&format!("{mode}-asks"), mode, &asks, &[]);
        ran.ends(101);
        assert!(ran.all().contains("is not a time factor"), "{}", ran.all());
    }
    the_readme_says("stops nothing unless a step asks: the run can be green");
}

/// README, "Known limits", The manifest: with cargo-nextest's variable set, a
/// file of another program under the pending name is not refused.
fn under_nextest_a_foreign_pending_file_is_not_refused() {
    let one = scenario("one", NOTHING);
    let left = |ran: &Ran| {
        assert_eq!(
            fs::read_to_string(ran.dir.join(PENDING)).expect("the file"),
            FOREIGN
        );
        assert!(!ran.dir.join(MANIFEST).exists(), "no manifest");
    };
    // Without the variable it is the refusal.
    let ran = run("foreign-plain", "manifest", &one, &[]);
    ran.ends(101);
    assert!(
        ran.all().contains("error[foreign-pending-file]"),
        "{}",
        ran.all()
    );
    left(&ran);
    // As cargo-nextest runs one scenario.
    let args = ["Limits :: one", "--exact"];
    let ran = run("foreign-exact", "manifest-under-nextest", &one, &args);
    ran.ends(0);
    ran.names_no_refusal();
    assert!(
        ran.stdout.contains("test result: ok. 1 passed"),
        "{}",
        ran.all()
    );
    left(&ran);
    // Without `--exact` too: red by the manifest's own test, not by the file.
    let ran = run("foreign-all", "manifest-under-nextest", &one, &[]);
    ran.ends(101);
    assert!(
        ran.all().contains("requires a single-process full run"),
        "{}",
        ran.all()
    );
    ran.names_no_refusal();
    left(&ran);
    the_readme_says("So cargo-nextest's run of one scenario is green over it.");
}

/// README, "Not yet true in 0.13.0": a scenario with no step code that nobody
/// holds is red only where the selection lets the check run.
fn a_selection_without_the_check_passes_over_a_scenario_with_no_step_code() {
    let two = scenario("good", NOTHING) + &scenario("new", "a sentence nobody defines");
    // The whole run is red, by the check.
    let ran = run("unbound-whole", "run", &two, &[]);
    ran.ends(101);
    assert!(
        ran.stdout
            .contains("step definitions are complete and unambiguous"),
        "{}",
        ran.all()
    );
    // A filter that reaches the scenario itself, by the feature's title,
    // ignores it; one that does not reach it leaves it out.
    for (name, args, ignored) in [
        ("unbound-skip", &["--skip", "step definitions"][..], 1),
        ("unbound-filter", &["good"][..], 0),
        ("unbound-title", &["Limits"][..], 1),
    ] {
        let ran = run(name, "run", &two, args);
        ran.ends(0);
        ran.names_no_refusal();
        assert!(ran.stdout.contains("test result: ok. "), "{}", ran.all());
        assert!(!ran.stdout.contains("FAILED"), "{}", ran.all());
        let count = format!("; {ignored} ignored;");
        assert!(ran.stdout.contains(&count), "{}", ran.all());
    }
    // No scenario ran: red, though the checks passed.
    let ran = run("unbound-alone", "run", &two, &["new"]);
    ran.ends(101);
    assert!(
        ran.all().contains("matched only ignored scenarios"),
        "{}",
        ran.all()
    );
    the_readme_says(
        "the scenario is then ignored or left out, and the run is green if at least one \
         scenario ran and what ran passed.",
    );
}

/// README, "Known limits", An early end: the moment of a lost report. A run
/// that owed a manifest is green there too, once its second process has said
/// that it finished. No run here: the moment lies between two neighbouring
/// statements of `src/supervise.rs`, so this pins the sentence alone.
fn the_readme_says_that_a_placed_manifest_does_not_rule_out_a_lost_refusal() {
    the_readme_says(
        "and either the run owed no manifest or the second process had already said that it \
         finished (its manifest is then placed), the run can be green over a refusal",
    );
}

fn main() {
    if let Ok(case) = std::env::var(CHILD_VAR) {
        child(&case);
    }
    evidence::on_panic();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut cases: Vec<(&str, fn())> = vec![
        (
            "a thread still running at the end is not seen",
            a_thread_still_running_at_the_end_is_not_seen,
        ),
        (
            "a panic on a thread nobody joined is not seen",
            a_panic_on_a_thread_nobody_joined_is_not_seen,
        ),
        (
            "a hook sees the panics of two correct scenarios",
            a_hook_sees_the_panics_of_two_correct_scenarios,
        ),
        (
            "a thread of the supervising process can end it green",
            a_thread_of_the_supervising_process_can_end_it_green,
        ),
        (
            "a file named with a label can share a test name",
            a_file_named_with_a_label_can_share_a_test_name,
        ),
        (
            "a server thread beside an unfinished job is green",
            a_server_thread_beside_an_unfinished_job_is_green,
        ),
        (
            "a test file that leaves tests out is not judged",
            a_test_file_that_leaves_tests_out_is_not_judged,
        ),
        (
            "a loop over folders runs the first folder only",
            a_loop_over_folders_runs_the_first_folder_only,
        ),
        (
            "the seam is green over a failed scenario when the report is not read",
            the_seam_is_green_over_a_failed_scenario_when_the_report_is_not_read,
        ),
        (
            "a registry used alone accepts a definition after a lookup",
            a_registry_used_alone_accepts_a_definition_after_a_lookup,
        ),
        (
            "a refusal at a definition ends the target also when main catches it",
            a_refusal_at_a_definition_ends_the_target_also_when_main_catches_it,
        ),
        (
            "run_with is green over a refusal that a step caught",
            run_with_is_green_over_a_refusal_that_a_step_caught,
        ),
        (
            "tests the caller runs are green over a refusal that a step caught",
            tests_the_caller_runs_are_green_over_a_refusal_that_a_step_caught,
        ),
        (
            "run says a refusal that a step caught at the end",
            run_says_a_refusal_that_a_step_caught_at_the_end,
        ),
        (
            "a run with a failed trial adds no line for a caught refusal",
            a_run_with_a_failed_trial_adds_no_line_for_a_caught_refusal,
        ),
        (
            "run says a refusal that was caught before it",
            run_says_a_refusal_that_was_caught_before_it,
        ),
        (
            "run says two caught refusals in their order",
            run_says_two_caught_refusals_in_their_order,
        ),
        (
            "a failed trial of another run does not silence the refusal",
            a_failed_trial_of_another_run_does_not_silence_the_refusal,
        ),
        (
            "a value for the steps taken before a move is not seen",
            a_value_for_the_steps_taken_before_a_move_is_not_seen,
        ),
        (
            "an early end says that and not the fault of a file",
            an_early_end_says_that_and_not_the_fault_of_a_file,
        ),
        (
            "a definer that mends a file leaves a refusal of needs unsaid",
            a_definer_that_mends_a_file_leaves_a_refusal_of_needs_unsaid,
        ),
        (
            "the seam stops a later run after a broken file without a line",
            the_seam_stops_a_later_run_after_a_broken_file_without_a_line,
        ),
        (
            "a World that panics withholds the manifest without a line",
            a_world_that_panics_withholds_the_manifest_without_a_line,
        ),
        (
            "a World whose drop panics leaves a passed row",
            a_world_whose_drop_panics_leaves_a_passed_row,
        ),
        (
            "an unknown flag is an invalid pattern with no name",
            an_unknown_flag_is_an_invalid_pattern_with_no_name,
        ),
        (
            "one message for every filter that reached only parked scenarios",
            one_message_for_every_filter_that_reached_only_parked_scenarios,
        ),
        (
            "an exit before the first selected scenario is an early exit",
            an_exit_before_the_first_selected_scenario_is_an_early_exit,
        ),
        (
            "an unmet scenario made to run does not withhold the manifest",
            an_unmet_scenario_made_to_run_does_not_withhold_the_manifest,
        ),
        (
            "a bad setting of the second process alone is not refused",
            a_bad_setting_of_the_second_process_alone_is_not_refused,
        ),
        (
            "under nextest a foreign pending file is not refused",
            under_nextest_a_foreign_pending_file_is_not_refused,
        ),
        (
            "a selection without the check passes over a scenario with no step code",
            a_selection_without_the_check_passes_over_a_scenario_with_no_step_code,
        ),
        (
            "the readme says that a placed manifest does not rule out a lost refusal",
            the_readme_says_that_a_placed_manifest_does_not_rule_out_a_lost_refusal,
        ),
        (
            "the README says what a report that cannot be read is",
            the_readme_says_what_a_report_that_cannot_be_read_is,
        ),
        (
            "the README names both lines that keep the copy's code",
            the_readme_names_both_lines_that_keep_the_copys_code,
        ),
    ];
    // The device that is always full is Linux's.
    #[cfg(target_os = "linux")]
    cases.push((
        "main goes on after a panic of the harness and the run is red",
        main_goes_on_after_a_panic_of_the_harness_and_the_run_is_red,
    ));
    // A link that leads nowhere is made here on Unix only.
    #[cfg(unix)]
    cases.push((
        "an editor's lock link turns a filtered run red",
        an_editors_lock_link_turns_a_filtered_run_red,
    ));
    let trials = cases
        .into_iter()
        .map(|(name, case)| {
            Trial::test(name, move || {
                case();
                Ok(())
            })
        })
        .collect();
    libtest_mimic::run(&Arguments::from_args(), trials).exit()
}
