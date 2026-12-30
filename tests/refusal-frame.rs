// Executed proof of the refusal frame of 0.13.0 (D71, D119, D21, D152): a
// refusal raised by `StepRegistry::define` is on record whatever the code
// around it does, stops the test target before any scenario runs, is said by
// the runner as its last line (the owner, 2026-12-29), names the place cargo's
// path gives, and places no manifest.
//
// harness = false. Every case runs this binary again as a child (a refusal on
// record ends the run of the process that holds it, so no case can share a
// process with another), in a controlled environment, and reads its exit
// status and output. The workspace-member case builds a small cargo workspace
// in a temporary folder and runs its test target through cargo.

use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::exit;

use gherkin_cargo_test::{Features, StepRegistry};

#[path = "evidence/evidence.rs"]
mod evidence;

use evidence::Command;

const CHILD_VAR: &str = "GCT_REFUSAL_FRAME_CHILD";
const SELF_SRC: &str = include_str!("refusal-frame.rs");
const LOOSE: &str = r"the counter is (\d+)$";

#[derive(Default)]
struct World;

/// The line of this file that carries `// marker: <name>`.
fn marker(name: &str) -> u32 {
    let tag = format!("// marker: {name}");
    let at = SELF_SRC
        .lines()
        .position(|l| l.trim_end().ends_with(&tag) && !l.contains("format!"))
        .unwrap_or_else(|| panic!("no line carries {tag}"));
    at as u32 + 1
}

/// A feature folder with one scenario per sentence, in the system's temporary
/// folder (outside the repository, so no repository-wide check reads it).
fn feature_dir(name: &str, features: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gct-refusal-frame-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    evidence::folder(&dir);
    fs::create_dir_all(&dir).expect("create the feature folder");
    for (base, text) in features {
        fs::write(dir.join(format!("{base}.feature")), text).expect("write a feature");
    }
    dir
}

const COUNTER: &str = "Feature: Counter\n\n  Scenario: a count\n    Given the counter is 5\n";
const SKIPPED: &str = "Feature: Parked\n\n  @skip\n  Scenario: parked\n    Given anything at all\n";
const COUNTER_SKIPPED: &str =
    "Feature: Counter\n\n  @skip\n  Scenario: a parked count\n    Given the counter is 5\n";

fn parked_steps(reg: &mut StepRegistry<World>) {
    reg.define_exact("anything at all", |_, _, _| {});
}

fn good_steps(reg: &mut StepRegistry<World>) {
    reg.define(r"^the counter is (\d+)$", |_, _, _| {});
}

// --- The child ------------------------------------------------------------

/// Code of `main` after `run()`, which must never be reached.
const WENT_ON: &str = "main-went-on";

fn went_on(dir: &Path) {
    fs::write(dir.join(WENT_ON), "").expect("write the mark");
}

fn child_mode() {
    let Some(value) = std::env::var_os(CHILD_VAR) else {
        return;
    };
    let value = value.to_string_lossy().into_owned();
    let (case, dir) = value.split_once('|').unwrap_or((value.as_str(), ""));
    if dir.is_empty() || !Path::new(dir).is_dir() {
        eprintln!("refusal-frame: {CHILD_VAR}={value:?} names no folder a parent made; unset it");
        exit(3);
    }
    let dir = PathBuf::from(dir);
    // A project's own panic hook that prints nothing.
    let case = match case.strip_prefix("quiet:") {
        Some(case) => {
            std::panic::set_hook(Box::new(|_| {}));
            case
        }
        None => case,
    };
    match case {
        // The definer lets the refusal through.
        "plain" => Features::new(&dir)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                reg.define(LOOSE, |_, _, _| {}); // marker: plain
                reg.define_exact("never reached", |_, _, _| {});
            })
            .run(),
        // The definer catches the refusal and goes on defining.
        "caught" => Features::new(&dir)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    reg.define(LOOSE, |_, _, _| {}); // marker: caught
                }));
                good_steps(reg);
            })
            .run(),
        // The definer starts a thread that defines on a registry of its own,
        // and ignores the thread's result.
        "thread" => Features::new(&dir)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                let _ = std::thread::spawn(|| {
                    let mut own: StepRegistry<World> = StepRegistry::new();
                    own.define(LOOSE, |_, _, _| {}); // marker: thread
                })
                .join();
                good_steps(reg);
            })
            .run(),
        // Every row of the first file static (one @skip scenario: its account
        // is complete before any trial runs), and the second feature's definer refused
        // and caught: the older manifest stays as it was.
        "static-manifest" => Features::new(&dir)
            .manifest(dir.join("run-manifest.ndjson"))
            .feature("a-parked", parked_steps)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    reg.define(LOOSE, |_, _, _| {});
                }));
                good_steps(reg);
            })
            .run(),
        // The control of the two manifest cases: the same folder, no
        // refusal, and the manifest is written.
        "accepted-manifest" => Features::new(&dir)
            .manifest(dir.join("run-manifest.ndjson"))
            .feature("a-parked", parked_steps)
            .feature("counter", good_steps)
            .run(),
        // A step defines a loose pattern during the run and catches the
        // refusal: its scenario passes, the end of the run would write the
        // manifest, and the run must still be red with the older manifest
        // left as it was.
        "during-run" => Features::new(&dir)
            .manifest(dir.join("run-manifest.ndjson"))
            .feature("a-parked", parked_steps)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                reg.define(r"^the counter is (\d+)$", |_, _, _| {
                    let _ = catch_unwind(|| {
                        let mut own: StepRegistry<World> = StepRegistry::new();
                        own.define(LOOSE, |_, _, _| {});
                    });
                });
            })
            .run(),
        // Code outside any definer raises and catches a refusal before the
        // run starts.
        "before-run" => {
            let _ = catch_unwind(|| {
                let mut own: StepRegistry<World> = StepRegistry::new();
                own.define(LOOSE, |_, _, _| {}); // marker: before-run
            });
            Features::new(&dir).feature("counter", good_steps).run()
        }
        // The same, with `run()` inside `catch_unwind`: `main` goes on if
        // anything unwinds out of it.
        "catch-before-run" => {
            let _ = catch_unwind(|| {
                let mut own: StepRegistry<World> = StepRegistry::new();
                own.define(LOOSE, |_, _, _| {});
            });
            let _ = catch_unwind(AssertUnwindSafe(|| {
                Features::new(&dir).feature("counter", good_steps).run()
            }));
            went_on(&dir);
            exit(0)
        }
        // `main` wraps `run()` in `catch_unwind` and exits 0 if it unwinds.
        "catch-run" => {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                Features::new(&dir)
                    .feature("counter", |reg: &mut StepRegistry<World>| {
                        reg.define(LOOSE, |_, _, _| {});
                    })
                    .run()
            }));
            went_on(&dir);
            exit(0)
        }
        // A lower-level caller of `__unsupervised_build_trials` catches the stop: the
        // payload is the refusal's text, and a later run in the process
        // stops again.
        "build-trials" => {
            let caught = catch_unwind(AssertUnwindSafe(|| {
                Features::new(&dir)
                    .feature("counter", |reg: &mut StepRegistry<World>| {
                        reg.define(LOOSE, |_, _, _| {});
                    })
                    .__unsupervised_build_trials()
            }));
            let payload = match caught {
                Ok(_) => "built".to_string(),
                Err(p) => p
                    .downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| "a payload that is not text".into()),
            };
            println!("payload: {payload}");
            let again = catch_unwind(AssertUnwindSafe(|| {
                Features::new(&dir)
                    .feature("counter", good_steps)
                    .__unsupervised_build_trials()
            }));
            println!(
                "again: {}",
                if again.is_err() { "stopped" } else { "built" }
            );
            exit(0)
        }
        // A definer that panics for a reason of its own (no refusal): the
        // frame's catch must hand the panic on, and the target stops.
        "definer-panics" => Features::new(&dir)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                good_steps(reg);
                panic!("the definer blew up for its own reason");
            })
            .run(),
        // A definer catches one refusal and lets a second one through: the
        // payload that reaches the runner is the first one's text alone.
        "caught-two" => Features::new(&dir)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    reg.define(LOOSE, |_, _, _| {});
                }));
                reg.define(r"the total is (\d+)$", |_, _, _| {});
            })
            .run(),
        // Older than 0.13.0: a pattern that is no regular expression.
        "invalid-pattern" => Features::new(&dir)
            .feature("counter", |reg: &mut StepRegistry<World>| {
                reg.define(r"^(the counter$", |_, _, _| {});
            })
            .run(),
        // A refusal at a declaration, which `main` raises before `run()`.
        "bad-need" => Features::new(&dir)
            .need("Sandbox", "These scenarios start a sandbox.", || true)
            .feature("counter", good_steps)
            .run(),
        // A pattern in the whole-sentence form: the frame lets it through.
        "accepted" => Features::new(&dir).feature("counter", good_steps).run(),
        other => {
            eprintln!("refusal-frame: unknown child case {other:?}");
            exit(3);
        }
    }
}

struct Out {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Out {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

/// The child's environment: nothing inherited that changes its output.
fn clean(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("ABDD_")
            || k.starts_with("NEXTEST")
            || k == "GITHUB_ACTIONS"
            || k == "CLAUDECODE"
            || k == "NO_COLOR"
            || k == "CLICOLOR"
            || k == "CLICOLOR_FORCE"
            || k == "TERM"
            || k == "RUST_BACKTRACE"
            || k == CHILD_VAR
        {
            cmd.env_remove(k.as_ref());
        }
    }
}

fn child_in(case: &str, dir: &Path, cwd: &Path) -> Out {
    child_with(case, dir, cwd, &["--test-threads", "1"])
}

fn child_with(case: &str, dir: &Path, cwd: &Path, args: &[&str]) -> Out {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    clean(&mut cmd);
    cmd.current_dir(cwd)
        .env(CHILD_VAR, format!("{case}|{}", dir.display()))
        .args(args);
    let out = cmd.output().expect("spawn the child");
    Out {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn child(case: &str, dir: &Path) -> Out {
    child_in(case, dir, Path::new(env!("CARGO_MANIFEST_DIR")))
}

// --- The parent ------------------------------------------------------------

struct Proof {
    failures: Vec<String>,
}

impl Proof {
    fn expect(&mut self, case: &str, what: &str, ok: bool, out: &Out) {
        if ok {
            println!("refusal-frame: {case} ok: {what}");
        } else {
            self.failures.push(format!(
                "{case}: {what}\n  exit {:?}\n  stdout: {}\n  stderr: {}{}",
                out.code,
                out.stdout,
                out.stderr,
                evidence::tell()
            ));
        }
    }

    /// The common Thens of a refusal that stops the target: exit 101, the
    /// refusal printed where it was raised and said once more at the end, no
    /// trial started.
    fn stopped(&mut self, case: &str, out: &Out) {
        self.said_at_the_end(case, out);
        self.stopped_with_no_trial(case, out);
    }

    /// The panic hook's print, and the same text once under the runner's
    /// prefix, as the last line of standard error.
    fn said_at_the_end(&mut self, case: &str, out: &Out) {
        let all = out.all();
        let lines: Vec<&str> = all
            .lines()
            .filter(|l| l.contains("error[whole-sentence]"))
            .collect();
        let said = lines.len() == 2
            && lines[1].strip_prefix("gherkin-cargo-test: ") == Some(lines[0])
            && out.stderr.lines().last() == Some(lines[1]);
        self.expect(case, "says the refusal at the end", said, out);
    }

    fn stopped_with_no_trial(&mut self, case: &str, out: &Out) {
        self.expect(case, "exits 101", out.code == Some(101), out);
        self.expect(
            case,
            "starts no trial",
            !out.stdout.contains("running ") && !out.stdout.contains("test result"),
            out,
        );
    }
}

/// The refusal's line, as the panic hook printed it.
fn refusal_line(out: &Out) -> String {
    out.all()
        .lines()
        .find(|l| l.contains("error[whole-sentence]"))
        .unwrap_or("")
        .to_string()
}

fn workspace_member(p: &mut Proof) {
    // A workspace whose member defines a loose pattern. rustc is given the
    // member's file relative to the workspace root (`member/tests/t.rs`);
    // cargo runs the target in the member's folder; the place is printed
    // relative to the member's folder.
    let root = std::env::temp_dir().join(format!("gct-refusal-frame-ws-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    evidence::folder(&root);
    let member = root.join("member");
    fs::create_dir_all(member.join("tests")).expect("mkdir");
    fs::create_dir_all(member.join("features")).expect("mkdir");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"member\"]\nresolver = \"2\"\n",
    )
    .expect("write");
    fs::copy(repo.join("Cargo.lock"), root.join("Cargo.lock")).expect("copy the lock file");
    fs::write(
        member.join("Cargo.toml"),
        format!(
            "[package]\nname = \"member\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [dev-dependencies]\ngherkin-cargo-test = {{ path = {:?} }}\n\n\
             [[test]]\nname = \"t\"\nharness = false\n",
            repo.display().to_string()
        ),
    )
    .expect("write");
    fs::write(member.join("features").join("counter.feature"), COUNTER).expect("write");
    let test_src = "use gherkin_cargo_test::{Features, StepRegistry};\n\
                    fn main() {\n\
                    \x20   Features::new(\"features\")\n\
                    \x20       .feature(\"counter\", |reg: &mut StepRegistry<()>| {\n\
                    \x20           reg.define(r\"the counter is (\\d+)$\", |_, _, _| {});\n\
                    \x20       })\n\
                    \x20       .run()\n\
                    }\n";
    fs::write(member.join("tests").join("t.rs"), test_src).expect("write");
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    clean(&mut cmd);
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("CARGO_") || k == "RUSTFLAGS" {
            cmd.env_remove(k.as_ref());
        }
    }
    cmd.current_dir(&root)
        .env(
            "CARGO_TARGET_DIR",
            repo.join("target").join("refusal-frame-ws"),
        )
        .args([
            "test",
            "--offline",
            "--quiet",
            "-p",
            "member",
            "--test",
            "t",
        ]);
    let o = cmd.output().expect("run cargo");
    let out = Out {
        code: o.status.code(),
        stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    };
    let line = refusal_line(&out);
    p.expect(
        "workspace member",
        "the place is the member's file relative to the member's folder, line 5",
        line.starts_with(
            "tests/t.rs:5: error[whole-sentence]: the pattern the counter is (\\d+)$ ",
        ),
        &out,
    );
    p.expect(
        "workspace member",
        "the target fails",
        out.code == Some(101) && out.stderr.contains("error: test failed"),
        &out,
    );
    let _ = fs::remove_dir_all(&root);
}

fn main() {
    child_mode();
    evidence::on_panic();
    let mut p = Proof {
        failures: Vec::new(),
    };
    let counter = feature_dir("counter", &[("counter", COUNTER)]);

    // The definer lets the refusal through: the place is this file, relative
    // to the package folder, as `Location::caller()` gives it in a package.
    let out = child("plain", &counter);
    p.stopped("plain", &out);
    let want = format!(
        "tests/refusal-frame.rs:{}: error[whole-sentence]: the pattern the counter is (\\d+)$ is not written in the whole-sentence form: it does not start with ^. Write it as ^the counter is (\\d+)$. The pattern may still be correct; it is refused because the check reads how a pattern is written, never what it means.",
        marker("plain")
    );
    p.expect(
        "plain",
        "the line is the frame, byte for byte",
        refusal_line(&out) == want,
        &out,
    );
    // The standard library's own line, not the runner's: it spells the file as
    // the compiler was given it, on Windows with a backslash.
    p.expect(
        "plain",
        "the panic names the author's line",
        out.stderr
            .contains(&format!("panicked at {}:{}:", file!(), marker("plain"))),
        &out,
    );

    let out = child("caught", &counter);
    p.stopped("caught (catch_unwind in the definer)", &out);
    p.expect(
        "caught",
        "names the caught define's line",
        refusal_line(&out).starts_with(&format!(
            "tests/refusal-frame.rs:{}: error[whole-sentence]:",
            marker("caught")
        )),
        &out,
    );

    let out = child("thread", &counter);
    p.stopped("thread (a result nobody reads)", &out);
    p.expect(
        "thread",
        "names the thread's define line",
        refusal_line(&out).starts_with(&format!(
            "tests/refusal-frame.rs:{}: error[whole-sentence]:",
            marker("thread")
        )),
        &out,
    );

    // Every row static (both scenarios @skip: the manifest is written while
    // the trials are built), and a scenario that runs and passes.
    for (case, counter_text) in [
        ("static-manifest", COUNTER_SKIPPED),
        ("during-run", COUNTER),
    ] {
        let dir = feature_dir(case, &[("a-parked", SKIPPED), ("counter", counter_text)]);
        let manifest = dir.join("run-manifest.ndjson");
        let older = "{\"run-manifest\":1}\n{\"file\":\"older.feature\",\"title\":\"an older account\",\"status\":\"passed\"}\n";
        fs::write(&manifest, older).expect("write the older manifest");
        let out = child(case, &dir);
        if case == "static-manifest" {
            p.stopped(case, &out);
        } else {
            p.expect(case, "exits 101", out.code == Some(101), &out);
            p.expect(
                case,
                "the scenario itself passed (the refusal was caught)",
                out.stdout.contains("test result: ok."),
                &out,
            );
            p.said_at_the_end(case, &out);
        }
        p.expect(
            case,
            "the older manifest is left exactly as it was",
            fs::read_to_string(&manifest).ok().as_deref() == Some(older),
            &out,
        );
        // The control: the same folder with no refusal writes the manifest,
        // so the case above is not kept for want of a writer.
        let control = child("accepted-manifest", &dir);
        p.expect(
            case,
            "control: with no refusal the manifest is written",
            control.code == Some(0)
                && fs::read_to_string(&manifest)
                    .is_ok_and(|t| t != older && t.starts_with("{\"run-manifest\":1}\n")),
            &control,
        );
    }

    let out = child("before-run", &counter);
    let case = "before-run (caught outside any definer)";
    p.stopped(case, &out);
    p.expect(
        "before-run",
        "names the line outside the definer",
        refusal_line(&out).starts_with(&format!(
            "tests/refusal-frame.rs:{}: error[whole-sentence]:",
            marker("before-run")
        )),
        &out,
    );

    let out = child("catch-run", &counter);
    p.stopped("catch-run (catch_unwind around run)", &out);

    let out = child("build-trials", &counter);
    p.expect(
        "build-trials",
        "the stop's payload is the refusal's text",
        out.stdout.lines().any(|l| {
            l.starts_with("payload: tests/refusal-frame.rs:")
                && l.contains(": error[whole-sentence]: the pattern ")
        }),
        &out,
    );
    p.expect(
        "build-trials",
        "a later run in the process stops again",
        out.stdout.contains("again: stopped"),
        &out,
    );

    // Every selection stops the same way: the refusal comes while the trials
    // are built, before the harness reads what was selected. Under
    // cargo-nextest, whose `--list` is how it finds the tests, the listing
    // itself fails.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for args in [
        &["--list"][..],
        &["a count"][..],
        &["--exact", "Counter :: a count"][..],
        &["--skip", "Counter"][..],
        &["--ignored"][..],
    ] {
        let case = format!("selection {}", args.join(" "));
        let out = child_with("plain", &counter, repo, args);
        p.stopped(&case, &out);
    }

    // Run from a folder where the file rustc named cannot be found: the
    // runner says so and names no place.
    let elsewhere = feature_dir("elsewhere", &[]);
    let out = child_in("plain", &counter, &elsewhere);
    p.stopped("no findable place", &out);
    p.expect(
        "no findable place",
        "the line starts at error[whole-sentence]: and says the place could not be found",
        refusal_line(&out).starts_with("error[whole-sentence]: the pattern ")
            && refusal_line(&out)
                .ends_with("never what it means. The place of this definition could not be found."),
        &out,
    );

    // A project hook that prints nothing: the runner says a refusal of a
    // definition itself, in one line and nothing else.
    for (name, args) in [
        ("plain", &[][..]),
        ("caught", &[]),
        ("thread", &[]),
        ("static-manifest", &[]),
        ("catch-run", &[]),
        ("plain", &["--list"]),
        ("plain", &["--exact", "Counter :: a count"]),
    ] {
        let case = format!("quiet:{name}");
        let dir = feature_dir("quiet", &[("a-parked", SKIPPED), ("counter", COUNTER)]);
        let out = child_with(&case, &dir, repo, args);
        let lines: Vec<&str> = out.stderr.lines().collect();
        let said = lines.len() == 1
            && lines[0].starts_with("gherkin-cargo-test: tests/refusal-frame.rs:")
            && lines[0].contains(": error[whole-sentence]: the pattern ");
        let case = format!("{case} {}", args.join(" "));
        p.expect(&case, "the runner says the refusal", said, &out);
        p.stopped_with_no_trial(&case, &out);
    }

    // Two refusals of one definer under such a hook: the runner says each one
    // on record, in their order, not only the one that stopped the target.
    let out = child("quiet:caught-two", &counter);
    let lines: Vec<&str> = out.stderr.lines().collect();
    let said = lines.len() == 2
        && lines
            .iter()
            .all(|l| l.contains(": error[whole-sentence]: "))
        && lines[0].contains("the counter is")
        && lines[1].contains("the total is");
    p.expect("quiet:caught-two", "says both, in order", said, &out);
    p.stopped_with_no_trial("quiet:caught-two", &out);

    // Still silent under such a hook (declared, README "Known limits"): an
    // invalid pattern, a definer's own panic, and a refusal at a declaration.
    for name in ["invalid-pattern", "definer-panics", "bad-need"] {
        let case = format!("quiet:{name}");
        let out = child(&case, &counter);
        p.expect(&case, "no text at all", out.all().is_empty(), &out);
        p.stopped_with_no_trial(&case, &out);
    }

    // Standard error cannot be written where the refusal is to be said: the
    // line does not unwind out of `run()`, neither in the copy (a refusal of a
    // definition) nor in the first process (one raised before the run).
    #[cfg(target_os = "linux")]
    for name in ["catch-run", "catch-before-run"] {
        let dir = feature_dir("full", &[("counter", COUNTER)]);
        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("open /dev/full");
        let mut cmd = std::process::Command::new(std::env::current_exe().expect("current_exe"));
        for (k, _) in std::env::vars_os() {
            // `ABDD_*`: a settings header would be printed first, and its
            // line is not one of those this case is about.
            let k_text = k.to_string_lossy();
            if k_text.starts_with("NEXTEST") || k_text.starts_with("ABDD_") {
                cmd.env_remove(k);
            }
        }
        cmd.current_dir(repo)
            .env(CHILD_VAR, format!("{name}|{}", dir.display()))
            .stdout(std::process::Stdio::piped())
            .stderr(full);
        let ran = cmd.output().expect("spawn the child");
        let out = Out {
            code: ran.status.code(),
            stdout: String::from_utf8_lossy(&ran.stdout).into_owned(),
            stderr: String::new(),
        };
        let case = format!("full standard error: {name}");
        p.expect(&case, "exits 101", out.code == Some(101), &out);
        p.expect(
            &case,
            "nothing unwinds out of run()",
            !dir.join(WENT_ON).exists(),
            &out,
        );
    }

    // A definer's own panic (no refusal) still stops the target (first
    // review, F5, M22).
    let out = child("definer-panics", &counter);
    p.expect("definer-panics", "exits 101", out.code == Some(101), &out);
    p.expect(
        "definer-panics",
        "prints the definer's own message",
        out.all().contains("the definer blew up for its own reason"),
        &out,
    );
    p.expect(
        "definer-panics",
        "starts no trial",
        !out.stdout.contains("running ") && !out.stdout.contains("test result"),
        &out,
    );

    // The control: the same folder, a pattern in the form, a green run.
    let out = child("accepted", &counter);
    p.expect("accepted", "exits 0", out.code == Some(0), &out);
    p.expect(
        "accepted",
        "prints no refusal",
        !out.all().contains("error["),
        &out,
    );

    workspace_member(&mut p);

    if p.failures.is_empty() {
        println!("refusal-frame: all cases ok");
    } else {
        for f in &p.failures {
            eprintln!("refusal-frame: FAILED {f}");
        }
        exit(1);
    }
}
