// Executed proof of the run manifest — the Rust analog of gherkin-node-test's
// test/manifest.test.js + its subprocess manifest tests, in the guards-proof
// style: each case is a real run in a child process (this binary again, in
// child mode: only a supervised run places a manifest since 0.13.0), and the
// proof asserts the manifest BYTES (the parity contract), the counts of the
// harness's own result line, the exit code, and the write-on-complete rule. The mixed fixture is a
// verbatim copy of the node sibling's features-manifest/mixed.feature, so the
// two suites prove the same title/status account from the same source.
//
// harness = false: main() prints one line per case and exits nonzero if any
// expectation does not hold.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use gherkin_cargo_test::{Features, StepRegistry};

#[path = "evidence/evidence.rs"]
mod evidence;

use evidence::Command;

#[derive(Default)]
struct World;

fn mixed_steps(reg: &mut StepRegistry<World>) {
    reg.define_exact("a bound step", |_, _, _| {});
    // The @todo scenario's step: bound AND failing — declared debt that
    // still fails is the tag's green state under the xfail inversion.
    reg.define_exact("a bound step that still fails", |_, _, _| {
        panic!("still fails, as declared")
    });
}

fn red_steps(reg: &mut StepRegistry<World>) {
    reg.define_exact("a failing step", |_, _, _| panic!("red"));
    reg.define_exact("a passing step", |_, _, _| {});
}

/// Names the case and the manifest's path to the child: `<case>\n<path>`.
const CHILD_VAR: &str = "GCT_MANIFEST_PROOF_CHILD";

/// The case and the manifest's path, in a child.
fn child_value() -> Option<(String, String)> {
    let value = std::env::var(CHILD_VAR).ok()?;
    let (case, manifest) = value.split_once('\n').expect("case and manifest");
    Some((case.to_string(), manifest.to_string()))
}

fn move_from_a_definer() {
    let elsewhere = Path::new("target")
        .join("manifest-proof")
        .join("elsewhere-definer");
    std::env::set_current_dir(elsewhere).expect("change the folder");
}

/// The child: the case's runner, run as a project's test target runs it.
fn child_mode() {
    let Some((case, manifest)) = child_value() else {
        return;
    };
    let (case, manifest) = (case.as_str(), manifest.as_str());
    let mixed = |dir: &Path| {
        Features::new(dir)
            .feature("mixed", mixed_steps)
            .wip_scenarios("mixed", ["pending thing"])
    };
    let fixture = Path::new("tests/fixtures/manifest");
    let out = Path::new("target").join("manifest-proof");
    let features = match case {
        "mixed" => mixed(fixture),
        "mixed-absdir" => mixed(&std::env::current_dir().expect("cwd").join(fixture)),
        // Exactly the one definition the one-step feature consumes: the full
        // mixed_steps definer would leave dead ones and trip the consumer
        // guard.
        "inside" => Features::new(out.join("features-inside")).feature(
            "inside",
            |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
            },
        ),
        // The features beside the manifest, by the same (absolute) way.
        "moved" => {
            let beside = Path::new(manifest).with_file_name("features-moved");
            Features::new(beside).feature("moved", |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
                reg.define_exact("a step that changes the working folder", |_, _, _| {
                    std::env::set_current_dir(std::env::temp_dir()).expect("change the folder")
                });
            })
        }
        // Both paths relative, and a step that moves to a folder of the proof.
        "moved-relative" => Features::new(out.join("features-moved-relative")).feature(
            "moved",
            |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
                reg.define_exact("a step that changes the working folder", |_, _, _| {
                    let elsewhere = Path::new("target").join("manifest-proof").join("elsewhere");
                    std::env::set_current_dir(elsewhere).expect("change the folder")
                });
            },
        ),
        // A step that moves, and then finds a foreign file under the pending
        // name of the manifest, given by a relative path.
        "moved-foreign" => Features::new(out.join("features-moved-relative")).feature(
            "moved",
            |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
                reg.define_exact("a step that changes the working folder", |_, _, _| {
                    let (_, manifest) = child_value().expect("the child's value");
                    let pending = std::env::current_dir()
                        .expect("cwd")
                        .join(format!("{manifest}.pending"));
                    let elsewhere = Path::new("target").join("manifest-proof").join("elsewhere");
                    std::env::set_current_dir(elsewhere).expect("change the folder");
                    fs::write(pending, "not the runner's").expect("write the foreign file");
                });
            },
        ),
        // A definer that moves, before the runner has read its feature file or
        // the next one.
        "definer-moves" => Features::new(out.join("features-definer"))
            .feature("a", |reg: &mut StepRegistry<World>| {
                move_from_a_definer();
                reg.define_exact("a bound step", |_, _, _| {});
            })
            .feature("b", |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
            }),
        // The same with every scenario unmet and one file that is refused.
        // The folder by a relative path, or by an absolute one.
        "definer-moves-unmet" | "definer-moves-absolute" | "definer-moves-all-unmet" => {
            let mut dir = out.join(if case == "definer-moves-all-unmet" {
                "features-definer-all-unmet"
            } else {
                "features-definer-unmet"
            });
            if case == "definer-moves-absolute" {
                dir = std::env::current_dir().expect("cwd").join(dir);
            }
            Features::new(dir)
                .need("absent", "no host has it", || false)
                .feature("a", |reg: &mut StepRegistry<World>| {
                    move_from_a_definer();
                    reg.define_exact("a bound step", |_, _, _| {});
                })
        }
        "red" => Features::new("tests/fixtures/manifestfail").feature("red", red_steps),
        "stale-todo" => Features::new(fixture)
            .feature("mixed", |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
                reg.define_exact("a bound step that still fails", |_, _, _| {});
            })
            .wip_scenarios("mixed", ["pending thing"]),
        "parked" => Features::new(out.join("features-parked")).feature(
            "inside",
            |reg: &mut StepRegistry<World>| {
                reg.define_exact("a bound step", |_, _, _| {});
            },
        ),
        "empty" => Features::new(out.join("empty")),
        "parse-error" => Features::new("tests/fixtures/parse-error"),
        other => panic!("no case {other}"),
    };
    features.manifest(manifest).run()
}

/// What a child run showed.
struct Ran {
    code: Option<i32>,
    num_passed: usize,
    num_failed: usize,
    stdout: String,
    stderr: String,
}

/// Run a case as a child process and read the harness's result line.
fn run(case: &str, manifest: &Path, args: &[&str], env: &[(&str, &str)]) -> Ran {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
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
        ]
        .iter()
        .any(|p| name.starts_with(p))
        {
            cmd.env_remove(&k);
        }
    }
    let out = cmd
        .args(["--test-threads", "1"])
        .args(args)
        .env(CHILD_VAR, format!("{case}\n{}", manifest.display()))
        .envs(env.iter().copied())
        .output()
        .expect("run the child");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let count = |what: &str| {
        text.lines()
            .find(|l| l.starts_with("test result: "))
            .and_then(|l| {
                l.split(['.', ';'])
                    .find_map(|p| p.trim().strip_suffix(what))
            })
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or_else(|| {
                panic!(
                    "{case}: no count of{what} in:\n{text}{}",
                    String::from_utf8_lossy(&out.stderr)
                )
            })
    };
    let (num_passed, num_failed) = (count(" passed"), count(" failed"));
    Ran {
        code: out.status.code(),
        num_passed,
        num_failed,
        stdout: text,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The out dir for manifest files; recreated per proof run.
fn out(name: &str) -> PathBuf {
    let dir = Path::new("target").join("manifest-proof");
    fs::create_dir_all(&dir).expect("create out dir");
    let p = dir.join(name);
    let _ = fs::remove_file(&p);
    p
}

/// Expected NDJSON for a fixture dir, mirroring the node test's row builder:
/// fixed key order, trailing newline. Expected rows are LITERAL relative
/// paths — `file` is recorded relative to the manifest's own directory
/// (target/manifest-proof here), and pinning the exact bytes is the point: an
/// absolute path leaking into a row is the defect this format rule exists to
/// prevent.
fn rows(dir: &str, feature: &str, rows: &[(&str, &str)]) -> String {
    let file = format!("../../tests/fixtures/{dir}/{feature}");
    let mut s = String::from("{\"run-manifest\":1}\n");
    s += &rows
        .iter()
        .map(|(title, status)| {
            format!("{{\"file\":\"{file}\",\"title\":\"{title}\",\"status\":\"{status}\"}}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    s.push('\n');
    s
}

fn check(failures: &mut Vec<String>, name: &str, ok: bool, detail: String) {
    if ok {
        println!("manifest-proof: {name} ok");
    } else {
        failures.push(format!("{name}: {detail}{}", evidence::tell()));
    }
}

fn main() {
    child_mode();
    evidence::on_panic();
    // Every manifest of the proof is placed here.
    evidence::folder(&Path::new("target").join("manifest-proof"));
    let mut failures: Vec<String> = Vec::new();

    let mixed_expected = rows(
        "manifest",
        "mixed.feature",
        &[
            ("passes", "passed"),
            ("pending thing", "unbound"),
            ("skipped one", "skipped"),
            ("sweep 1 [1]", "passed"),
            ("sweep 2 [2]", "passed"),
            ("todo one", "todo"),
        ],
    );

    // A green full run writes the account, sorted, byte-identical to the
    // node sibling's for the same fixture (modulo the path prefix).
    let m = out("mixed.ndjson");
    let c = run("mixed", &m, &[], &[]);
    let got = fs::read_to_string(&m).unwrap_or_else(|e| format!("<unreadable: {e}>"));
    check(
        &mut failures,
        "green run writes sorted rows",
        c.code == Some(0) && c.num_failed == 0 && got == mixed_expected,
        format!(
            "code={:?} failed={} got:\n{got}\nexpected:\n{mixed_expected}",
            c.code, c.num_failed
        ),
    );

    // --include-ignored executes the parked @skip body — the manifest bytes
    // must not move: statuses come from registration, never from run mode. (A
    // parked scenario that FAILS there makes a red run with no `failed` row,
    // which places nothing: tests/supervised-copy.rs.)
    let parked_dir = Path::new("target")
        .join("manifest-proof")
        .join("features-parked");
    fs::create_dir_all(&parked_dir).expect("create the features' folder");
    fs::write(
        parked_dir.join("inside.feature"),
        "Feature: inside\n  Scenario: runs\n    Given a bound step\n  @skip\n  Scenario: parked\n    \
         Given a bound step\n",
    )
    .expect("write inside.feature");
    let parked_row = |title: &str, status: &str| {
        format!("{{\"file\":\"features-parked/inside.feature\",\"title\":\"{title}\",\"status\":\"{status}\"}}\n")
    };
    let expected = format!(
        "{{\"run-manifest\":1}}\n{}{}",
        parked_row("parked", "skipped"),
        parked_row("runs", "passed")
    );
    for (name, args, ran) in [
        ("parked.ndjson", &[][..], 1),
        (
            "parked-include-ignored.ndjson",
            &["--include-ignored"][..],
            2,
        ),
    ] {
        let m = out(name);
        let c = run("parked", &m, args, &[]);
        let got = fs::read_to_string(&m).unwrap_or_else(|e| format!("<unreadable: {e}>"));
        check(
            &mut failures,
            "--include-ignored writes identical bytes",
            // The check of the definitions passes beside the scenarios run.
            c.code == Some(0) && c.num_passed == ran + 2 && got == expected,
            format!(
                "{args:?}: code={:?} passed={} got:\n{got}\nexpected:\n{expected}",
                c.code, c.num_passed
            ),
        );
    }

    // The defect that drove 0.8.1: an ABSOLUTE feature-dir argument (the
    // robust idiom in a real adopter's suite) must write the exact same
    // bytes — machine paths must not leak into committed rows.
    let m_abs = out("mixed-absdir.ndjson");
    let c = run("mixed-absdir", &m_abs, &[], &[]);
    let got = fs::read_to_string(&m_abs).unwrap_or_else(|e| format!("<unreadable: {e}>"));
    check(
        &mut failures,
        "absolute dir argument writes identical relative bytes",
        c.num_failed == 0 && got == mixed_expected,
        format!(
            "failed={} got:\n{got}\nexpected:\n{mixed_expected}",
            c.num_failed
        ),
    );

    // A feature dir INSIDE the manifest's directory relativizes to a bare
    // subpath — no ../ prefix (the node sibling pins the same shape in its
    // code-point-sort test).
    let inside_dir = Path::new("target")
        .join("manifest-proof")
        .join("features-inside");
    fs::create_dir_all(&inside_dir).expect("create inside dir");
    fs::write(
        inside_dir.join("inside.feature"),
        "Feature: inside\n  Scenario: sits beside the manifest\n    Given a bound step\n",
    )
    .expect("write inside.feature");
    let m_in = out("inside.ndjson");
    let c = run("inside", &m_in, &[], &[]);
    let inside_expected = concat!(
        "{\"run-manifest\":1}\n",
        "{\"file\":\"features-inside/inside.feature\",",
        "\"title\":\"sits beside the manifest\",\"status\":\"passed\"}\n"
    );
    let got = fs::read_to_string(&m_in).unwrap_or_else(|e| format!("<unreadable: {e}>"));
    check(
        &mut failures,
        "feature dir inside the manifest dir yields a bare subpath",
        c.num_failed == 0 && got == inside_expected,
        format!(
            "failed={} got:\n{got}\nexpected:\n{inside_expected}",
            c.num_failed
        ),
    );

    // A step that changes the working folder changes no row of a project given
    // by an absolute path, here one that leads to it through a link.
    #[cfg(unix)]
    {
        fs::create_dir_all(out("features-moved")).expect("create the features' folder");
        fs::write(
            out("features-moved").join("moved.feature"),
            "Feature: moved\n  Scenario: before\n    Given a bound step\n  Scenario: the move\n    \
             Given a step that changes the working folder\n",
        )
        .expect("write moved.feature");
        let m_real = out("moved.ndjson");
        let link = std::env::temp_dir().join(format!("gct-manifest-proof-{}", std::process::id()));
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(std::env::current_dir().expect("cwd"), &link)
            .expect("make the link");
        let c = run("moved", &link.join(&m_real), &[], &[]);
        fs::remove_file(&link).expect("remove the link");
        let expected = concat!(
            "{\"run-manifest\":1}\n",
            "{\"file\":\"features-moved/moved.feature\",\"title\":\"before\",\"status\":\"passed\"}\n",
            "{\"file\":\"features-moved/moved.feature\",\"title\":\"the move\",\"status\":\"passed\"}\n"
        );
        let got = fs::read_to_string(&m_real).unwrap_or_else(|e| format!("<unreadable: {e}>"));
        check(
            &mut failures,
            "a step that changes the working folder changes no row",
            c.code == Some(0) && got == expected,
            format!("code={:?} got:\n{got}\nexpected:\n{expected}", c.code),
        );
    }

    // The same with the feature folder and the manifest given by relative
    // paths: both are resolved once, when the run builds its trials. The step
    // moves to a folder that holds folders of the same names, so that a path
    // resolved late would land there.
    {
        fs::create_dir_all(out("features-moved-relative")).expect("create the features' folder");
        fs::write(
            out("features-moved-relative").join("moved.feature"),
            "Feature: moved\n  Scenario: before\n    Given a bound step\n  Scenario: the move\n    \
             Given a step that changes the working folder\n  Scenario: then\n    Given a bound step\n",
        )
        .expect("write moved.feature");
        let elsewhere = out("elsewhere");
        let _ = fs::remove_dir_all(&elsewhere);
        let shadow = elsewhere.join("target").join("manifest-proof");
        fs::create_dir_all(&shadow).expect("create the folder the step moves to");
        let m = out("moved-relative.ndjson");
        fs::write(&m, "{\"run-manifest\":1}\n").expect("write the older manifest");
        let c = run("moved-relative", &m, &[], &[]);
        let row = |title: &str| {
            format!(
                "{{\"file\":\"features-moved-relative/moved.feature\",\"title\":\"{title}\",\"status\":\"passed\"}}\n"
            )
        };
        let expected = format!(
            "{{\"run-manifest\":1}}\n{}{}{}",
            row("before"),
            row("the move"),
            row("then")
        );
        let got = fs::read_to_string(&m).unwrap_or_else(|e| format!("<unreadable: {e}>"));
        let strays = fs::read_dir(&shadow).expect("the folder moved to").count();
        check(
            &mut failures,
            "relative paths are resolved once, before a step changes the working folder",
            c.code == Some(0) && got == expected && strays == 0,
            format!(
                "code={:?} files in the new folder={strays} got:\n{got}\nexpected:\n{expected}",
                c.code
            ),
        );
        // A message after the change names the manifest as it was given.
        let nowhere = "target/manifest-proof/no-such-folder/m.ndjson";
        let c = run("moved-relative", Path::new(nowhere), &[], &[]);
        check(
            &mut failures,
            "a message after the change names the manifest as given",
            c.code == Some(101)
                && c.stderr.contains(&format!(
                    "gherkin-cargo-test: {nowhere}: error[manifest-placing-failed]: "
                )),
            format!("code={:?} said:\n{}", c.code, c.stderr),
        );
    }

    // A foreign pending file that appears after a step moved is named from the
    // folder of the build.
    {
        let relative = "target/manifest-proof/moved-foreign.ndjson";
        let _ = fs::remove_file(format!("{relative}.pending"));
        let c = run("moved-foreign", Path::new(relative), &[], &[]);
        check(
            &mut failures,
            "a foreign file found after a step moved is named from the run's folder",
            c.code == Some(101)
                && c.stderr.contains(&format!(
                    "gherkin-cargo-test: {relative}.pending: error[foreign-pending-file]: "
                )),
            format!("code={:?} said:\n{}", c.code, c.stderr),
        );
        let _ = fs::remove_file(format!("{relative}.pending"));
    }

    // A definer that changes the working folder changes no file that is read:
    // the folder it moves to holds a file of the same name with another
    // scenario.
    {
        let feature = |dir: &Path, name: &str, body: &str| {
            fs::create_dir_all(dir).expect("create the features' folder");
            fs::write(dir.join(name), body).expect("write the feature");
        };
        let one = |feature: &str, title: &str| {
            format!("Feature: {feature}\n  Scenario: {title}\n    Given a bound step\n")
        };
        let elsewhere = out("elsewhere-definer");
        let _ = fs::remove_dir_all(&elsewhere);
        let shadow = elsewhere.join("target").join("manifest-proof");
        let real = out("features-definer");
        feature(&real, "a.feature", &one("a", "first"));
        feature(&real, "b.feature", &one("b", "second"));
        feature(
            &shadow.join("features-definer"),
            "b.feature",
            &one("b", "of another folder"),
        );
        let m = out("definer-moves.ndjson");
        let _ = fs::remove_file(&m);
        let c = run("definer-moves", &m, &[], &[]);
        let row = |file: &str, title: &str| {
            format!(
                "{{\"file\":\"features-definer/{file}\",\"title\":\"{title}\",\"status\":\"passed\"}}\n"
            )
        };
        let expected = format!(
            "{{\"run-manifest\":1}}\n{}{}",
            row("a.feature", "first"),
            row("b.feature", "second")
        );
        let got = fs::read_to_string(&m).unwrap_or_else(|e| format!("<unreadable: {e}>"));
        check(
            &mut failures,
            "a definer that changes the working folder changes no file that is read",
            c.code == Some(0) && got == expected,
            format!(
                "code={:?} got:\n{got}\nexpected:\n{expected}\nsaid:\n{}",
                c.code, c.stderr
            ),
        );

        // The files are read once more for the verdict on unmet needs.
        let real = out("features-definer-unmet");
        feature(
            &real,
            "a.feature",
            "Feature: a\n  @needs:absent\n  Scenario: first\n    Given a bound step\n",
        );
        // Refused after it is parsed, so only the second reading tells.
        feature(
            &real,
            "b.feature",
            "Feature: b\n  @needs-absent\n  Scenario: second\n    Given a bound step\n",
        );
        let m = out("definer-moves-unmet.ndjson");
        let c = run("definer-moves-unmet", &m, &[], &[]);
        check(
            &mut failures,
            "a refused file is still seen as refused after a definer moved",
            c.code == Some(101)
                && c.stdout.contains("error[near-miss-need-tag]")
                && !c.stdout.contains("error[all-unmet]"),
            format!("code={:?} said:\n{}{}", c.code, c.stdout, c.stderr),
        );

        // No file is refused: after the move each is still read, so the run in
        // which no scenario ran is red and places nothing.
        feature(
            &out("features-definer-all-unmet"),
            "a.feature",
            "Feature: a\n  @needs:absent\n  Scenario: first\n    Given a bound step\n",
        );
        let m = out("definer-moves-all-unmet.ndjson");
        let _ = fs::remove_file(&m);
        let c = run("definer-moves-all-unmet", &m, &[], &[]);
        check(
            &mut failures,
            "a run with every scenario unmet is still red after a definer moved",
            c.code == Some(101) && c.stdout.contains("error[all-unmet]") && !m.exists(),
            format!("code={:?} said:\n{}{}", c.code, c.stdout, c.stderr),
        );

        // A place is named from the folder of the build.
        let c = run("definer-moves-absolute", &m, &[], &[]);
        check(
            &mut failures,
            "a place is named from the run's folder after a definer moved",
            c.code == Some(101)
                && c.stdout.contains(
                    "\ntarget/manifest-proof/features-definer-unmet/b.feature:2: error[near-miss-need-tag]",
                ),
            format!("code={:?} said:\n{}{}", c.code, c.stdout, c.stderr),
        );
    }

    // A name-filtered run observes only part of the suite: never writes.
    let m3 = out("mixed-filtered.ndjson");
    fs::write(&m3, "an earlier account").expect("write the older manifest");
    let c = run("mixed", &m3, &["passes"], &[]);
    check(
        &mut failures,
        "filtered run never writes",
        c.code == Some(0)
            && c.num_passed == 1
            && fs::read_to_string(&m3).is_ok_and(|t| t == "an earlier account"),
        format!(
            "code={:?} passed={}; a partial account must not be written",
            c.code, c.num_passed
        ),
    );

    // A red run still writes — the run completed, the account is honest, and
    // the failure still fails the suite.
    let m4 = out("red.ndjson");
    let c = run("red", &m4, &[], &[]);
    let expected = rows(
        "manifestfail",
        "red.feature",
        &[("fails", "failed"), ("passes", "passed")],
    );
    let got = fs::read_to_string(&m4).unwrap_or_else(|e| format!("<unreadable: {e}>"));
    check(
        &mut failures,
        "red run writes failed row",
        c.code == Some(101) && c.num_failed == 1 && got == expected,
        format!("failed={} got:\n{got}\nexpected:\n{expected}", c.num_failed),
    );

    // A stale @todo (its step now passes) is recorded as the failure it is:
    // the run is red and the account explains the red — 'failed', never a
    // green-looking 'todo' declaration (ratified 2026-08-03, owner queue).
    let m_stale = out("mixed-stale-todo.ndjson");
    let c = run("stale-todo", &m_stale, &[], &[]);
    let got = fs::read_to_string(&m_stale).unwrap_or_else(|e| format!("<unreadable: {e}>"));
    let stale_expected = rows(
        "manifest",
        "mixed.feature",
        &[
            ("passes", "passed"),
            ("pending thing", "unbound"),
            ("skipped one", "skipped"),
            ("sweep 1 [1]", "passed"),
            ("sweep 2 [2]", "passed"),
            ("todo one", "failed"),
        ],
    );
    check(
        &mut failures,
        "stale @todo records failed, run red",
        c.num_failed == 1 && got == stale_expected,
        format!(
            "failed={} got:
{got}
expected:
{stale_expected}",
            c.num_failed
        ),
    );

    // 0.9.0: an empty feature directory is REFUSED — one failing trial, no
    // account written or claimed. The zero-byte-account rationale lost to
    // the honest-run contract's refusal: nothing-was-enforced must be loud,
    // not a green file.
    let empty_dir = Path::new("target").join("manifest-proof").join("empty");
    fs::create_dir_all(&empty_dir).expect("create empty dir");
    let m5 = out("empty.ndjson");
    let c = run("empty", &m5, &[], &[]);
    check(
        &mut failures,
        "empty dir is refused, no account",
        c.num_failed == 1 && !m5.exists(),
        format!("failed={}, manifest exists={}", c.num_failed, m5.exists()),
    );

    // A feature that fails to parse disables the writer: the account cannot
    // be complete, and a manifest omitting the broken feature's rows would
    // be absence-shaped. (The node sibling reaches the same end by refusing
    // at load; here the parse failure is a failing trial and siblings run.)
    let m6 = out("parse-error.ndjson");
    let c = run("parse-error", &m6, &[], &[]);
    check(
        &mut failures,
        "parse failure never writes",
        !m6.exists() && c.num_failed > 0,
        format!("failed={}, manifest exists={}", c.num_failed, m6.exists()),
    );

    // Under cargo-nextest (detected via its documented env vars) the manifest
    // is refused the @only way: ONE registered failing trial naming the fix,
    // additive — scenarios still run, and nothing is written.
    let m7 = out("nextest.ndjson");
    let c = run("mixed", &m7, &[], &[("NEXTEST", "1")]);
    check(
        &mut failures,
        "nextest refusal: one red trial, scenarios still run, nothing written",
        c.num_failed == 1 && c.num_passed >= 5 && !m7.exists(),
        format!(
            "(passed, failed)=({}, {}), manifest exists={}",
            c.num_passed,
            c.num_failed,
            m7.exists()
        ),
    );

    if failures.is_empty() {
        println!("manifest-proof: all ok");
        exit(0);
    }
    for f in &failures {
        eprintln!("manifest-proof FAILURE: {f}");
    }
    exit(1);
}
