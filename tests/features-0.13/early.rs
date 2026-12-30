// Steps for runs-that-end-early.feature and manifest-integrity.feature (D17,
// D18, D20, D59, D103, D132, D134, D172, D175), the Rust runner's rows. Included by
// tests/features-0.13.rs as a module. Every run is a real child process: this
// binary again, as the test target of a project in a folder of its own
// (tests/supervised/project.rs). The other cases, and the exact words of every
// line, are proved by tests/supervised-copy.rs.

use std::fs;
use std::time::{Duration, SystemTime};

use gherkin_cargo_test::StepRegistry;

use crate::evidence::{Child, Command};
use crate::project::*;

const SAVED: &str = "the counter is saved";
const SHOWN: &str = "the counter is shown";
const CLOSED: &str = "the ledger is closed";
const SET: &str = "the counter is set";
const ENDED_EARLY: &str = "error[early-exit]: the process ended early, with code 0, ";

/// How the When runs the suite.
#[derive(Default, Clone, Copy, PartialEq)]
enum How {
    #[default]
    Plain,
    /// The exit comes from a thread while the last check trial runs: tried
    /// until it came before the copy's own end.
    AfterTheLast,
    /// The exit comes from a thread while the harness is held at the outcome
    /// of this scenario: it has ended, every trial before it has ended, and no
    /// later trial has started. The runner's check trials come first, so at
    /// the last scenario every check of the runner's own has passed.
    AtOutcomeOf(&'static str),
    /// The copy is held in a scenario and stopped from outside.
    Held,
    CannotStart,
}

#[derive(Default)]
pub struct W {
    project: Option<Project>,
    /// The mode the project's test target runs in.
    mode: &'static str,
    how: How,
    args: Vec<&'static str>,
    /// The manifest as it was before the run the Then is about.
    earlier: Option<String>,
    /// The project's files before that run.
    before: Vec<(String, String)>,
    ran: Option<Ran>,
    held: Option<(Child, String)>,
}

impl W {
    fn suite(&mut self, scenarios: &[Sc]) {
        // A Given before may have made the project, with its manifest.
        match &self.project {
            Some(p) => p.write(
                "features/counter.feature",
                &feature_text("The counter", scenarios),
            ),
            None => self.project = Some(Project::new(scenarios)),
        }
    }

    fn project(&self) -> &Project {
        self.project.as_ref().expect("a Given made a project")
    }

    fn mode(&self) -> &'static str {
        if self.mode.is_empty() {
            "plain"
        } else {
            self.mode
        }
    }

    /// A manifest written by a real full run.
    fn earlier_manifest(&mut self) {
        self.mode = "manifest";
        self.suite(&[("an earlier scenario", "nothing")]);
        self.project().run("manifest", &[]).is(0, &[]);
        let text = self.project().read(MANIFEST);
        assert!(text.contains("an earlier scenario"), "{text}");
        self.earlier = Some(text);
    }

    fn run(&mut self) {
        self.before = self.project().files();
        let ran = match self.how {
            How::Plain => self.project().run(self.mode(), &self.args),
            How::AfterTheLast => {
                let older = self.earlier.clone();
                until_the_exit_came_first(self.project(), self.mode(), older.as_deref())
            }
            How::AtOutcomeOf(title) => {
                let p = self.project();
                until_the_exit_came_after(p, title, || p.command(self.mode(), &IN_ORDER))
            }
            How::Held => {
                let (child, _) = self.held.take().expect("a held run");
                Ran::of(child.wait_with_output().expect("wait for the run"))
            }
            How::CannotStart => cannot_start(self.project()),
        };
        self.ran = Some(ran);
    }

    fn ran(&self) -> &Ran {
        self.ran.as_ref().expect("a When ran the suite")
    }

    fn early_lines(&self) -> Vec<&str> {
        let mut lines = self.ran().said();
        lines.retain(|l| l.starts_with(ENDED_EARLY));
        lines
    }

    fn manifest_unchanged(&self) {
        let earlier = self.earlier.as_ref().expect("an earlier manifest");
        assert_eq!(&self.project().read(MANIFEST), earlier);
    }
}

/// A run whose supervising process cannot start its copy: on Unix its binary
/// loses the right to be started; elsewhere the run's file cannot be made.
fn cannot_start(p: &Project) -> Ran {
    if cfg!(unix) {
        let exe = p.dir.with_file_name("binary");
        std::fs::copy(std::env::current_exe().expect("own path"), &exe).expect("copy the binary");
        return run_fresh(&mut p.command_of(&exe, "unstartable", &[]));
    }
    let mut cmd = p.command("plain", &[]);
    for name in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(name, p.dir.join("no-such-folder"));
    }
    Ran::of(cmd.output().expect("run"))
}

/// Stop the copy, and it alone. The Windows form (`taskkill`) knows one way of
/// stopping, for all three rows.
fn stop_the_copy(how: &str, pid: &str) {
    if cfg!(windows) {
        let done = Command::new("taskkill").args(["/F", "/PID", pid]).status();
        assert!(done.expect("run taskkill").success());
        return;
    }
    let signal = match how {
        "an interrupt from the keyboard" => "INT",
        "a kill from a job that timed out" => "KILL",
        "the system ending it" => "TERM",
        other => panic!("no way to stop a copy by {other}"),
    };
    let done = Command::new("kill").args(["-s", signal, pid]).status();
    assert!(done.expect("run kill").success());
}

/// Steps both feature files use.
fn shared_steps(reg: &mut StepRegistry<W>) {
    reg.define_exact(
        "the system receives a failure code from the process",
        |ctx, _, _| {
            let ran = ctx.world.ran();
            assert!(ran.code.is_some_and(|c| c != 0), "{}", ran.stderr);
        },
    );
    reg.define_exact(
        "the system receives a success code from the process",
        |ctx, _, _| {
            let ran = ctx.world.ran();
            assert_eq!(ran.code, Some(0), "{}{}", ran.stdout, ran.stderr);
        },
    );
}

pub fn early_steps(reg: &mut StepRegistry<W>) {
    shared_steps(reg);
    reg.define_exact("a suite of 3 scenarios that all pass", |ctx, _, _| {
        ctx.world
            .suite(&[("one", "nothing"), (SAVED, "nothing"), (SHOWN, "nothing")]);
    });
    reg.define(
        r#"^a suite of 3 scenarios of which "([^"]*)" fails$"#,
        |ctx, args, _| {
            ctx.world
                .suite(&[("one", "nothing"), (&args[0], "fail"), (SHOWN, "nothing")]);
        },
    );
    reg.define_exact(
        "every scenario reaches its end and the process then ends by itself",
        |ctx, _, _| {
            ctx.world.run();
            let ran = ctx.world.ran();
            let last = ran.stdout.lines().rfind(|l| l.starts_with("test result: "));
            assert!(last.is_some(), "the run came to its end: {}", ran.stdout);
            // The runner's two check trials and the three scenarios.
            let failed = ran.stdout.matches("... FAILED").count();
            assert_eq!(ran.stdout.matches("... ok").count() + failed, 5);
        },
    );
    reg.define(
        r#"^a suite in which "([^"]*)" fails and a step of the later scenario "([^"]*)" then ends the process with the success code 0$"#,
        |ctx, args, _| {
            ctx.world.suite(&[(&args[0], "fail"), (&args[1], "exit 0")]);
            // One at a time, so that the later one is later.
            ctx.world.args = IN_ORDER.to_vec();
        },
    );
    reg.define(
        r#"^a suite for the Rust runner in which "([^"]*)" and "([^"]*)" are running at once$"#,
        |ctx, args, _| {
            // Each waits for the other before the next Given's step ends it.
            ctx.world.suite(&[(&args[0], "meet 0"), (&args[1], "meet")]);
            ctx.world.args = vec!["--test-threads", "2"];
        },
    );
    reg.define(
        r#"^a step of "([^"]*)" ends the process with the success code 0$"#,
        |ctx, args, _| {
            let text = ctx.world.project().read("features/counter.feature");
            let ends = format!("Scenario: {}\n    Given it does \"meet 0\"", args[0]);
            assert!(text.contains(&ends), "{text}");
        },
    );
    reg.define_exact(
        "a suite in which a step ends the process with the failure code 3",
        |ctx, _, _| ctx.world.suite(&[(SAVED, "exit 3"), (SHOWN, "nothing")]),
    );
    // D175, the outline's Rust row; its other rows are the sibling's and stay
    // unbound. "The test file's own code" is a definition of the project's
    // test target: its thread outlives the scenario that passed and ends the
    // process before the next one starts.
    reg.define_exact(
        "a suite of 3 scenarios in which the test file's own code ends the process with the success code 0 after \"the counter is set\" has passed and before the others have run",
        |ctx, _, _| {
            ctx.world.suite(&[(SET, "stall 0"), (SHOWN, "nothing"), (SAVED, "nothing")]);
            ctx.world.how = How::AtOutcomeOf(SET);
        },
    );
    reg.define_exact(
        "the reader of the verdict sees one line saying the process ended early, before every scenario had run",
        |ctx, _, _| {
            let ran = ctx.world.ran();
            assert_eq!(ran.said(), [early_short(BEFORE_EVERY_SCENARIO).as_str()]);
            // With one test thread the harness prints a trial's name before
            // it runs it: the first was started (the line alone also holds
            // where none was; that it did not fail, the line says), and the
            // two others were never started.
            assert!(ran.stdout.contains(SET), "{}", ran.stdout);
            for title in [SHOWN, SAVED] {
                assert!(!ran.stdout.contains(title), "{}", ran.stdout);
            }
        },
    );
    reg.define(
        r"^the suite runs(?: in either runner| in the Rust runner)?$",
        |ctx, _, _| {
            ctx.world.run();
        },
    );
    reg.define_exact(
        "the reader of the verdict sees one line saying the process ended early",
        |ctx, _, _| {
            let lines = ctx.world.early_lines();
            assert_eq!(lines.len(), 1, "{lines:?}");
        },
    );
    reg.define(
        r#"^the reader of the verdict sees one line saying the process ended early, naming "([^"]*)" and "([^"]*)"$"#,
        |ctx, args, _| {
            let lines = ctx.world.early_lines();
            assert_eq!(lines.len(), 1, "{lines:?}");
            for title in args {
                assert!(lines[0].contains(&format!("\"The counter :: {title}\"")), "{lines:?}");
            }
        },
    );
    reg.define_exact(
        "the system receives code 3 from the process",
        |ctx, _, _| {
            assert_eq!(ctx.world.ran().code, Some(3));
        },
    );
    reg.define_exact(
        "a suite for the Rust runner whose supervised copy is still running its scenarios",
        |ctx, _, _| {
            ctx.world.suite(&[(SAVED, "wait"), (SHOWN, "nothing")]);
            let p = ctx.world.project();
            ctx.world.held = Some(held(p, &mut p.command("plain", &IN_ORDER)));
            ctx.world.how = How::Held;
        },
    );
    // Shown on the operating system this runs on; the others are the CI's.
    reg.define(
        r"^the copy is stopped by (.*) before it finished, on each operating system the Rust runner supports$",
        |ctx, args, _| {
            let pid = ctx.world.held.as_ref().expect("a held run").1.clone();
            stop_the_copy(&args[0], &pid);
            ctx.world.run();
        },
    );
    reg.define_exact(
        "on each of them the supervising program reports the run as red",
        |ctx, _, _| {
            let said = ctx.world.ran().said();
            assert!(
                said.len() == 1
                    && said[0].starts_with("error[copy-stopped]: the supervised copy ")
                    && said[0].contains(" before it finished. The run is red"),
                "{said:?}"
            );
        },
    );
    reg.define_exact(
        "on each of them the system receives a failure code from the supervising program",
        |ctx, _, _| {
            let code = ctx.world.ran().code;
            assert!(code.is_some_and(|c| c != 0), "{code:?}");
        },
    );
    reg.define_exact(
        "a suite of 3 scenarios for the Rust runner that all pass",
        |ctx, _, _| {
            ctx.world
                .suite(&[("one", "nothing"), (SHOWN, "nothing"), (SAVED, "nothing")]);
        },
    );
    // While the copy runs, a manifest the project asked for is never in its
    // place yet (the supervisor moves it in after the copy ended): so the
    // project here asked for none. One that asked is D134's scenario.
    reg.define_exact(
        "any manifest the project asked for is already in its real place",
        |ctx, _, _| assert_eq!(ctx.world.mode(), "plain"),
    );
    reg.define_exact(
        "after the last scenario and every check of the runner's own have passed, something ends the process with the success code 0",
        |ctx, _, _| {
            // The exit comes after the last trial of all, the last scenario:
            // the check trials come before it.
            ctx.world
                .suite(&[("one", "nothing"), (SHOWN, "nothing"), (SAVED, "stall 0")]);
            ctx.world.how = How::AtOutcomeOf(SAVED);
        },
    );
    reg.define_exact(
        "the reader of the verdict sees no line about the exit",
        |ctx, _, _| {
            assert_eq!(ctx.world.ran().said(), Vec::<&str>::new());
            // The exit was not the copy's own: the harness never came to the
            // end of its output.
            let stdout = &ctx.world.ran().stdout;
            assert!(!stdout.contains("test result: "), "{stdout}");
        },
    );
    reg.define_exact(
        "a suite for the Rust runner whose supervising program cannot start its supervised copy",
        |ctx, _, _| {
            ctx.world.suite(&[(SAVED, "nothing")]);
            ctx.world.how = How::CannotStart;
        },
    );
    reg.define_exact(
        "the reader of the verdict sees why the copy could not start",
        |ctx, _, _| {
            let said = ctx.world.ran().said();
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].starts_with("error[copy-start-failed]: the supervised copy of ")
                    && said[0].contains(" could not start the run: ")
                    // The system's own error.
                    && said[0].contains("(os error "),
                "{said:?}"
            );
        },
    );
    reg.define_exact("no scenario of the suite runs", |ctx, _, _| {
        assert_eq!(ctx.world.ran().stdout, "");
        // The one process that started is the supervising one.
        assert_eq!(ctx.world.project().read("starts.log"), "start\n");
    });
}

pub fn manifest_steps(reg: &mut StepRegistry<W>) {
    shared_steps(reg);
    reg.define_exact(
        "a manifest from an earlier full run is on disk",
        |ctx, _, _| ctx.world.earlier_manifest(),
    );
    reg.define_exact(
        "a project that asked for a manifest, with a manifest from an earlier full run on disk",
        |ctx, _, _| ctx.world.earlier_manifest(),
    );
    // The outline of D21, this unit's two rows.
    reg.define(
        r#"^a run in which something ends the process with a success code while "([^"]*)" is running$"#,
        |ctx, args, _| ctx.world.suite(&[(SHOWN, "nothing"), (&args[0], "exit 0")]),
    );
    reg.define(
        r#"^a run in which the process is killed while "([^"]*)" is running$"#,
        |ctx, args, _| {
            ctx.world.suite(&[(&args[0], "wait")]);
            let p = ctx.world.project();
            let run = held(p, &mut p.command("manifest", &[]));
            stop_the_copy("a kill from a job that timed out", &run.1);
            ctx.world.held = Some(run);
            ctx.world.how = How::Held;
        },
    );
    reg.define_exact("the run ends", |ctx, _, _| {
        ctx.world.run();
        // Each run these scenarios stage was broken, and says so. A held run
        // here is one whose copy was killed: on Windows a killed process has a
        // code, 1, and no signal, and the runner keeps a copy's failure code.
        let kept = cfg!(windows) && ctx.world.how == How::Held;
        let owed = if kept { 1 } else { 101 };
        assert_eq!(ctx.world.ran().code, Some(owed));
    });
    reg.define_exact(
        "a reader of the manifest finds the earlier manifest byte-for-byte as it was",
        |ctx, _, _| ctx.world.manifest_unchanged(),
    );
    reg.define_exact(
        "a reader of the manifest finds the earlier manifest unchanged in the real place",
        |ctx, _, _| ctx.world.manifest_unchanged(),
    );
    reg.define_exact(
        "a suite for the Rust runner in which every scenario passes",
        |ctx, _, _| ctx.world.suite(&[(SHOWN, "nothing"), (SAVED, "nothing")]),
    );
    reg.define_exact(
        "something ends the process with the success code 0 after the last scenario and before the manifest of this run is in its real place",
        |ctx, _, _| {
            ctx.world.suite(&[(SHOWN, "nothing"), (SAVED, "later 0")]);
            ctx.world.project().add_a_long_last_check();
            ctx.world.how = How::AfterTheLast;
        },
    );
    reg.define_exact(
        "the reader of the verdict sees the run say that it ended before its manifest was placed",
        |ctx, _, _| assert_eq!(ctx.world.ran().said(), [UNPLACED]),
    );
    reg.define_exact("every scenario of the suite passes", |ctx, _, _| {
        ctx.world.suite(&[(SHOWN, "nothing"), (SAVED, "nothing")]);
    });
    reg.define(
        r#"^a run with a name filter that matches only "([^"]*)" ends$"#,
        |ctx, args, _| {
            assert_eq!(args[0], SAVED);
            ctx.world.args = vec![SAVED];
            ctx.world.run();
            let stdout = &ctx.world.ran().stdout;
            assert!(stdout.contains("1 passed; 0 failed"), "{stdout}");
        },
    );
    reg.define(
        r"^a run of either runner that finished with (every scenario passed|one scenario failed)$",
        |ctx, args, _| {
            let saved = match args[0].as_str() {
                "one scenario failed" => "fail",
                _ => "nothing",
            };
            ctx.world.suite(&[(SHOWN, "nothing"), (SAVED, saved)]);
        },
    );
    reg.define_exact(
        "the run has ended and no later run has started",
        |ctx, _, _| ctx.world.run(),
    );
    reg.define_exact(
        "a reader of the project's folders finds nothing the run wrote except the manifest in its real place and, where no check has yet placed it, one temporary manifest beside it",
        |ctx, _, _| {
            let w = &ctx.world;
            let others = |files: &[(String, String)]| -> Vec<(String, String)> {
                files.iter().filter(|(n, _)| n != MANIFEST).cloned().collect()
            };
            // This runner's supervisor places it before the run ends, so no
            // temporary manifest is left either.
            assert_eq!(others(&w.project().files()), others(&w.before));
            let manifest = w.project().read(MANIFEST);
            assert!(manifest.contains(SAVED), "this run's manifest: {manifest}");
        },
    );
    reg.define(
        r#"^an earlier run of the Rust runner was killed while "([^"]*)" was running$"#,
        |ctx, args, _| {
            ctx.world.mode = "manifest";
            ctx.world.suite(&[(&args[0], "wait")]);
            ctx.world.before = ctx.world.project().files();
            kill_both(ctx.world.project());
        },
    );
    reg.define(
        r#"^in a later run in the same project something ends the process with a success code while "([^"]*)" is running$"#,
        |ctx, args, _| {
            assert_eq!(args[0], CLOSED);
            // What the earlier run's supervisor left, before the project's own
            // files change.
            assert_eq!(ctx.world.project().files(), ctx.world.before);
            ctx.world.suite(&[(&args[0], "exit 0")]);
        },
    );
    reg.define_exact("the later run ends", |ctx, _, _| ctx.world.run());
    reg.define(
        r#"^the reader of the verdict sees the later run name "([^"]*)" as the scenario that was running$"#,
        |ctx, args, _| {
            let want = early(&format!("while the scenario \"The counter :: {}\" was running", args[0]));
            assert_eq!(ctx.world.ran().said(), [want.as_str()]);
        },
    );
    reg.define(
        r#"^the reader of the verdict finds no mention of "([^"]*)"$"#,
        |ctx, args, _| {
            let ran = ctx.world.ran();
            assert!(!format!("{}{}", ran.stdout, ran.stderr).contains(&args[0]));
        },
    );
    reg.define_exact(
        "a reader of the project's folders finds nothing that the earlier run's supervisor wrote",
        |ctx, _, _| assert_eq!(ctx.world.project().files(), ctx.world.before),
    );
    reg.define(
        r#"^the project keeps a file of its own, "([^"]*)", in its folder$"#,
        |ctx, args, _| {
            ctx.world.mode = "manifest";
            ctx.world.suite(&[(SAVED, "nothing")]);
            // Beside the manifest, where the runner looks for its own.
            let name = format!("features/{}", args[0]);
            ctx.world.project().write(&name, "scratch\n");
            // As old as the leftover: a young file is spared whatever it is
            // (D172), and this one is to be spared as the project's own.
            date_back(ctx.world.project(), &name);
        },
    );
    reg.define_exact(
        "an earlier run was killed more than a minute ago and left a temporary file of its own behind",
        |ctx, _, _| {
            // The test writes the file as a kill inside a write leaves it. A
            // real one can be had on Linux (a run under a limit on a file's
            // size); this one is the test's own idea of the runner's name and
            // first bytes, and would not follow a change of them.
            let p = ctx.world.project();
            p.write(TRANSIENT, CUT_SHORT);
            // Only an old leftover is cleared (D172).
            date_back(p, TRANSIENT);
        },
    );
    reg.define_exact("a later run starts in the same project", |ctx, _, _| {
        ctx.world.run();
        ctx.world.ran().is(0, &[]);
    });
    reg.define(
        r#"^a reader of the project's folders finds "([^"]*)" byte-for-byte as it was$"#,
        |ctx, args, _| {
            let p = ctx.world.project();
            assert_eq!(p.read(&format!("features/{}", args[0])), "scratch\n");
        },
    );
    reg.define_exact(
        "the reader finds no temporary file that the earlier run left",
        |ctx, _, _| {
            // The later run placed its own manifest, so it came to the
            // clearing; no file under a transient name is left.
            let p = ctx.world.project();
            assert!(p.read(MANIFEST).contains(SAVED), "{}", p.read(MANIFEST));
            let prefix = format!("{PENDING}.");
            let left: Vec<String> = p
                .files()
                .into_iter()
                .map(|(name, _)| name)
                .filter(|name| name.starts_with(&prefix))
                .collect();
            assert!(left.is_empty(), "{left:?}");
        },
    );
    // The test writes the file as another run has it before its rename, under
    // the runner's name, with the time of now. A real run can be held there
    // from outside (on Linux, a tracer that delays its first rename); as above,
    // this file would not follow a change of the name or the bytes. A later run that takes
    // more than a minute to come to its clearing would turn this red.
    reg.define_exact(
        "another run of the same project wrote a temporary file of its own a moment ago and has not yet moved it into place",
        |ctx, _, _| {
            ctx.world.mode = "manifest";
            ctx.world.suite(&[(SAVED, "nothing")]);
            ctx.world.project().write(TRANSIENT, CUT_SHORT);
        },
    );
    reg.define_exact(
        "a reader of the project's folders finds that temporary file byte-for-byte as it was",
        |ctx, _, _| {
            let p = ctx.world.project();
            assert!(p.read(MANIFEST).contains(SAVED), "{}", p.read(MANIFEST));
            assert_eq!(p.read(TRANSIENT), CUT_SHORT);
        },
    );
    reg.define_exact(
        "a file sits under the name of a temporary manifest and does not carry the runner's mark",
        |ctx, _, _| {
            ctx.world.mode = "manifest";
            ctx.world.suite(&[(SAVED, "nothing")]);
            ctx.world
                .project()
                .write(PENDING, "notes of the project's own\n");
        },
    );
    reg.define_exact("a run that asks for that manifest starts", |ctx, _, _| {
        ctx.world.run()
    });
    reg.define_exact(
        "the run refuses, saying that the file under that name is not the runner's and naming the file",
        |ctx, _, _| {
            let ran = ctx.world.ran();
            assert_eq!(ran.code, Some(101));
            assert!(ran.stdout.contains(FOREIGN), "{}", ran.stdout);
            assert!(!ran.stdout.contains(SAVED), "no scenario runs");
        },
    );
    reg.define_exact(
        "a reader of the project's folders finds that file byte-for-byte as it was",
        |ctx, _, _| assert_eq!(ctx.world.project().files(), ctx.world.before),
    );
}

/// Date a file of the project 90 s back: half a minute past the minute after
/// which a leftover is old (D172).
fn date_back(p: &Project, name: &str) {
    let long_ago = SystemTime::now() - Duration::from_secs(90);
    fs::OpenOptions::new()
        .write(true)
        .open(p.dir.join(name))
        .and_then(|file| file.set_modified(long_ago))
        .expect("date the file");
}

const TRANSIENT: &str = "features/run-manifest.ndjson.pending.0f8fad5b-d9cb-469f-a165-70867728950e";
/// A transient file cut short while it was written: the runner's first bytes.
const CUT_SHORT: &str = "{\"run-manifest-pending\":1,\"run\":\"0f8f";

/// A run killed whole while its scenario runs: the supervisor first, so that
/// it judges nothing, then the copy.
fn kill_both(p: &Project) {
    let (mut child, pid) = held(p, &mut p.command("manifest", &[]));
    child.kill().expect("kill the supervisor");
    child.wait().expect("the supervisor ended");
    stop_the_copy("a kill from a job that timed out", &pid);
}
